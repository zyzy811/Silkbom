//! Pure-Rust Allegro .brd binary reader, **stage 1: object-table scan**.
//!
//! This module is format-specific (Allegro V172 binary layout), not tied to
//! any BoardIR document version. There is no "v1 binary parser": BoardIR v1
//! arrives as JSON from the C++ exportJson oracle. `field_reader` (stage 2) uses
//! `ObjectTable` from here because both stages walk the same binary container
//! — that is stage-2-on-stage-1 reuse, not v2-on-v1 coupling.
//!
//! Zero-copy: reads directly from `&[u8]` with explicit little-endian offsets.
//! Two stages:
//!   1. `ObjectTable::build` — scan the file, register every object's key ->
//!      byte offset, advancing each object by its exact size (V172/kAMax
//!      layout). The size table was generated from the C++ `sizeof_until_tail`
//!      (see toolchain/sizeof_dump.cpp) and is authoritative.
//!   2. `field_reader::FieldReader` — read typed fields from those offsets to emit
//!      the faithful-core BoardIR.
//!
//! Correctness gate: build_object_table() type histogram must match the C++
//! parser (toolchain/geom_probe.cpp) object counts exactly. Any sizeof error
//! desynchronizes the whole scan, so this is all-or-nothing.

use ahash::AHashMap;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::brd_version::x1d_span_bytes;
use crate::byte_reader::{decode_brd_text, round_to_word, u16_at, u32_at, u8_at};
use crate::error::{check_cancel, OBJECT_CANCEL_CHECK_INTERVAL};
use crate::format::BoardUnits;

