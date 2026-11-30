//! Input-format dispatch seam (multi-EDA reservation).
//!
//! BoardIR is format-neutral. Every importer turns one external format into
//! that core; downstream projection (IBOM v1) never learns where data came from.
//! This module is the single entry point callers use, so adding another EDA
//! format later means one more registry row/branch here — not changes in the
//! mapper, CLI scripts or tests.
//!
//! References: `docs/ADR-002-multi-format-import.md` (neutral core decision),
//! `docs/ADR-005-format-and-version-seams.md` (this seam), and the agni reader
//! registry (`readers/formats/registry.go`), where each format contributes a
//! reader that produces the one neutral IR.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::field_reader::FieldReader;
use crate::scanner::ObjectTable;

/// External board formats this importer layer can recognise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputFormat {
    /// Cadence Allegro binary board file (`.brd`).
    AllegroBrd,
}

/// Unit system declared by the BRD header (`FILE_HEADER::m_BoardUnits`, 0x180).
///
/// Mirrors KiCad `BOARD_UNITS` (`allegro_pcb_structs.h:210-217`) and BoardRipper
/// `BoardUnits` (`allegro-types.ts:77-83`). The divisor at 0x26C is only the
/// precision denominator: raw DBU count per declared unit. Reading the flag is
/// what distinguishes a 10000 DBU/mm metric board from a 10000 DBU/mil board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoardUnits {
    #[default]
    Mils,
    Inches,
    Millimeters,
    Centimeters,
    Micrometers,
}

impl BoardUnits {
    /// Canonical name matching the serde spelling and BoardIR schema enum.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mils => "mils",
            Self::Inches => "inches",
            Self::Millimeters => "millimeters",
            Self::Centimeters => "centimeters",
            Self::Micrometers => "micrometers",
        }
    }

    /// Short symbol for file pickers and log lines (`mil`/`inch`/`mm`/`cm`/`µm`).
    /// `as_str()` stays the canonical serde spelling for IR provenance.
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Mils => "mil",
            Self::Inches => "inch",
            Self::Millimeters => "mm",
            Self::Centimeters => "cm",
            Self::Micrometers => "µm",
        }
    }

    /// Parse the raw header byte. KiCad rejects unknown values; do the same
    /// instead of guessing a unit system from the divisor magnitude.
    pub const fn from_raw(raw: u8) -> Option<Self> {
        match raw {
            0x01 => Some(Self::Mils),
            0x02 => Some(Self::Inches),
            0x03 => Some(Self::Millimeters),
            0x04 => Some(Self::Centimeters),
            0x05 => Some(Self::Micrometers),
            _ => None,
        }
    }

    pub const fn raw(self) -> u8 {
        match self {
            Self::Mils => 0x01,
            Self::Inches => 0x02,
            Self::Millimeters => 0x03,
            Self::Centimeters => 0x04,
            Self::Micrometers => 0x05,
        }
    }

    /// Length of one declared board unit in millimetres.
    pub const fn mm_per_unit(self) -> f64 {
        match self {
            Self::Mils => 0.0254,
            Self::Inches => 25.4,
            Self::Millimeters => 1.0,
            Self::Centimeters => 10.0,
            Self::Micrometers => 0.001,
        }
    }
}

/// Integer nanometres: the fixed length unit of BoardIR 1.0.0.
///
/// Every IR length is an exact integer count of nanometres. Geometry code may
/// borrow `as_f64()` for trigonometry, but must wrap results with `from_f64`
/// before storing them in IR fields. `to_mm` is the only IR -> IBOM conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Nm(i64);

impl Nm {
    pub const ZERO: Self = Self(0);

    pub const fn new(v: i64) -> Self {
        Self(v)
    }

    /// Quantise a computed f64 length to integer nanometres.
    pub fn from_f64(v: f64) -> Self {
        if !v.is_finite() {
            return Self::ZERO;
        }
        Self(v.round_ties_even() as i64)
    }

    pub const fn as_i64(self) -> i64 {
        self.0
    }

    pub fn as_f64(self) -> f64 {
        self.0 as f64
    }

    pub fn to_mm(self) -> f64 {
        self.0 as f64 / 1_000_000.0
    }

