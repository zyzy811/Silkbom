//! Lightweight BRD metadata probe: version + declared unit system.
//!
//! GUI and CLI need to know a board's Allegro version and declared unit
//! *before* deciding how to project BoardIR into IBOM. That decision must not
//! pay for a full object-table scan: every field it needs lives in the first
//! few hundred bytes of the file header.
//!
//! This module is read-only and independent of `scanner::ObjectTable`: it
//! reuses the single version table (`brd_version::require_supported`) and the
//! shared byte readers, so there is exactly one authority for magic mapping
//! and header offsets. A future layout change edits `brd_version.rs` only.

use std::path::Path;

use crate::brd_version::{detect_version, require_supported, BrdVersion, SupportState};
use crate::byte_reader::u32_at;
use crate::error::{Error, Result};
use crate::format::BoardUnits;

/// Metadata recoverable from a `.brd` header without scanning its objects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrdMeta {
    pub version: BrdVersion,
    /// Authoritative unit flag at 0x180 (`FILE_HEADER::m_BoardUnits`).
    pub units: BoardUnits,
    /// Precision denominator at 0x26C (`m_UnitsDivisor`), not a unit system.
    pub unit_divisor: u32,
}

impl BrdMeta {
    /// Canonical output unit for "auto": imperial boards stay in mil, metric
    /// boards use mm. Inches map to mil (both are imperial lengths); cm/µm
    /// map to mm. Nothing is fabricated when the flag is missing — probe
    /// rejects unknown flags instead of guessing from the divisor.
    pub const fn auto_unit(self) -> crate::format::TargetUnit {
        crate::format::OutputUnit::Auto.resolve(Some(self.units))
    }
}

/// Container family recognised by the BRD magic. Kept separate from a
/// calibrated version: an unvalidated release is still visibly Allegro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardFormat {
    Allegro,
    Unknown,
}

impl BoardFormat {
    /// Language-neutral label; ports may localise it (GUI: Allegro/未知).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Allegro => "Allegro",
            Self::Unknown => "unknown",
        }
    }
}

/// Best-effort header summary for file pickers and drag-and-drop lists.
///
/// Unlike [`BrdMeta`] this never fails: unknown magic, unvalidated versions
/// and truncated headers all return whatever the prefix can prove, with
/// `None` for the missing columns. It reads at most 1 KiB from disk and
/// never touches the object table, so it is safe to call as a file arrives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrdInspection {
    pub format: BoardFormat,
    pub version: Option<BrdVersion>,
    pub units: Option<BoardUnits>,
    pub unit_divisor: Option<u32>,
    /// Version has a calibrated layout; false means "recognised but not
    /// convertible yet", never a parse error at inspection time.
    pub supported: bool,
    /// Human-readable reason when one of the columns is unknown.
    pub note: Option<String>,
}

impl BrdInspection {
    pub fn version_label(&self) -> &'static str {
        self.version.map(BrdVersion::label).unwrap_or("unknown")
    }

    pub fn unit_label(&self) -> &'static str {
        self.units.map(BoardUnits::short_label).unwrap_or("unknown")
    }
}

/// Inspect an in-memory prefix without rejecting partial information.
pub fn inspect_bytes(bytes: &[u8]) -> BrdInspection {
    let unknown = |note: &str| BrdInspection {
        format: BoardFormat::Unknown,
        version: None,
        units: None,
        unit_divisor: None,
        supported: false,
        note: Some(note.to_owned()),
    };
    if bytes.len() < 4 {
        return unknown("header shorter than 4 bytes");
    }
    let magic = u32_at(bytes, 0);
    let Some(profile) = detect_version(magic) else {
        return unknown(&format!("unsupported magic 0x{magic:08X}"));
    };
    let header = &profile.header;
    let units = bytes
        .get(header.board_units)
        .and_then(|&raw| BoardUnits::from_raw(raw));
    let unit_divisor = bytes
        .get(header.unit_divisor..header.unit_divisor + 4)
        .map(|slice| u32_at(slice, 0));
    let supported = matches!(profile.support, SupportState::Validated);
    let (units, unit_divisor, note) = if supported {
        let note = if units.is_none() || unit_divisor.is_none() {
            Some(format!(
                "header truncated before unit fields (need 0x{:X})",
                header.unit_divisor + 4
            ))
        } else {
            None
        };
        (units, unit_divisor, note)
    } else {
        // 未校准版本的字段偏移不可信：识别版本，但不从 V172 偏移猜单位。
        (
            None,
            None,
            Some(format!(
                "Allegro {} is recognised but not calibrated; unit fields hidden",
                profile.version.label()
            )),
        )
    };
    BrdInspection {
        format: BoardFormat::Allegro,
        version: Some(profile.version),
        units,
        unit_divisor,
        supported,
        note,
    }
}

/// Inspect a file path. Read failures become an unknown-format result rather
/// than an error, so one bad drop cannot block the rest of a batch.
pub fn inspect(path: &Path) -> BrdInspection {
    const PREFIX: usize = 0x400;
    let mut bytes = Vec::with_capacity(PREFIX);
    let read = std::fs::File::open(path).and_then(|file| {
        use std::io::Read;
        file.take(PREFIX as u64).read_to_end(&mut bytes)
    });
    match read {
        Ok(_) => inspect_bytes(&bytes),
        Err(error) => BrdInspection {
            format: BoardFormat::Unknown,
            version: None,
            units: None,
            unit_divisor: None,
            supported: false,
            note: Some(format!("{}: {error}", path.display())),
        },
    }
}