/// KiCad `FILE_HEADER` fields parsed for provenance and future IR/diagnostic
/// use. Names mirror KiCad 10.0.8 verbatim, including `m_Unknown*`; none of
/// these affect geometry today. Offsets live in [`HeaderLayout`].
#[derive(Debug, Clone, Default)]
pub struct ParsedHeaderExtras {
    pub unknown1a: u32,
    /// 0x01 .brd / 0x02 .dra (?) — KiCad marks this "(?)".
    pub file_role: u32,
    pub unknown1b: u32,
    /// 0x09 Allegro / 0x130000 DB Doctor (?) — KiCad marks this "(?)".
    pub writer_program: u32,
    /// Total object count; our scan uses the 0x00 type terminator instead.
    pub object_count: u32,
    pub unknown_magic: u32,
    /// 0x01000000 / 0x04000000 / 0x06000000.
    pub unknown_flags: u32,
    /// 7 u32, pre-V18 semantics unknown.
    pub unknown2_pre_v18: Vec<u32>,
    pub ll_0x06: (u32, u32),
    pub ll_0x0c: (u32, u32),
    pub ll_0x14: (u32, u32),
    pub ll_unknown1: (u32, u32),
    pub ll_0x0a: (u32, u32),
    pub ll_0x1d_1e_1f: (u32, u32),
    pub ll_unknown2: (u32, u32),
    pub ll_0x0c_2: (u32, u32),
    pub ll_unknown3: (u32, u32),
    pub ll_0x36: (u32, u32),
    pub ll_unknown5: (u32, u32),
    pub ll_unknown6: (u32, u32),
    pub ll_0x0a_2: (u32, u32),
    pub unknown3: u32,
    /// 60-byte version string; our version gate still uses `magic`.
    pub allegro_version: String,
    pub unknown4: u32,
    /// 17 u32.
    pub unknown5: Vec<u32>,
    pub unknown6: u32,
    pub unknown7: u32,
    pub unknown8: u32,
    /// 50 u32.
    pub unknown9: Vec<u32>,
    pub unknown10a: u32,
    pub unknown10b: u32,
    pub unknown10c: u32,
    /// 110 u32 skipped by KiCad (`SkipU32(110)`); stored verbatim, unused.
    pub unknown_skip_110: Vec<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct Header {
    pub magic: u32,
    /// Precision denominator at 0x26C; not the unit system.
    pub unit_divisor: u32,
    /// Authoritative unit flag at 0x180 (`FILE_HEADER::m_BoardUnits`).
    pub board_units: BoardUnits,
    /// String-table entry count at 0x194 (`m_StringCount_preV18`). Kept as
    /// parsed provenance; geometry path deliberately never branches on it.
    pub strings_count: u32,
    pub x27_end_offset: u32,
    pub max_key: u32,
    // linked lists as (tail, head): raw LinkedListPtrs is tail@+0, head@+4.
    pub ll_x04: (u32, u32),
    pub ll_x0e_x28: (u32, u32),
    pub ll_x1b: (u32, u32),
    pub ll_x1c: (u32, u32),
    pub ll_x24_x28: (u32, u32),
    pub ll_x2b: (u32, u32),
    pub ll_x2c: (u32, u32),
    pub ll_x03_x30: (u32, u32),
    pub ll_x38: (u32, u32),
    pub x35_start: u32,
    pub x35_end: u32,
    /// Remaining KiCad FILE_HEADER fields, parsed but not projected into IR.
    pub extras: ParsedHeaderExtras,
}

fn read_header(
    b: &[u8],
    layout: &crate::brd_version::HeaderLayout,
) -> crate::error::Result<Header> {
    fn ll(b: &[u8], o: usize) -> (u32, u32) {
        (u32_at(b, o), u32_at(b, o + 4))
    }
    fn u32s(b: &[u8], o: usize, n: usize) -> Vec<u32> {
        (0..n).map(|i| u32_at(b, o + i * 4)).collect()
    }
    fn fixed_ascii(b: &[u8], o: usize, n: usize) -> String {
        let raw = &b[o..o + n];
        let end = raw.iter().position(|&c| c == 0).unwrap_or(n);
        String::from_utf8_lossy(&raw[..end]).trim_end().to_owned()
    }
    let raw_units = u8_at(b, layout.board_units);
    let board_units = BoardUnits::from_raw(raw_units).ok_or_else(|| {
        format!(
            "[E-HEADER-UNITS] unknown BRD board units byte 0x{:02X} at offset 0x{:X}",
            raw_units, layout.board_units
        )
    })?;
    Ok(Header {
        magic: u32_at(b, layout.magic),
        unit_divisor: u32_at(b, layout.unit_divisor),
        board_units,
        strings_count: u32_at(b, layout.strings_count),
        x27_end_offset: u32_at(b, layout.x27_end_offset),
        max_key: u32_at(b, layout.max_key),
        ll_x04: ll(b, layout.ll_x04),
        ll_x0e_x28: ll(b, layout.ll_x0e_x28),
        ll_x1b: ll(b, layout.ll_x1b),
        ll_x1c: ll(b, layout.ll_x1c),
        ll_x24_x28: ll(b, layout.ll_x24_x28),
        ll_x2b: ll(b, layout.ll_x2b),
        ll_x2c: ll(b, layout.ll_x2c),
        ll_x03_x30: ll(b, layout.ll_x03_x30),
        ll_x38: ll(b, layout.ll_x38),
        x35_start: u32_at(b, layout.x35_start),
        x35_end: u32_at(b, layout.x35_end),
        extras: ParsedHeaderExtras {
            unknown1a: u32_at(b, layout.unknown1a),
            file_role: u32_at(b, layout.file_role),
            unknown1b: u32_at(b, layout.unknown1b),
            writer_program: u32_at(b, layout.writer_program),
            object_count: u32_at(b, layout.object_count),
            unknown_magic: u32_at(b, layout.unknown_magic),
            unknown_flags: u32_at(b, layout.unknown_flags),
            unknown2_pre_v18: u32s(b, layout.unknown2_pre_v18, 7),
            ll_0x06: ll(b, layout.ll_0x06),
            ll_0x0c: ll(b, layout.ll_0x0c),
            ll_0x14: ll(b, layout.ll_0x14),
            ll_unknown1: ll(b, layout.ll_unknown1),
            ll_0x0a: ll(b, layout.ll_0x0a),
            ll_0x1d_1e_1f: ll(b, layout.ll_0x1d_1e_1f),
            ll_unknown2: ll(b, layout.ll_unknown2),
            ll_0x0c_2: ll(b, layout.ll_0x0c_2),
            ll_unknown3: ll(b, layout.ll_unknown3),
            ll_0x36: ll(b, layout.ll_0x36),
            ll_unknown5: ll(b, layout.ll_unknown5),
            ll_unknown6: ll(b, layout.ll_unknown6),
            ll_0x0a_2: ll(b, layout.ll_0x0a_2),
            unknown3: u32_at(b, layout.unknown3),
            allegro_version: fixed_ascii(b, layout.allegro_version, 60),
            unknown4: u32_at(b, layout.unknown4),
            unknown5: u32s(b, layout.unknown5, 17),
            unknown6: u32_at(b, layout.unknown6),
            unknown7: u32_at(b, layout.unknown7),
            unknown8: u32_at(b, layout.unknown8),
            unknown9: u32s(b, layout.unknown9, 50),
            unknown10a: u32_at(b, layout.unknown10a),
            unknown10b: u32_at(b, layout.unknown10b),
            unknown10c: u32_at(b, layout.unknown10c),
            unknown_skip_110: u32s(b, layout.unknown_skip_110, 110),
        },
    })
}

/// Derive copper layer count from the x2A custom-layer table.
///
/// Authority: C++ `layer_count()` in parser.cpp. `layers[4].1` is a key into the
/// x2A map; the matching x2A object's `hdr.size` field is the copper layer count.
/// x2A is not registered in the pointer map, so we scan `no_ptr_reg_offsets` for
/// the object whose trailing key matches, then read its u16 size (reference-entry
/// count). The header's `layers[4]` layout is stable across the validated V172 samples.
fn derive_layer_count(
    b: &[u8],
    layers: &[(u32, u32)],
    no_ptr_reg_offsets: &[(u8, usize)],
    entry_size: usize,
    x2a_extra: usize,
) -> Result<u8, String> {
    let target = layers.get(4).map(|pair| pair.1).ok_or_else(|| {
        "[E-LAYER-HEADER] layer map has no entry 4; cannot derive copper layer count".to_owned()
    })?;
    for &(ty, off) in no_ptr_reg_offsets {
        if ty != 0x2A {
            continue;
        }
        if let Some(size) = x2a_layer_size_at(b, off, target, entry_size, x2a_extra) {
            return Ok(size);
        }
    }
    // C++ `layer_count()` prints "Unable to determine layer count" and exits.
    // Never fall back to 4: that silently dropped all inner/B.Cu graphics on
    // 8/12/14-layer boards (multi-sample regression, 2026-11-21).
    Err(format!(
        "[E-LAYER-NO-X2A] no x2A object matches layer-map key {} (target=0x{:X}); \
         refusing to guess a layer count",
        target, target
    ))
}

/// Test whether one x2A layer-table object identifies the layer-map target
/// key, returning the declared copper layer count. The x2A layout is a 4-byte
/// header, kA174+ padding (`x2a_extra`), `size` reference entries of
/// `entry_size` bytes, then the trailing key word. Pure over `(bytes, off,
/// target, layout)` so the boundary checks are testable without a full BRD.
fn x2a_layer_size_at(
    b: &[u8],
    off: usize,
    target: u32,
    entry_size: usize,
    x2a_extra: usize,
) -> Option<u8> {
    if off + 4 > b.len() {
        return None;
    }
    let size = u16_at(b, off + 2) as usize;
    let key_off = off + 4 + x2a_extra + size * entry_size;
    if key_off + 4 <= b.len() && u32_at(b, key_off) == target {
        Some(size.min(u8::MAX as usize) as u8)
    } else {
        None
    }
}

/// Dense key -> (type, offset) lookup for boards whose object keys are compact.
/// Chain walks (zone outlines, keepouts, silk sweeps) follow `next` pointers
/// keyed by u32; a direct index avoids one hash + one random bucket read per
/// segment. Built only when keys are dense enough to stay small; sparse boards
/// keep using `objects` and leave this `None`.
#[derive(Debug)]
pub struct DenseKeyIndex {
    min_key: u32,
    entries: Vec<(u8, usize)>,
}

impl DenseKeyIndex {
    /// Return `None` when a dense layout would waste memory (sparse high keys,
    /// e.g. board 0x77008B08) or when subtype 0 is present (used as sentinel).
    fn from_objects(objects: &AHashMap<u32, (u8, usize)>) -> Option<Self> {
        if objects.is_empty() || objects.values().any(|&(t, _)| t == 0) {
            return None;
        }
        let min = *objects.keys().min()?;
        let max = *objects.keys().max()?;
        let span = u64::from(max) - u64::from(min) + 1;
        if span > objects.len() as u64 * 4 || span > 8_000_000 {
            return None;
        }
        let mut entries = vec![(0u8, 0usize); span as usize];
        for (&k, &v) in objects {
            entries[(k - min) as usize] = v;
        }
        Some(Self {
            min_key: min,
            entries,
        })
    }