    pub fn to_mil(self) -> f64 {
        self.0 as f64 / 25_400.0
    }
}

impl std::fmt::Display for Nm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Unit marker for the fixed BoardIR 1.0.0 length domain.
///
/// Kept as a serde enum so `layers.units` remains strong-typed, but there is
/// deliberately no user-facing choice: 1.0.0 is always nanometres. The BRD's
/// `BoardUnits` flag and `unit_divisor` only feed [`LengthUnit::scale`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LengthUnit {
    #[default]
    Nm,
}

impl LengthUnit {
    /// Parse the only accepted unit name (case-insensitive).
    ///
    /// # Errors
    ///
    /// Returns an error listing `nm` for anything else. 1.0.0 has no `mm`/`mil` mode.
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.to_ascii_lowercase().as_str() {
            "nm" | "nanometer" | "nanometers" => Ok(Self::Nm),
            other => Err(format!("unknown unit '{}'; expected nm", other)),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Nm => "nm",
        }
    }

    /// Nanometres per raw database unit.
    ///
    /// `board_units.mm_per_unit() * 1e6 / unit_divisor`. For imperial boards
    /// with divisor 1000 this is 25.4 nm/DBU, so callers quantise with
    /// [`Nm::from_f64`] rather than assuming integer per DBU.
    pub fn scale(self, board_units: BoardUnits, unit_divisor: u32) -> f64 {
        board_units.mm_per_unit() * 1_000_000.0 / unit_divisor as f64
    }
}

/// User-facing IBOM output unit. BoardIR 1.0.0 always stores integer nm; this
/// choice only controls the numbers written to IBOM at the projection seam.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputUnit {
    /// Follow the unit declared by the source BRD header (`m_BoardUnits`).
    #[default]
    Auto,
    Mm,
    Mil,
}

impl OutputUnit {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Mm, Self::Mil];

    /// Parse `auto|mm|mil` (case-insensitive), with `millimetre`/`mil` aliases.
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.to_ascii_lowercase().as_str() {
            "auto" | "automatic" => Ok(Self::Auto),
            "mm" | "millimeter" | "millimeters" | "millimetre" | "millimetres" => Ok(Self::Mm),
            "mil" | "mils" => Ok(Self::Mil),
            other => Err(format!(
                "unknown output unit '{other}'; expected auto, mm or mil"
            )),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Mm => "mm",
            Self::Mil => "mil",
        }
    }

    /// Resolve Auto against a board's declared units. Explicit choices never
    /// consult the board. `None` means no board provenance is available (an
    /// imported IR without `source.board_units`); Auto then falls back to mm,
    /// the historical IBOM default, and the caller emits a warning.
    pub const fn resolve(self, board_units: Option<BoardUnits>) -> TargetUnit {
        match self {
            Self::Mm => TargetUnit::Mm,
            Self::Mil => TargetUnit::Mil,
            Self::Auto => match board_units {
                Some(BoardUnits::Mils | BoardUnits::Inches) => TargetUnit::Mil,
                Some(
                    BoardUnits::Millimeters | BoardUnits::Centimeters | BoardUnits::Micrometers,
                ) => TargetUnit::Mm,
                None => TargetUnit::Mm,
            },
        }
    }
}

/// Concrete unit used by the mapper after [`OutputUnit::resolve`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetUnit {
    Mm,
    Mil,
}

impl TargetUnit {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Mm => "mm",
            Self::Mil => "mil",
        }
    }

    /// Nanometres in one output length unit.
    pub const fn nm_per_unit(self) -> f64 {
        match self {
            Self::Mm => 1_000_000.0,
            Self::Mil => 25_400.0,
        }
    }

    /// Scale applied to projection defaults authored in millimetres.
    pub const fn default_scale(self) -> f64 {
        match self {
            Self::Mm => 1.0,
            Self::Mil => 1.0 / 0.0254,
        }
    }
}

/// One row of the reader registry. Only Allegro BRD is registered today.
pub struct FormatDescriptor {
    pub format: InputFormat,
    pub extensions: &'static [&'static str],
}

pub static FORMATS: &[FormatDescriptor] = &[FormatDescriptor {
    format: InputFormat::AllegroBrd,
    extensions: &[".brd"],
}];