/// Probe an in-memory `.brd` buffer.
///
/// The buffer only needs to cover the fields the selected profile reads
/// (currently < 0x270 bytes); a truncated buffer is a parse error rather
/// than a panic.
pub fn probe_bytes(bytes: &[u8]) -> Result<BrdMeta> {
    const MIN: usize = 4;
    if bytes.len() < MIN {
        return Err(Error::parse(format!(
            "[E-PROBE-TRUNCATED] BRD header needs at least {MIN} bytes, got {}",
            bytes.len()
        )));
    }
    let magic = u32_at(bytes, 0);
    let profile = require_supported(magic).map_err(Error::parse)?;
    let need = profile.header.unit_divisor + 4;
    if bytes.len() < need {
        return Err(Error::parse(format!(
            "[E-PROBE-TRUNCATED] BRD header needs {need} bytes for version {:?}, got {}",
            profile.version,
            bytes.len()
        )));
    }
    let raw_units = bytes[profile.header.board_units];
    let units = BoardUnits::from_raw(raw_units).ok_or_else(|| {
        Error::parse(format!(
            "[E-PROBE-UNITS] unknown BRD board units byte 0x{raw_units:02X} at offset 0x{:X}",
            profile.header.board_units
        ))
    })?;
    Ok(BrdMeta {
        version: profile.version,
        units,
        unit_divisor: u32_at(bytes, profile.header.unit_divisor),
    })
}

/// Probe a `.brd` path. Only the header prefix is read from disk.
pub fn probe(path: &Path) -> Result<BrdMeta> {
    const PREFIX: usize = 0x400;
    let file =
        std::fs::File::open(path).map_err(|e| Error::io(format!("{}: {e}", path.display())))?;
    use std::io::Read;
    let mut bytes = Vec::with_capacity(PREFIX);
    file.take(PREFIX as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| Error::io(format!("{}: {e}", path.display())))?;
    probe_bytes(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::OutputUnit;

    fn v172_header() -> Vec<u8> {
        let mut b = vec![0u8; 0x300];
        b[0..4].copy_from_slice(&0x0014_0400u32.to_le_bytes());
        b[0x180] = 0x03; // millimetres
        b[0x26C..0x270].copy_from_slice(&10_000u32.to_le_bytes());
        b
    }

    #[test]
    fn probe_reads_version_units_and_divisor() {
        let meta = probe_bytes(&v172_header()).unwrap();
        assert_eq!(meta.version, BrdVersion::V172);
        assert_eq!(meta.units, BoardUnits::Millimeters);
        assert_eq!(meta.unit_divisor, 10_000);
        assert_eq!(meta.auto_unit(), crate::format::TargetUnit::Mm);
        assert_eq!(OutputUnit::Auto.resolve(Some(meta.units)), meta.auto_unit());
    }

    #[test]
    fn probe_maps_imperial_boards_to_mil() {
        let mut b = v172_header();
        b[0x180] = 0x01;
        assert_eq!(
            probe_bytes(&b).unwrap().auto_unit(),
            crate::format::TargetUnit::Mil
        );
        b[0x180] = 0x02; // inches
        assert_eq!(
            probe_bytes(&b).unwrap().auto_unit(),
            crate::format::TargetUnit::Mil
        );
    }

    #[test]
    fn probe_rejects_truncated_and_unknown_units() {
        assert!(probe_bytes(&[0u8; 2]).is_err());
        let mut b = v172_header();
        b[0x180] = 0x7F;
        assert!(probe_bytes(&b).is_err());
    }

    #[test]
    fn inspect_returns_all_three_columns_for_a_known_board() {
        let shown = inspect_bytes(&v172_header());
        assert_eq!(shown.format, BoardFormat::Allegro);
        assert_eq!(shown.version_label(), "17.2");
        assert_eq!(shown.unit_label(), "mm");
        assert_eq!(shown.unit_divisor, Some(10_000));
        assert!(shown.supported);
        assert_eq!(shown.note, None);
    }

    #[test]
    fn inspect_keeps_partial_knowledge_for_unknown_and_truncated_files() {
        let unknown = inspect_bytes(&0x1234_5678u32.to_le_bytes());
        assert_eq!(unknown.format, BoardFormat::Unknown);
        assert_eq!(unknown.version_label(), "unknown");
        assert_eq!(unknown.unit_label(), "unknown");
        assert!(unknown.note.is_some());

        let truncated = inspect_bytes(&v172_header()[..0x200]);
        assert_eq!(truncated.format, BoardFormat::Allegro);
        assert_eq!(truncated.version_label(), "17.2");
        assert_eq!(truncated.units, Some(BoardUnits::Millimeters));
        assert_eq!(truncated.unit_divisor, None);
        assert!(truncated.note.is_some());

        assert_eq!(inspect_bytes(&[]).format, BoardFormat::Unknown);
    }

    #[test]
    fn inspect_recognises_unvalidated_versions_without_claiming_support() {
        let mut bytes = v172_header();
        bytes[0..4].copy_from_slice(&0x0013_1504u32.to_le_bytes());
        let shown = inspect_bytes(&bytes);
        assert_eq!(shown.version_label(), "16.6");
        assert_eq!(shown.unit_label(), "unknown");
        assert_eq!(shown.units, None);
        assert!(!shown.supported);
        assert!(
            probe_bytes(&bytes).is_err(),
            "strict probe must still reject it"
        );
    }

    #[test]
    fn probe_matches_real_sample_header() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let sample = root.join("data/samples/Allegro/17.2/beaglebone_ai/beaglebone_ai.brd");
        if !sample.exists() {
            return;
        }
        let meta = probe(&sample).unwrap();
        assert_eq!(meta.version, BrdVersion::V172);
        assert!(matches!(
            meta.units,
            BoardUnits::Mils | BoardUnits::Millimeters
        ));
        assert!(meta.unit_divisor > 0);
    }
}