    #[inline]
    pub fn get(&self, key: u32) -> Option<(u8, usize)> {
        if key < self.min_key {
            return None;
        }
        let v = *self.entries.get((key - self.min_key) as usize)?;
        (v.0 != 0).then_some(v)
    }
}

/// Object table: key -> byte offset; plus per-type counts and key->type.
pub struct ObjectTable {
    /// Version profile selected from the file magic; owns all layout constants.
    pub profile: &'static crate::brd_version::VersionProfile,
    /// Input file name, used by stage 2 for provenance (no hard-coded sample name).
    pub file_name: String,
    pub file_size: usize,
    pub header: Header,
    pub layer_count: u8,
    /// Key -> (type byte, byte offset). BRD object keys are 32-bit ids that are
    /// NOT dense (some boards carry sparse high ids, e.g. beaglebone_ai64 has
    /// key 0x77008B08), so a dense `Vec` would over-allocate; a `HashMap` stays
    /// the right shape here. Type and offset are stored together so the stage-2
    /// hot loops (segment-chain walks, outline sweep) do a single lookup for
    /// both instead of two independent `offsets`/`types` lookups per object.
    pub objects: AHashMap<u32, (u8, usize)>,
    /// Optional dense lookup for compact key spaces; `None` on sparse boards.
    pub dense: Option<DenseKeyIndex>,
    pub counts: HashMap<u8, usize>,
    pub strings: HashMap<u32, String>,
    pub layers: Vec<(u32, u32)>,
    /// Offsets of the seven `NO_PTR_REG` object types (x1E/x21/x27/x2A/x35/x36/x3B)
    /// that the pointer map deliberately does not register. These are the only
    /// objects that must be found by a scan (x2A for the layer count, x36 for
    /// font definitions); storing just them — a handful per board — replaces a
    /// full `(offset, type)` trace of every object, which cost ~9 MB of resident
    /// heap on a 33 MB board.
    pub no_ptr_reg_offsets: Vec<(u8, usize)>,
    /// Full scan trace (object start offset, type byte) for parity debugging
    /// against the C++ authoritative PARSER_TABLE walk. Retained only under
    /// `parse_debug`; production builds carry `no_ptr_reg_offsets` instead to
    /// avoid a ~9 MB resident allocation.
    #[cfg(feature = "parse_debug")]
    pub scan_log: Vec<(usize, u8)>,
}

/// Bytes consumed by one x03 property record beyond its fixed header, by
/// subtype. Mirrors C++ `parse_x03`: some subtypes add no body, some add a
/// fixed tail, some a size-derived (word-rounded) tail, and 0x6C/0x70/0x74
/// carry nested counts. `None` means an uncalibrated subtype, which callers
/// must treat as fatal (a wrong stride desynchronises the whole object scan).
fn x03_step(
    subtype: u8,
    sub_size: u32,
    n: u32,
    x0: usize,
    x1: usize,
    fixed: usize,
) -> Option<usize> {
    Some(match subtype {
        0x65 => fixed,
        0x64 | 0x66 | 0x67 | 0x6A => fixed + 4,
        0x6D | 0x6E | 0x6F | 0x68 | 0x6B | 0x71 | 0x73 | 0x78 => fixed + round_to_word(sub_size),
        0x69 => fixed + 8,
        0x6C => fixed + 4 + 4 * n as usize,
        0x70 | 0x74 => fixed + 2 + 2 + x1 + 4 * x0,
        0xF6 => fixed + 80,
        _ => return None,
    })
}

/// Advance cursor past a variable-length object body (after the fixed header).
/// `o` is the object start; returns total bytes consumed from object start.
fn object_advance(
    b: &[u8],
    o: usize,
    t: u8,
    fixed: usize,
    profile: &crate::brd_version::VersionProfile,
) -> Result<usize, String> {
    // Every branch below reads fixed-header fields at `o+…`. The caller only
    // guarantees `cursor+4 <= len`, so validate the full fixed header here —
    // otherwise a 4-byte x03 truncated at EOF indexes past the slice in the
    // unchecked `u8_at`/`u16_at`/`u32_at` primitives (data-driven panic).
    let header_end = o
        .checked_add(fixed)
        .ok_or_else(|| format!("[E-OBJECT-TRUNCATED] object header overflow at offset 0x{o:X}"))?;
    if header_end > b.len() {
        return Err(format!(
            "[E-OBJECT-TRUNCATED] x{:02X} at offset 0x{o:X}: need {fixed} header bytes, \
             only {} remain",
            t,
            b.len().saturating_sub(o)
        ));
    }
    // Unknown subtypes are fatal (C++ `exit(1)` in parse_x03/parse_x36): a
    // wrong stride desynchronises every following object. Return a typed,
    // actionable error instead of guessing a step (ADR-001 fail-loud).
    let unsupported = |what: &str, code: u16| -> String {
        format!(
            "[E-SUBTYPE-UNKNOWN] x{:02X} {} 0x{:02X} at offset 0x{:X}: \
             no calibrated step; refusing to continue the object scan",
            t, what, code, o
        )
    };
    match t {
        0x03 => {
            // parse_x03: switch on subtype.t (offset 16; size @ offset 18)
            let st = u8_at(b, o + 16);
            let sub_size = u16_at(b, o + 18) as u32;
            // Nested counts are read only for the subtypes that use them, so
            // the byte bounds stay exactly as before (u16/u32_at are unchecked).
            let step = match st {
                0x6C => x03_step(st, sub_size, u32_at(b, o + fixed), 0, 0, fixed),
                0x70 | 0x74 => x03_step(
                    st,
                    sub_size,
                    0,
                    u16_at(b, o + fixed) as usize,
                    u16_at(b, o + fixed + 2) as usize,
                    fixed,
                ),
                _ => x03_step(st, sub_size, 0, 0, 0, fixed),
            };
            step.ok_or_else(|| unsupported("subtype", st as u16))
        }
        0x1C => {
            // parse_x1C: fixed; n@2 (u8), layer_count@44 (u16)
            let n = b[o + 2] as usize;
            let layer_count = u16_at(b, o + 44) as usize;
            let t13_count = 21 + layer_count * 4; // >= kA172
                                                  // T1CPad<kA172> has trailing un11[20] etc. already in `fixed`;
                                                  // C++ skips n*40 (kAMax layout per parser.cpp line 130).
            Ok(fixed + t13_count * 36 + 4 + n * 40)
        }
        0x1D => {
            let size_a = u16_at(b, o + 20) as usize;
            let size_b = u16_at(b, o + 22) as usize;
            Ok(x1d_span_bytes(fixed, size_a, size_b)) // >= kA172
        }
        0x1E => {
            // x1E_hdr: t,k,un1 (12), un2/un3 (4), str_ptr (4), size (4) = 24
            let size = u32_at(b, o + 20) as usize;
            Ok(fixed + round_to_word(size as u32) + 4)
        }
        0x1F => {
            let size = u16_at(b, o + 26) as usize;
            Ok(fixed + size * profile.x1f_stride + 8)
        }
        0x21 => {
            // parse_x21 skips ABSOLUTE byte counts from object start (fixed header
            // is included in each; do NOT add `fixed`). Sizes from x21_sizes.cpp.
            let r = u16_at(b, o + 2);
            let size = u32_at(b, o + 4) as usize;
            // A zero stride would leave `cursor` unchanged and spin forever
            // (the cancel callback is only polled every N objects). Reject it.
            if size == 0 {
                return Err(format!(
                    "[E-OBJECT-STEP-ZERO] x21 at offset 0x{o:X}: size is zero"
                ));
            }
            Ok(match r {
                1304 => 180,         // sizeof(stackup_material)
                14093 => size,       // skip(i->size)
                0x0407 => 20 + 1028, // sizeof_until_tail(meta_netlist_path)+1028
                _ => size,           // skip(i->size) — total, not fixed+size
            })
        }
        0x27 => Ok(fixed), // parse_x27 jumps to x27_end_offset-1 (handled by caller)
        0x2A => {
            let size = u16_at(b, o + 2) as usize;
            // kA164+ reference entries. Entry size, the kA174+ header padding
            // (`x2a_extra`), and the trailing 4-byte `k` word are all accounted
            // for here.
            Ok(fixed + size * profile.x2a_reference_entry_size + profile.x2a_extra + 4)
        }
        0x31 => {
            let len = u16_at(b, o + 22) as u32;
            Ok(fixed + if len > 0 { round_to_word(len) } else { 0 })
        }
        0x35 => Ok(124),
        0x36 => {
            let c = u16_at(b, o + 2);
            let size = u32_at(b, o + 16) as usize;
            // Step sizes are version-specific (toolchain/ctrl_v172.cpp for V172).
            // Unknown subtype => C++ exit(1); never advance by a zero step.
            let step = profile
                .x36_step(c)
                .ok_or_else(|| unsupported("subtype", c))?;
            Ok(fixed + size * step)
        }
        0x3B => {
            let len = u32_at(b, o + 4) as usize;
            Ok(fixed + round_to_word(len as u32))
        }
        0x3C => {
            let size = u32_at(b, o + profile.x3c_size_off) as usize;
            Ok(fixed + size * 4)
        }
        // Reached only after `fixed_size(t)` succeeded, so this is a defensive
        // guard rather than an expected path.
        _ => Ok(fixed),
    }
}

#[derive(Debug, Default)]
struct ObjectIndex {
    objects: AHashMap<u32, (u8, usize)>,
    counts: HashMap<u8, usize>,
    no_ptr_reg_offsets: Vec<(u8, usize)>,
    #[cfg(feature = "parse_debug")]
    scan_log: Vec<(usize, u8)>,
}

/// Read `(key, value)` pairs from the fixed layer map. Taking `start`/`count`
/// explicitly keeps this stage testable without constructing a fake profile.
fn read_layer_map(b: &[u8], start: usize, count: usize) -> crate::error::Result<Vec<(u32, u32)>> {
    let layer_end = start.checked_add(count * 8).ok_or_else(|| {
        format!("layer map offset overflow: start=0x{start:X}, count={count} at offset 0x{start:X}")
    })?;
    if b.len() < layer_end {
        return Err(format!(
            "layer map truncated: need {} bytes, file has {} (start=0x{:X}, count={})",
            layer_end,
            b.len(),
            start,
            count
        )
        .into());
    }
    let mut layers = Vec::with_capacity(count);
    let mut p = start;
    for _ in 0..count {
        layers.push((u32_at(b, p), u32_at(b, p + 4)));
        p += 8;
    }
    Ok(layers)
}

/// Read the NUL-terminated string table into `(key, text)` pairs and return the
/// cursor at the first object. Kept separate from the object scan so odd-length
/// strings, missing terminators and cancellation can be tested with a tiny
/// synthetic buffer instead of a full board.
fn read_string_table(
    b: &[u8],
    header: &Header,
    profile: &crate::brd_version::VersionProfile,
    cancel: &dyn Fn() -> bool,
) -> crate::error::Result<(HashMap<u32, String>, usize)> {
    let mut strings = HashMap::new();
    let mut sp = profile.header.string_table_start;
    if b.len() < sp {
        return Err(format!(
            "string table starts at 0x{sp:X} but file has {} bytes",
            b.len()
        )
        .into());
    }
    for si in 0..header.strings_count {
        if (si as usize).is_multiple_of(OBJECT_CANCEL_CHECK_INTERVAL) {
            check_cancel(cancel, "parse")?;
        }
        let id_end = sp.checked_add(4).ok_or_else(|| {
            format!("string table id overflow at offset 0x{sp:X}, entry index {si}")
        })?;
        if id_end > b.len() {
            return Err(format!(
                "string table truncated at id: need 4 bytes at offset 0x{sp:X}, file has {} (entry index {si})",
                b.len()
            )
            .into());
        }
        let id = u32_at(b, sp);
        sp = id_end;
        let start = sp;
        while sp < b.len() && b[sp] != 0 {
            sp += 1;
        }
        if sp >= b.len() {
            return Err(format!(
                "string id {id} has no NUL terminator: text started at offset 0x{start:X}, file has {} bytes (entry index {si})",
                b.len()
            )
            .into());
        }
        let slen = sp - start;
        #[cfg(feature = "parse_debug")]
        if si < 3 || si >= header.strings_count.saturating_sub(2) {
            log::trace!(
                stage = "string_table",
                index = si,
                offset = (start - 4) as u64,
                id = id,
                len = slen;
                "[rust] string table entry"
            );
        }
        strings.insert(id, decode_brd_text(&b[start..sp]));
        // C++ strlen does NOT advance cur_addr; skip() advances from the
        // string START by round_to_word(len+1), not from the NUL position.
        let next = start
            .checked_add(round_to_word((slen + 1) as u32))
            .ok_or_else(|| {
                format!("string table advance overflow: string id {id} at offset 0x{start:X}")
            })?;
        if next > b.len() {
            return Err(format!(
                "string id {id} truncated while advancing: text at offset 0x{start:X}, next=0x{next:X}, file has {} bytes",
                b.len()
            )
            .into());
        }
        sp = next;
    }

    #[cfg(feature = "parse_debug")]
    log::trace!(
        stage = "string_table_done",
        count = header.strings_count,
        offset = sp as u64,
        byte = b.get(sp).copied().unwrap_or(0);
        "[rust] string table complete"
    );
    Ok((strings, sp))
}

/// Walk the object region from `cursor` to the terminator/x27 jump, collecting
/// key->offset registration, type counts and the few unregistered objects that
/// stage 2 needs (layer count, font table). Returns data only; file I/O and
/// layer-count derivation stay in `build_from_bytes`.
fn scan_objects(
    b: &[u8],
    header: &Header,
    profile: &crate::brd_version::VersionProfile,
    cursor: usize,
    cancel: &dyn Fn() -> bool,
) -> crate::error::Result<ObjectIndex> {
    let mut index = ObjectIndex::default();
    let mut cursor = cursor;
    let mut scanned = 0usize;
    #[cfg(feature = "parse_debug")]
    let mut scan_trace: Vec<(u8, u32, u32)> = Vec::new();

    while cursor + 4 <= b.len() {
        if scanned.is_multiple_of(OBJECT_CANCEL_CHECK_INTERVAL) {
            check_cancel(cancel, "parse")?;
        }
        scanned += 1;
        let t = b[cursor];
        if t == 0x00 {
            #[cfg(feature = "parse_debug")]
            log::trace!(
                stage = "scan_end",
                offset = cursor as u64,
                obj_type = 0u64;
                "[rust] t=0 break; last objects: {:?}", scan_trace
            );
            break;
        }
        // Record every object start BEFORE the x27 jump so the trace aligns
        // 1:1 with the C++ authoritative PARSER_TABLE walk (x27 is a real object).
        #[cfg(feature = "parse_debug")]
        index.scan_log.push((cursor, t));
        if profile.no_ptr_reg.contains(&t) {
            index.no_ptr_reg_offsets.push((t, cursor));
        }
        if t == 0x27 {
            // Malformed files could carry an end offset below the jump-back,
            // which would underflow `usize` (panic in debug, huge value in
            // release). Reject explicitly instead of scanning into garbage.
            let jump = header.x27_end_offset as usize;
            let back = profile.header.x27_jump_back;
            let target = jump.checked_sub(back).ok_or_else(|| {
                format!(
                    "invalid x27 jump at offset 0x{cursor:X}: end 0x{:X} < jump-back 0x{:X}",
                    jump, back
                )
            })?;
            // x27 sits near the end of the object region. A target at or
            // before the current cursor would re-scan the same x27 forever
            // (target == cursor) or walk backwards into already-scanned bytes
            // (target < cursor). checked_sub only rules out underflow, not
            // a non-forward jump, so reject that here explicitly.
            if target <= cursor {
                return Err(format!(
                    "invalid x27 jump at offset 0x{cursor:X}: target 0x{target:X} is not forward \
                     (end 0x{jump:X}, jump-back 0x{back:X})"
                )
                .into());
            }
            #[cfg(feature = "parse_debug")]
            log::trace!(
                stage = "x27_jump",
                offset = cursor as u64,
                target = target as u64;
                "[rust] x27 jump"
            );
            cursor = target;
            continue;
        }
        let fixed = match profile.fixed_size(t) {
            Some(s) => s,
            None => {
                #[cfg(feature = "parse_debug")]
                log::trace!(
                    stage = "scan_stuck",
                    offset = cursor as u64,
                    obj_type = t as u64;
                    "[rust] stuck; last objects: {:?}", scan_trace
                );
                return Err(format!("stuck at type 0x{:02X} @ offset 0x{:X}", t, cursor).into());
            }
        };
        let k = u32_at(b, cursor + 4); // key is at +4 for most objects
        #[cfg(feature = "parse_debug")]
        {
            scan_trace.push((t, cursor as u32, k));
            if scan_trace.len() > 12 {
                scan_trace.remove(0);
            }
        }
        // Only parsers that call C++ `default_parser` register into `fs.ptrs`.
        // Seven parse_* functions skip registration (verified against
        // PCBNexus/brd_parser <https://github.com/PCBNexus/brd_parser> lib/parser/parser.cpp): x1E, x21, x27, x2A,
        // x35, x36, x3B. A duplicate key from one of these must NOT clobber
        // an earlier real object: a no-registration parser can reuse a key
        // that belongs to a real placed object. C++ never registers those
        // types, so the earlier object must stay. x27 is handled above.
        if !profile.no_ptr_reg.contains(&t) {
            index.objects.insert(k, (t, cursor));
        }
        *index.counts.entry(t).or_default() += 1;
        let adv = object_advance(b, cursor, t, fixed, profile)?;
        if adv == 0 {
            return Err(
                format!("[E-OBJECT-STEP-ZERO] x{t:02X} at offset 0x{cursor:X}: zero step").into(),
            );
        }
        let next = cursor.checked_add(adv).ok_or_else(|| {
            format!("[E-OBJECT-STEP-OVERFLOW] x{t:02X} at offset 0x{cursor:X}: +{adv}")
        })?;
        if next > b.len() {
            return Err(format!(
                "[E-OBJECT-TRUNCATED] x{t:02X} step at offset 0x{cursor:X} exceeds file by {}",
                next - b.len()
            )
            .into());
        }
        cursor = next;
    }

    Ok(index)
}

impl ObjectTable {
    /// Scan a `.brd` and build the object table (stage 1).
    ///
    /// # Errors
    ///
    /// Returns an error when the file is too small, the magic selects an
    /// unsupported or uncalibrated version, the header/layer-map/string-table
    /// is truncated, an unknown object subtype has no calibrated stride, or
    /// the x2A layer-count key cannot be resolved. Each failure mode is
    /// distinguished by a stable error prefix (`E-LAYER-*`, `E-SUBTYPE-*`, ...).
    pub fn build(path: &Path, cancel: &dyn Fn() -> bool) -> crate::error::Result<Self> {
        let b = fs::read(path).map_err(|e| format!("read {:?}: {}", path, e))?;
        Self::build_from_bytes(&b, path, cancel)
    }