/// Detect an input format from a file extension (case-insensitive).
pub fn detect(path: &Path) -> Result<InputFormat, String> {
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy().to_lowercase()))
        .unwrap_or_default();
    for row in FORMATS {
        if row.extensions.contains(&ext.as_str()) {
            return Ok(row.format);
        }
    }
    let known: Vec<&str> = FORMATS
        .iter()
        .flat_map(|row| row.extensions.iter().copied())
        .collect();
    Err(format!(
        "unrecognised input format {:?}; known extensions: {}. \
         Add a reader under src/format/ and register it in FORMATS.",
        path,
        known.join(", ")
    ))
}

/// Convert any supported external board file into the faithful BoardIR core.
///
/// This is the format boundary: callers never construct a parser directly, so
/// future multi-EDA readers can be added without touching downstream code.
///
/// # Errors
///
/// Returns an error when the file extension is unrecognised, the file cannot
/// be read, or the parser rejects the contents (unknown/unsupported version,
/// truncated header, desynchronised object scan, ...). The error string is
/// actionable and distinguishes each failure mode.
pub fn import_board_ir(
    path: &Path,
    cancel: &dyn Fn() -> bool,
) -> crate::error::Result<crate::ir::BoardIr> {
    import_board_ir_as(path, LengthUnit::Nm, cancel)
}

/// Same as [`import_board_ir`], but serialise all lengths in `unit`.
///
/// # Errors
///
/// See [`import_board_ir`]; additionally `unit` is already resolved to a valid
/// [`LengthUnit`] by the caller, so no unit parse error occurs here.
pub fn import_board_ir_as(
    path: &Path,
    unit: LengthUnit,
    cancel: &dyn Fn() -> bool,
) -> crate::error::Result<crate::ir::BoardIr> {
    let buf = std::fs::read(path).map_err(|e| format!("read {:?}: {}", path, e))?;
    import_board_ir_from_bytes(buf, unit, path, cancel)
}

/// Import an external board from bytes already in memory.
///
/// `hint_path` is used only for format detection (extension), provenance and
/// error messages; no file is opened here. Stage 1 borrows the buffer while
/// scanning, stage 2 moves the same allocation — one read, no deep copy
/// (see pitfalls #85). This is the entry point for GUI / daemon callers that
/// hold the board bytes themselves.
///
/// # Errors
///
/// Same failure modes as [`import_board_ir_as`], minus file-read errors.
pub fn import_board_ir_from_bytes(
    bytes: Vec<u8>,
    unit: LengthUnit,
    hint_path: &Path,
    cancel: &dyn Fn() -> bool,
) -> crate::error::Result<crate::ir::BoardIr> {
    match detect(hint_path)? {
        InputFormat::AllegroBrd => {
            let table = ObjectTable::build_from_bytes(&bytes, hint_path, cancel)?;
            let reader = FieldReader::new_from_bytes(&table, bytes, unit)?;
            reader.to_board_ir(cancel)
        }
    }
}

#[cfg(test)]
mod bytes_entry_tests {
    use super::*;