    /// Stage-1 scan over an already-read BRD buffer.
    ///
    /// The product path shares one file read with stage 2 (`FieldReader`);
    /// `path` is still passed for the `file_name` field and stable error text.
    /// Kept separate from [`Self::build`] so existing probes/callers that only
    /// need stage 1 do not have to manage a buffer themselves.
    pub fn build_from_bytes(
        b: &[u8],
        path: &Path,
        cancel: &dyn Fn() -> bool,
    ) -> crate::error::Result<Self> {
        if b.len() < 1024 {
            return Err("file too small".into());
        }
        // Single version gate: magic -> profile. Unknown and known-but-uncalibrated
        // versions are rejected here, before any object scan can silently drop data.
        let profile = crate::brd_version::require_supported(u32_at(b, 0))?;
        let header = read_header(b, &profile.header)?;
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "<unknown>".to_owned());

        let layers = read_layer_map(
            b,
            profile.header.layer_map_start,
            profile.header.layer_map_count,
        )?;

        let (strings, object_cursor) = read_string_table(b, &header, profile, cancel)?;
        let ObjectIndex {
            objects,
            counts,
            no_ptr_reg_offsets,
            #[cfg(feature = "parse_debug")]
            scan_log,
        } = scan_objects(b, &header, profile, object_cursor, cancel)?;

        // Copper layer count, mirroring C++ `layer_count()` (parser.cpp:23):
        //   ptr = layers[4].second; x2A = x2A_map[ptr];
        //   return x2A.references ? reference_entries.size() : local_entries.size().
        // V172 uses reference entries (12 bytes each); x2A.hdr.size@+2 is the count,
        // and x2A.k sits after the entries. x2A is in NO_PTR_REG so it is absent
        // from `offsets` -- locate it via scan_log and match its key to layers[4].
        // Curated samples span 4, 8 and 12 copper layers; a hardcoded 4
        // silently dropped inner-layer tracks+zones on deeper boards.
        let layer_count = derive_layer_count(
            b,
            &layers,
            &no_ptr_reg_offsets,
            profile.x2a_reference_entry_size,
            profile.x2a_extra,
        )?;

        let file_size = b.len();
        let dense = DenseKeyIndex::from_objects(&objects);
        Ok(Self {
            profile,
            file_name,
            file_size,
            header,
            layer_count,
            objects,
            dense,
            counts,
            strings,
            layers,
            no_ptr_reg_offsets,
            #[cfg(feature = "parse_debug")]
            scan_log,
        })
    }

    /// NUL-terminated string by key from the string table.
    pub fn string(&self, key: u32) -> Option<&str> {
        self.strings.get(&key).map(|s| s.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brd_version::{V172, V174};

    #[test]
    fn x03_step_covers_all_calibrated_subtype_families() {
        let f = 20usize;
        let sz = 6u32; // word-rounds to 8
        let n = 3u32;
        let (x0, x1) = (2usize, 5usize);
        // No body / fixed tail / size-derived / nested-count families.
        assert_eq!(x03_step(0x65, sz, n, x0, x1, f), Some(f));
        for sub in [0x64u8, 0x66, 0x67, 0x6A] {
            assert_eq!(x03_step(sub, sz, n, x0, x1, f), Some(f + 4));
        }
        for sub in [0x6Du8, 0x6E, 0x6F, 0x68, 0x6B, 0x71, 0x73, 0x78] {
            assert_eq!(x03_step(sub, sz, n, x0, x1, f), Some(f + 8));
        }
        assert_eq!(x03_step(0x69, sz, n, x0, x1, f), Some(f + 8));
        assert_eq!(x03_step(0x6C, sz, n, x0, x1, f), Some(f + 4 + 12));
        for sub in [0x70u8, 0x74] {
            assert_eq!(x03_step(sub, sz, n, x0, x1, f), Some(f + 4 + x1 + 4 * x0));
        }
        assert_eq!(x03_step(0xF6, sz, n, x0, x1, f), Some(f + 80));
        // Uncalibrated subtype must be fatal, never a guessed stride.
        assert_eq!(x03_step(0xAB, sz, n, x0, x1, f), None);
    }

    #[test]
    fn x2a_layer_size_at_matches_key_and_clamps_count() {
        // x2A body: 4-byte header (size at +2), `size` entries, trailing key.
        // entry_size=4, x2a_extra=0, size=12 -> key at off+4+48.
        let target = 0x1234_5678u32;
        let mut b = vec![0u8; 4 + 12 * 4 + 4];
        b[2..4].copy_from_slice(&12u16.to_le_bytes());
        b[52..56].copy_from_slice(&target.to_le_bytes());
        assert_eq!(x2a_layer_size_at(&b, 0, target, 4, 0), Some(12));
        // Wrong trailing key is not a match.
        assert_eq!(x2a_layer_size_at(&b, 0, 0, 4, 0), None);
    }

    #[test]
    fn x2a_layer_size_at_respects_padding_and_truncation() {
        let target = 0xABCDu32;
        // With x2a_extra=4 the key shifts 4 bytes later.
        let mut b = vec![0u8; 4 + 4 + 4 + 4];
        b[2..4].copy_from_slice(&1u16.to_le_bytes());
        b[12..16].copy_from_slice(&target.to_le_bytes());
        assert_eq!(x2a_layer_size_at(&b, 0, target, 4, 4), Some(1));
        // Same bytes without padding: key word would land inside entries.
        assert_eq!(x2a_layer_size_at(&b, 0, target, 4, 0), None);
        // Truncated header returns None instead of reading past the end.
        assert_eq!(x2a_layer_size_at(&[0, 0], 0, target, 4, 0), None);
    }

    #[test]
    fn unknown_x03_subtype_is_fatal_not_silent() {
        // subtype byte at +16; 0xAB has no calibrated stride in C++ or Rust.
        let mut b = vec![0u8; 64];
        b[16] = 0xAB;
        let err = object_advance(&b, 0, 0x03, V172.fixed_size(0x03).unwrap(), &V172)
            .expect_err("unknown x03 subtype must fail");
        assert!(err.contains("E-SUBTYPE-UNKNOWN"), "{}", err);
        assert!(err.contains("0xAB"), "{}", err);
    }

    #[test]
    fn unknown_x36_subtype_is_fatal_not_zero_step() {
        // code at +2, size at +16; unknown code previously advanced 0 bytes.
        let mut b = vec![0u8; 64];
        b[2] = 0xFF;
        b[3] = 0xFF;
        let err = object_advance(&b, 0, 0x36, V172.fixed_size(0x36).unwrap(), &V172)
            .expect_err("unknown x36 subtype must fail");
        assert!(err.contains("E-SUBTYPE-UNKNOWN"), "{}", err);
    }

    #[test]
    fn missing_x2a_layer_table_is_fatal_not_four() {
        let layers = vec![(0, 0), (0, 0), (0, 0), (0, 0), (0, 0x1234)];
        let err = derive_layer_count(&[], &layers, &[], 12, 0).expect_err("no fallback to 4");
        assert!(err.contains("E-LAYER-NO-X2A"), "{}", err);
    }

    #[test]
    fn known_x36_subtype_uses_calibrated_step() {
        let mut b = vec![0u8; 128];
        b[2] = 0x08; // font table subtype
        b[16] = 1; // size @ +16 (u32 LE) = 1 item
        let adv = object_advance(&b, 0, 0x36, V172.fixed_size(0x36).unwrap(), &V172).unwrap();
        assert_eq!(adv, V172.fixed_size(0x36).unwrap() + 64);
    }

    #[test]
    fn layer_map_reads_pairs_and_rejects_truncation() {
        let mut b = vec![0u8; 16];
        b[0..4].copy_from_slice(&0xAAu32.to_le_bytes());
        b[4..8].copy_from_slice(&0xBBu32.to_le_bytes());
        b[8..12].copy_from_slice(&0xCCu32.to_le_bytes());
        b[12..16].copy_from_slice(&0xDDu32.to_le_bytes());

        assert_eq!(
            read_layer_map(&b, 0, 2).unwrap(),
            vec![(0xAA, 0xBB), (0xCC, 0xDD)]
        );
        let err = read_layer_map(&b, 0, 3).unwrap_err().to_string();
        assert!(err.contains("layer map truncated"), "{err}");
        assert!(err.contains("start=0x0"), "{err}");
        assert!(err.contains("count=3"), "{err}");
    }

    #[test]
    fn layer_map_offset_overflow_reports_start_and_count() {
        let err = read_layer_map(&[0u8; 8], usize::MAX, 2)
            .unwrap_err()
            .to_string();
        assert!(err.contains("layer map offset overflow"), "{err}");
        assert!(err.contains("count=2"), "{err}");
    }

    #[test]
    fn string_table_advances_from_start_and_decodes_latin1() {
        let start = V172.header.string_table_start;
        let mut b = vec![0u8; start + 32];
        b[start..start + 4].copy_from_slice(&1u32.to_le_bytes());
        b[start + 4..start + 7].copy_from_slice(b"A\xB5\0");
        b[start + 8..start + 12].copy_from_slice(&2u32.to_le_bytes());
        b[start + 12..start + 16].copy_from_slice(b"CDE\0");
        let header = Header {
            strings_count: 2,
            ..Header::default()
        };

        let (strings, cursor) = read_string_table(&b, &header, &V172, &|| false).unwrap();

        assert_eq!(strings.get(&1).map(String::as_str), Some("Aµ"));
        assert_eq!(strings.get(&2).map(String::as_str), Some("CDE"));
        assert_eq!(cursor, start + 16);
    }

    #[test]
    fn string_table_without_terminator_is_fatal() {
        let start = V172.header.string_table_start;
        let mut b = vec![0u8; start + 8];
        b[start..start + 4].copy_from_slice(&7u32.to_le_bytes());
        b[start + 4] = b'A';
        b[start + 5] = b'B';
        b[start + 6] = b'C';
        b[start + 7] = b'D';
        let header = Header {
            strings_count: 1,
            ..Header::default()
        };

        let err = read_string_table(&b, &header, &V172, &|| false)
            .expect_err("unterminated string must fail");

        let err = err.to_string();
        assert!(err.contains("no NUL terminator"), "{err}");
        // The reported offset is where the text starts (after the 4-byte id).
        assert!(err.contains(&format!("offset 0x{:X}", start + 4)), "{err}");
    }

    #[test]
    fn string_table_truncated_at_id_reports_offset() {
        let start = V172.header.string_table_start;
        let b = vec![0u8; start + 2]; // id needs 4 bytes but only 2 remain
        let header = Header {
            strings_count: 1,
            ..Header::default()
        };

        let err = read_string_table(&b, &header, &V172, &|| false)
            .expect_err("truncated string id must fail")
            .to_string();

        assert!(err.contains("string table truncated at id"), "{err}");
        assert!(err.contains(&format!("offset 0x{start:X}")), "{err}");
    }

    #[test]
    fn string_table_advance_truncation_reports_id_and_offset() {
        let start = V172.header.string_table_start;
        let mut b = vec![0u8; start + 10];
        b[start..start + 4].copy_from_slice(&9u32.to_le_bytes());
        b[start + 4..start + 10].copy_from_slice(b"ABCDE\0"); // slen=5, next=start+12 > len
        let header = Header {
            strings_count: 1,
            ..Header::default()
        };

        let err = read_string_table(&b, &header, &V172, &|| false)
            .expect_err("truncated advance must fail")
            .to_string();

        assert!(err.contains("truncated while advancing"), "{err}");
        assert!(err.contains("string id 9"), "{err}");
        // The reported offset is where the text starts (after the 4-byte id).
        assert!(err.contains(&format!("offset 0x{:X}", start + 4)), "{err}");
    }

    #[test]
    fn object_scan_registers_only_real_objects() {
        let x35_fixed = V172.fixed_size(0x35).unwrap();
        let x0a_fixed = V172.fixed_size(0x0A).unwrap();
        let second = x35_fixed;
        let mut b = vec![0u8; second + x0a_fixed + 4];
        b[0] = 0x35; // no-ptr-reg font object
        b[4..8].copy_from_slice(&0x1111u32.to_le_bytes());
        b[second] = 0x0A; // registered object
        b[second + 4..second + 8].copy_from_slice(&0x2222u32.to_le_bytes());

        let index = scan_objects(&b, &Header::default(), &V172, 0, &|| false).unwrap();

        assert_eq!(index.objects.get(&0x2222), Some(&(0x0A, second)));
        assert_eq!(index.no_ptr_reg_offsets, vec![(0x35, 0)]);
        assert_eq!(index.counts.get(&0x35), Some(&1));
        assert_eq!(index.counts.get(&0x0A), Some(&1));
    }

    #[test]
    fn object_scan_applies_x27_jump_before_scanning_next_object() {
        let target = V172.fixed_size(0x35).unwrap();
        let mut b = vec![0u8; target + V172.fixed_size(0x0A).unwrap() + 4];
        b[0] = 0x27;
        b[target] = 0x0A;
        b[target + 4..target + 8].copy_from_slice(&0x3333u32.to_le_bytes());
        let header = Header {
            x27_end_offset: (target + 1) as u32,
            ..Header::default()
        };

        let index = scan_objects(&b, &header, &V172, 0, &|| false).unwrap();

        assert_eq!(index.objects.get(&0x3333), Some(&(0x0A, target)));
        assert_eq!(index.no_ptr_reg_offsets, vec![(0x27, 0)]);
        assert!(!index.counts.contains_key(&0x27));
    }

    #[test]
    fn metadata_object_steps_land_on_next_record() {
        // 0x29 (.dra pin) and 0x3E (ordered key list) are metadata-only;
        // their strides come from KiCad/BoardRipper parsers, not the C++
        // sizeof dump. A wrong step would desynchronise the whole scan.
        for (profile, t, step) in [
            (&V172, 0x29u8, 55usize),
            (&V172, 0x3Eu8, 44usize),
            (&V174, 0x29u8, 55usize),
            (&V174, 0x3Eu8, 44usize),
        ] {
            let mut b = vec![0u8; step + 1];
            b[0] = t;
            b[step] = 0x00; // terminator: exact step is required to see it
            let index = scan_objects(&b, &Header::default(), profile, 0, &|| false)
                .unwrap_or_else(|e| panic!("x{t:02X} step {step} failed: {e}"));
            assert_eq!(index.counts.get(&t), Some(&1), "x{t:02X} not counted");
        }
    }

    #[test]
    fn object_scan_rejects_x27_jump_below_jump_back() {
        let header = Header {
            x27_end_offset: 0,
            ..Header::default()
        };
        let b = [0x27u8, 0, 0, 0, 0, 0, 0, 0];

        let err = scan_objects(&b, &header, &V172, 0, &|| false)
            .expect_err("underflowing x27 jump must fail");

        let err = err.to_string();
        assert!(err.contains("invalid x27 jump"), "{err}");
        assert!(err.contains("offset 0x0"), "{err}");
    }

    #[test]
    fn header_layout_locks_all_kicad_offsets() {
        // Freeze every KiCad FILE_HEADER offset we parse. A layout refactor
        // must not silently turn a known field back into an unparsed unknown.
        let h = V172.header;
        assert_eq!(h.magic, 0x000);
        assert_eq!(h.unknown1a, 0x004);
        assert_eq!(h.file_role, 0x008);
        assert_eq!(h.unknown1b, 0x00C);
        assert_eq!(h.writer_program, 0x010);
        assert_eq!(h.object_count, 0x014);
        assert_eq!(h.unknown_magic, 0x018);
        assert_eq!(h.unknown_flags, 0x01C);
        assert_eq!(h.unknown2_pre_v18, 0x020);
        assert_eq!(h.ll_x04, 0x03C);
        assert_eq!(h.ll_0x06, 0x044);
        assert_eq!(h.ll_0x0c, 0x04C);
        assert_eq!(h.ll_x0e_x28, 0x054);
        assert_eq!(h.ll_0x14, 0x05C);
        assert_eq!(h.ll_x1b, 0x064);
        assert_eq!(h.ll_x1c, 0x06C);
        assert_eq!(h.ll_x24_x28, 0x074);
        assert_eq!(h.ll_unknown1, 0x07C);
        assert_eq!(h.ll_x2b, 0x084);
        assert_eq!(h.ll_x03_x30, 0x08C);
        assert_eq!(h.ll_0x0a, 0x094);
        assert_eq!(h.ll_0x1d_1e_1f, 0x09C);
        assert_eq!(h.ll_unknown2, 0x0A4);
        assert_eq!(h.ll_x38, 0x0AC);
        assert_eq!(h.ll_x2c, 0x0B4);
        assert_eq!(h.ll_0x0c_2, 0x0BC);
        assert_eq!(h.ll_unknown3, 0x0C4);
        assert_eq!(h.x35_start, 0x0CC);
        assert_eq!(h.x35_end, 0x0D0);
        assert_eq!(h.ll_0x36, 0x0D4);
        assert_eq!(h.ll_unknown5, 0x0DC);
        assert_eq!(h.ll_unknown6, 0x0E4);
        assert_eq!(h.ll_0x0a_2, 0x0EC);
        assert_eq!(h.unknown3, 0x0F4);
        assert_eq!(h.allegro_version, 0x0F8);
        assert_eq!(h.unknown4, 0x134);
        assert_eq!(h.max_key, 0x138);
        assert_eq!(h.unknown5, 0x13C);
        assert_eq!(h.board_units, 0x180);
        assert_eq!(h.unknown6, 0x184);
        assert_eq!(h.unknown7, 0x188);
        assert_eq!(h.x27_end_offset, 0x18C);
        assert_eq!(h.unknown8, 0x190);
        assert_eq!(h.strings_count, 0x194);
        assert_eq!(h.unknown9, 0x198);
        assert_eq!(h.unknown10a, 0x260);
        assert_eq!(h.unknown10b, 0x264);
        assert_eq!(h.unknown10c, 0x268);
        assert_eq!(h.unit_divisor, 0x26C);
        assert_eq!(h.unknown_skip_110, 0x270);
        assert_eq!(h.layer_map_start, 0x430); // KiCad 0x428 + leading {0,0}
        assert_eq!(h.string_table_start, 0x1200);
    }

    #[test]
    fn read_header_parses_unit_flag_and_string_count() {
        // Need 0x428 for the 110-u32 unknown block after the divisor.
        let mut b = vec![0u8; 0x500];
        b[V172.header.magic..V172.header.magic + 4].copy_from_slice(&0x0014_0400u32.to_le_bytes());
        b[0x180] = 0x03;
        b[0x194..0x198].copy_from_slice(&599u32.to_le_bytes());
        b[0x26C..0x270].copy_from_slice(&10_000u32.to_le_bytes());

        let header = read_header(&b, &V172.header).expect("header");
        assert_eq!(header.board_units, BoardUnits::Millimeters);
        assert_eq!(header.strings_count, 599);
        assert_eq!(header.unit_divisor, 10_000);
    }

    #[test]
    fn read_header_rejects_unknown_unit_flag() {
        let mut b = vec![0u8; 0x280];
        b[0x180] = 0x07;
        let err = read_header(&b, &V172.header)
            .expect_err("unknown KiCad board units byte must fail")
            .to_string();
        assert!(err.contains("E-HEADER-UNITS"), "{err}");
        assert!(err.contains("0x07"), "{err}");
        assert!(err.contains("0x180"), "{err}");
    }

    #[test]
    fn repo_samples_expose_header_unit_flag_and_string_count() {
        let manifest = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/samples_manifest.json"
        ))
        .expect("samples manifest");
        let manifest: serde_json::Value = serde_json::from_str(&manifest).expect("manifest JSON");
        let samples = manifest["samples"].as_array().expect("samples array");
        assert!(!samples.is_empty());

        for sample in samples {
            let name = sample["name"].as_str().expect("sample name");
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("data/samples")
                .join(sample["path"].as_str().expect("sample path"));
            let b = std::fs::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
            let header = read_header(&b, &V172.header).unwrap_or_else(|e| panic!("{name}: {e}"));

            assert!(
                matches!(
                    header.board_units,
                    BoardUnits::Mils | BoardUnits::Millimeters
                ),
                "{name}: unexpected board units {:?}",
                header.board_units
            );
            assert!(header.strings_count > 0, "{name}: missing 0x194 count");
            // Current corpus only uses 1 DBU/mil or 1 DBU/mm; the assertion is
            // evidence the flag is real, not a replacement for the divisor.
            assert_eq!(
                header.board_units == BoardUnits::Millimeters,
                header.unit_divisor >= 10_000,
                "{name}: units {:?} disagree with divisor {}",
                header.board_units,
                header.unit_divisor
            );

            // Parsed-for-provenance fields: all offsets must yield plausible
            // values on real files, so later IR projection needs no re-derivation.
            let x = &header.extras;
            assert_eq!(x.file_role, 1, "{name}: not a .brd file role");
            assert!(x.object_count > 0, "{name}: missing 0x014 object count");
            assert!(
                !x.allegro_version.is_empty(),
                "{name}: missing 0x0F8 version string"
            );
            assert_eq!(x.unknown2_pre_v18.len(), 7);
            assert_eq!(x.unknown5.len(), 17);
            assert_eq!(x.unknown9.len(), 50);
            assert_eq!(x.unknown_skip_110.len(), 110);
            assert!(
                x.ll_0x06.1 != 0 || x.ll_0x0c.1 != 0,
                "{name}: component/pin chains both empty"
            );
        }
    }

    #[test]
    fn object_scan_rejects_non_forward_x27_jump() {
        // target == cursor would re-scan the same x27 forever; target < cursor
        // would walk backwards into bytes already consumed. checked_sub alone
        // only rules out underflow.
        let header = Header {
            x27_end_offset: 1, // V172 jump-back = 1 -> target 0, cursor 0
            ..Header::default()
        };
        let b = [0x27u8, 0, 0, 0, 0, 0, 0, 0];
        let err = scan_objects(&b, &header, &V172, 0, &|| false)
            .expect_err("stationary x27 jump must fail")
            .to_string();
        assert!(err.contains("not forward"), "{err}");
        assert!(err.contains("offset 0x0"), "{err}");

        let header = Header {
            x27_end_offset: 4, // target 3 < cursor 4
            ..Header::default()
        };
        let mut b = [0u8; 12];
        b[4] = 0x27;
        let err = scan_objects(&b, &header, &V172, 4, &|| false)
            .expect_err("backward x27 jump must fail")
            .to_string();
        assert!(err.contains("not forward"), "{err}");
        assert!(err.contains("target 0x3"), "{err}");
    }
}