    #[test]
    fn bytes_entry_matches_file_entry_on_a_minimal_brd() {
        // A zero-length buffer with a .brd hint must fail at the same stage as
        // the path entry: both reach ObjectTable::build_from_bytes. This test
        // only asserts dispatch, not BRD parsing correctness.
        let from_bytes =
            import_board_ir_from_bytes(Vec::new(), LengthUnit::Nm, Path::new("x.brd"), &|| false);
        assert!(from_bytes.is_err());
        let err = from_bytes.unwrap_err().to_string();
        assert!(!err.is_empty(), "error text must be actionable");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_brd_case_insensitively() {
        assert_eq!(detect(Path::new("board.brd")), Ok(InputFormat::AllegroBrd));
        assert_eq!(detect(Path::new("board.BRD")), Ok(InputFormat::AllegroBrd));
    }

    #[test]
    fn rejects_unknown_extension_with_actionable_message() {
        let err = detect(Path::new("board.kicad_pcb")).unwrap_err();
        assert!(err.contains(".brd"), "{}", err);
    }

    #[test]
    fn board_units_raw_mapping_matches_kicad() {
        for (raw, want) in [
            (0x01, BoardUnits::Mils),
            (0x02, BoardUnits::Inches),
            (0x03, BoardUnits::Millimeters),
            (0x04, BoardUnits::Centimeters),
            (0x05, BoardUnits::Micrometers),
        ] {
            assert_eq!(BoardUnits::from_raw(raw), Some(want));
            assert_eq!(want.raw(), raw);
        }
        assert_eq!(BoardUnits::from_raw(0x00), None);
        assert_eq!(BoardUnits::from_raw(0x06), None);
        assert_eq!(BoardUnits::from_raw(0xFF), None);
    }

    #[test]
    fn length_unit_parse_and_scale() {
        assert_eq!(LengthUnit::parse("nm"), Ok(LengthUnit::Nm));
        assert_eq!(LengthUnit::parse("NANOMETERS"), Ok(LengthUnit::Nm));
        assert!(LengthUnit::parse("mm").is_err());
        assert!(LengthUnit::parse("mil").is_err());

        // Imperial divisor (1 mil = divisor DBU). Real samples carry 100/1000.
        let scale = LengthUnit::Nm.scale(BoardUnits::Mils, 1000);
        assert!((scale - 25.4).abs() < 1e-12);
        assert!((1000.0 * scale - 25_400.0).abs() < 1e-9);

        // Metric divisor (1 mm = divisor DBU). zhangyu PAD125 raw=31750.
        let scale = LengthUnit::Nm.scale(BoardUnits::Millimeters, 10000);
        assert!((scale - 100.0).abs() < 1e-12);

        // The flag, not divisor magnitude, decides the system: 10000 DBU/mil
        // stays imperial; the other KiCad unit modes scale as declared.
        let scale = LengthUnit::Nm.scale(BoardUnits::Mils, 10000);
        assert!((scale - 2.54).abs() < 1e-12);
        for (units, divisor, raw, want_nm) in [
            (BoardUnits::Inches, 1000, 125.0, 3_175_000.0),
            (BoardUnits::Centimeters, 10000, 1000.0, 1_000_000.0),
            (BoardUnits::Micrometers, 10000, 5000.0, 500.0),
        ] {
            let scale = LengthUnit::Nm.scale(units, divisor);
            assert!((raw * scale - want_nm).abs() < 1e-6);
        }
    }

    #[test]
    fn nm_quantises_once_and_converts_back() {
        assert_eq!(Nm::from_f64(25.4).as_i64(), 25);
        assert_eq!(Nm::from_f64(50.8).as_i64(), 51);
        assert_eq!(Nm::from_f64(-25.4).as_i64(), -25);
        assert_eq!(Nm::from_f64(f64::NAN), Nm::ZERO);
        let nm = Nm::new(3_175_000);
        assert!((nm.to_mm() - 3.175).abs() < 1e-12);
        assert!((nm.to_mil() - 125.0).abs() < 1e-9);
    }

    #[test]
    fn length_unit_serde_matches_schema_enum() {
        assert_eq!(
            serde_json::from_str::<LengthUnit>("\"nm\"").unwrap(),
            LengthUnit::Nm
        );
        assert!(serde_json::from_str::<LengthUnit>("\"mm\"").is_err());
        assert!(serde_json::from_str::<LengthUnit>("\"mil\"").is_err());
        assert!(serde_json::from_str::<LengthUnit>("\"bogus\"").is_err());
        assert_eq!(serde_json::to_string(&LengthUnit::Nm).unwrap(), "\"nm\"");
        assert_eq!(serde_json::to_string(&Nm::new(1)).unwrap(), "1");
        assert!(serde_json::from_str::<Nm>("1.5").is_err());
    }

    #[test]
    fn ir_rejects_unknown_length_unit_at_serde_boundary() {
        let good = r#"{"units":"nm"}"#;
        let layers: crate::ir::Layers = serde_json::from_str(good).unwrap();
        assert_eq!(layers.units, LengthUnit::Nm);

        let bad = r#"{"units":"mil"}"#;
        assert!(serde_json::from_str::<crate::ir::Layers>(bad).is_err());
    }
}
