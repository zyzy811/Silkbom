//! Version profiles for the Allegro `.brd` binary container.
//!
//! This module is the single place that knows which magic values map to which
//! Allegro release, and which binary layout goes with that release. Stage 1
//! (`scanner.rs`) asks the selected profile for header offsets, object sizes and
//! variable-size stepping rules; stage 2 (`field_reader.rs`) selects the matching
//! field-offset module. Adding a version should be a new profile row plus a
//! calibrated field-offset module — not edits scattered across both stages.
//!
//! Authority for the magic table:
//! - historical C++ parity parser `parse_file` (not shipped in this repo);
//! - KiCad 10.0.8 `allegro_parser.cpp::FormatFromMagic` (16.0-19.0);
//! - BoardRipper `allegro-header.ts` / `brd_parser` magic variants as cross-checks.
//!
//! BoardRipper labels `0x00150200` as 18.0.2; KiCad 10.0.8 is authoritative
//! here and labels it V_181 (internal format generation, not a product name).
//!
//! Known-but-unvalidated versions are deliberately rejected. A profile without
//! calibrated object sizes/field offsets would silently drop data, which is
//! worse than a clear error (ADR-003).

/// Validation status of a version profile in the pure-Rust parser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupportState {
    /// Object table and stage-2 fields are calibrated against C++ + real boards.
    Validated,
    /// Magic is known but the Rust layout is not calibrated; never auto-enable.
    Unvalidated(&'static str),
}

/// Allegro releases recognised by the C++ parity parser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrdVersion {
    V160,
    V162,
    V164,
    V165,
    V166,
    V172,
    V174,
    V175,
    /// KiCad V_180 (magic 0x00150000). Recognised only; no calibrated layout.
    V180,
    /// KiCad V_181 (magic 0x00150200). BoardRipper calls this 18.0.2.
    V181,
    /// KiCad V_190 (magic 0x00160100). Recognised only; no calibrated layout.
    V190,
}

impl BrdVersion {
    /// Human-readable release label, also used in BoardIR `source.allegro_version`.
    pub const fn label(self) -> &'static str {
        match self {
            Self::V160 => "16.0",
            Self::V162 => "16.2",
            Self::V164 => "16.4",
            Self::V165 => "16.5",
            Self::V166 => "16.6",
            Self::V172 => "17.2",
            Self::V174 => "17.4",
            Self::V175 => "17.5",
            Self::V180 => "18.0",
            Self::V181 => "18.1",
            Self::V190 => "19.0",
        }
    }
}

/// Header field offsets and container-level constants for one binary layout.
#[derive(Debug, Clone, Copy)]
pub struct HeaderLayout {
    pub magic: usize,
    /// KiCad `FILE_HEADER::m_UnitsDivisor` byte offset. Precision denominator,
    /// not the unit system: a metric board may also use 10000 DBU/mm.
    pub unit_divisor: usize,
    /// KiCad `FILE_HEADER::m_BoardUnits` byte offset (1 byte, then 3 pad).
    /// Values: 1 mil, 2 inch, 3 mm, 4 cm, 5 um. This is the authoritative
    /// unit-system flag; `unit_divisor` only says how many DBU per unit.
    pub board_units: usize,
    /// KiCad `FILE_HEADER::m_StringCount_preV18` byte offset (0x194).
    /// Parsed for provenance/completeness; geometry projection never uses it.
    pub strings_count: usize,
    pub x27_end_offset: usize,
    /// 0x138 `m_MaxKey`. Parsed, not consumed by geometry.
    pub max_key: usize,

    // Linked lists: (tail, head) u32 pairs, KiCad `FILE_HEADER::LINKED_LIST`.
    // Only the three heads marked "consumed" drive field_reader; the rest are
    // parsed and kept so any chain can be walked later without re-deriving
    // offsets from KiCad source.
    /// 0x03C `m_LL_0x04` — net assignments. Parsed, not consumed.
    pub ll_x04: usize,
    /// 0x054 `m_LL_Shapes` — 0x0E segments and 0x28 shapes. Parsed, not consumed.
    pub ll_x0e_x28: usize,
    /// 0x064 `m_LL_0x1B_Nets` — network names. Consumed by field_reader.
    pub ll_x1b: usize,
    /// 0x06C `m_LL_0x1C` — padstacks. Parsed, not consumed.
    pub ll_x1c: usize,
    /// 0x074 `m_LL_0x24_0x28` — rectangles and shapes. Parsed, not consumed.
    pub ll_x24_x28: usize,
    /// 0x084 `m_LL_0x2B` — footprint definitions. Consumed by field_reader.
    pub ll_x2b: usize,
    /// 0x0B4 `m_LL_0x2C` — tables. Parsed, not consumed.
    pub ll_x2c: usize,
    /// 0x08C `m_LL_0x03_0x30` — fields and string wrappers. Consumed.
    pub ll_x03_x30: usize,
    /// 0x0AC `m_LL_0x38` — films. Parsed, not consumed.
    pub ll_x38: usize,
    pub x35_start: usize,
    pub x35_end: usize,
    /// Layer map is 25 `{m_A, m_LayerList0x2A}` pairs. KiCad 10.0.8 reads from
    /// 0x428; calibrated BRD samples carry a leading `{0,0}` pair there, so
    /// the meaningful entries start at 0x430. Keep this offset: `layers[4].1`
    /// is calibrated against the C++ oracle, and mixing the two indexes
    /// shifts every entry by one.
    pub layer_map_start: usize,
    pub layer_map_count: usize,
    pub string_table_start: usize,
    /// `parse_x27` jumps to `x27_end_offset - x27_jump_back`.
    pub x27_jump_back: usize,

    // ---- KiCad FILE_HEADER fields parsed for provenance only ----
    // Names follow KiCad 10.0.8 `FILE_HEADER` verbatim, including `m_Unknown*`.
    // These are parsed into `scanner::Header` so they can be projected into IR
    // or used for diagnostics later; none of them affect geometry today.
    /// 0x004 `m_Unknown1a`, usually 0x03.
    pub unknown1a: usize,
    /// 0x008 `m_FileRole`: 0x01 .brd, 0x02 .dra (?) — KiCad marks "(?)".
    pub file_role: usize,
    /// 0x00C `m_Unknown1b`, usually 0x03.
    pub unknown1b: usize,
    /// 0x010 `m_WriterProgram`: 0x09 Allegro, 0x130000 DB Doctor (?) — KiCad marks "(?)".
    pub writer_program: usize,
    /// 0x014 `m_ObjectCount`; our scanner uses the 0x00 type terminator instead.
    pub object_count: usize,
    /// 0x018 `m_UnknownMagic`, often 0x000a0d0a.
    pub unknown_magic: usize,
    /// 0x01C `m_UnknownFlags`: 0x01000000 / 0x04000000 / 0x06000000.
    pub unknown_flags: usize,
    /// 0x020 `m_Unknown2_preV18`: 7 u32; KiCad says semantics differ pre/post V18.
    pub unknown2_pre_v18: usize,
    /// 0x044 `m_LL_0x06` — component definitions.
    pub ll_0x06: usize,
    /// 0x04C `m_LL_0x0C` — pin definitions.
    pub ll_0x0c: usize,
    /// 0x05C `m_LL_0x14` — graphics.
    pub ll_0x14: usize,
    /// 0x07C `m_LL_Unknown1`.
    pub ll_unknown1: usize,
    /// 0x094 `m_LL_0x0A` — DRC elements.
    pub ll_0x0a: usize,
    /// 0x09C `m_LL_0x1D_0x1E_0x1F` — constraint sets, SI models, padstack dims.
    pub ll_0x1d_1e_1f: usize,
    /// 0x0A4 `m_LL_Unknown2`.
    pub ll_unknown2: usize,
    /// 0x0BC `m_LL_0x0C_2` — secondary pin definitions.
    pub ll_0x0c_2: usize,
    /// 0x0C4 `m_LL_Unknown3`.
    pub ll_unknown3: usize,
    /// 0x0D4 `m_LL_0x36` — font metrics.
    pub ll_0x36: usize,
    /// 0x0DC `m_LL_Unknown5_preV18`.
    pub ll_unknown5: usize,
    /// 0x0E4 `m_LL_Unknown6`.
    pub ll_unknown6: usize,
    /// 0x0EC `m_LL_0x0A_2` — second DRC chain.
    pub ll_0x0a_2: usize,
    /// 0x0F4 `m_Unknown3`.
    pub unknown3: usize,
    /// 0x0F8 `m_AllegroVersion`, 60 bytes. Version string; our version gate uses magic.
    pub allegro_version: usize,
    /// 0x134 `m_Unknown4`.
    pub unknown4: usize,
    /// 0x13C `m_Unknown5_preV18`: 17 u32.
    pub unknown5: usize,
    /// 0x184 `m_Unknown6`.
    pub unknown6: usize,
    /// 0x188 `m_Unknown7` (pre-V18 only).
    pub unknown7: usize,
    /// 0x190 `m_Unknown8`.
    pub unknown8: usize,
    /// 0x198 `m_Unknown9`: 50 u32.
    pub unknown9: usize,
    /// 0x260 `m_Unknown10a`, often 0x000500FF.
    pub unknown10a: usize,
    /// 0x264 `m_Unknown10b`, often 0xFFA60000.
    pub unknown10b: usize,
    /// 0x268 `m_Unknown10c`, usually 0x01.
    pub unknown10c: usize,
    /// 0x270: 110 u32 that KiCad skips outright (`SkipU32(110)`).
    pub unknown_skip_110: usize,
}

/// Which stage-2 field-offset module a profile must use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldLayout {
    V172,
    /// kA174 layout, shared by V174 and V175: their object sizes and field
    /// offsets are identical (verified via `layout_dump.exe`/`field_offsets_`
    /// `dump.exe`). Only the x1F variable-body stride differs, and that lives
    /// in [`VersionProfile::x1f_stride`] rather than in this enum.
    V174,
}

/// Stage-2 field offsets for one binary layout. This is the complete table
/// of every version-dependent field offset (plus the padstack component-table
/// structural constants), not a sparse delta: a new layout (e.g. V166) adds a
/// `vNNN()` constructor here and field_reader needs no code change.
#[derive(Debug, Clone, Copy)]
pub struct FieldOffsets {
    pub t1b_next: usize,
    pub t1b_netname: usize,
    pub t07_next: usize,
    pub t07_refstr: usize,
    pub t06_firstinst: usize,
    pub t06_fields: usize,
    pub t03_hdr1: usize,
    pub t03_next: usize,
    pub t03_subtype: usize,
    pub t03_size: usize,
    pub t03_substruct: usize,
    pub t2b_fpref: usize,
    pub t2b_coords: usize,
    pub t2b_next: usize,
    pub t2b_ptr2: usize,
    pub t2b_strptr: usize,
    pub t2d_layer: usize,
    pub t2d_rot: usize,
    pub t2d_coords: usize,
    pub t2d_instref: usize,
    pub t2d_firstpad: usize,
    pub t2d_ptr3: usize,
    pub t2d_next: usize,
    pub t32_ptr1: usize,
    pub t32_next: usize,
    pub t32_ptr5: usize,
    pub t32_coords: usize,
    pub x0d_strptr: usize,
    pub x0d_padptr: usize,
    pub x0d_rot: usize,
    pub x04_ptr1: usize,
    pub t1c_padinfo: usize,
    /// V17x x1C flags byte (relative to object start). Bit `T1C_FLAG_PLATED`
    /// marks a plated hole; KiCad 10.0.8 `allegro_pcb_structs.h:1413-1422`
    /// defines `FLAG_PLATED = 0x20` for kA172/kA174.
    pub t1c_flags: usize,
    pub t1c_drillsize: usize,
    pub t1c_slotx: usize,
    pub t1c_sloty: usize,
    pub t1c_fixed_components: usize,
    pub t13_size: usize,
    pub t13_t: usize,
    pub t13_w: usize,
    pub t13_h: usize,
    pub t1c_fixed: usize,
    pub t14_subtype: usize,
    pub t14_layer: usize,
    pub t14_ptr1: usize,
    pub t14_ptr2: usize,
    pub t28_class: usize,
    pub t28_layer: usize,
    pub t28_ptr1: usize,
    pub t28_firstseg: usize,
    pub t28_coords: usize,
    pub t28_tableptr: usize,
    pub t2c_ptr1: usize,
    pub t37_count: usize,
    pub t37_ptrs: usize,
    pub t15_next: usize,
    pub t15_width: usize,
    pub t15_coords: usize,
    pub t31_len: usize,
    pub t31_s: usize,
    pub t30_subtype: usize,
    pub t30_layer: usize,
    pub t30_next: usize,
    pub t30_strgraphic: usize,
    pub t30_font: usize,
    pub t30_align: usize,
    pub t30_reversed: usize,
    pub t30_coords: usize,
    pub t30_rot: usize,
    pub t05_layer: usize,
    pub t05_ptr1: usize,
    pub t05_firstseg: usize,
    pub t33_ptr1: usize,
    pub t33_ptr4: usize,
    pub t33_coords: usize,
    pub t28_ptr3: usize,
    pub t28_firstkeepout: usize,
    pub t24_class: usize,
    pub t24_layer: usize,
    pub t24_coords: usize,
    pub t34_next: usize,
    pub t34_firstseg: usize,
    pub t01_next: usize,
    pub t01_dir: usize,
    pub t01_width: usize,
    pub t01_coords: usize,
    pub t01_x: usize,
    pub t01_y: usize,
    pub t01_r: usize,
    pub t01_bbox: usize,
    /// x12 "symbol pin link" chain (V172: 28-byte / V174: 32-byte object).
    /// `t12_un2` exists only in the V174 layout.
    pub t12_ptr1: usize,
    pub t12_ptr2: usize,
    pub t12_ptr3: usize,
    pub t12_un0: usize,
    pub t12_un1: usize,
    pub t12_un2: usize,
    /// x11 "schematic pin" name string key.
    pub t11_strptr: usize,
}

impl FieldOffsets {
    /// kA172 layout (V172; the six kA174-moved fields at their V172 values).
    pub const fn v172() -> Self {
        Self {
            t1b_next: 8,
            t1b_netname: 12,
            t07_next: 8,
            t07_refstr: 28,
            t06_firstinst: 20,
            t06_fields: 32,
            t03_hdr1: 2,
            t03_next: 8,
            t03_subtype: 16,
            t03_size: 18,
            t03_substruct: 24,
            t2b_fpref: 8,
            t2b_coords: 16,
            t2b_next: 32,
            t2b_ptr2: 36,
            t2b_strptr: 52,
            t2d_layer: 2,
            t2d_rot: 28,
            t2d_coords: 32,
            t2d_instref: 40,
            t2d_firstpad: 48,
            t2d_ptr3: 52,
            t2d_next: 8,
            t32_ptr1: 12,
            t32_next: 24,
            t32_ptr5: 36,
            t32_coords: 68,
            x0d_strptr: 8,
            x0d_padptr: 24,
            x0d_rot: 40,
            x04_ptr1: 12,
            t1c_padinfo: 28,
            t1c_flags: 30,
            t1c_drillsize: 64,
            t1c_slotx: 76,
            t1c_sloty: 80,
            t1c_fixed_components: 21,
            t13_size: 36,
            t13_t: 4,
            t13_w: 12,
            t13_h: 16,
            t1c_fixed: 188,
            t14_subtype: 2,
            t14_layer: 3,
            t14_ptr1: 12,
            t14_ptr2: 24,
            t28_class: 2,
            t28_layer: 3,
            t28_ptr1: 12,
            t28_firstseg: 40,
            t28_coords: 60,
            t28_tableptr: 52,
            t2c_ptr1: 28,
            t37_count: 20,
            t37_ptrs: 32,
            t15_next: 8,
            t15_width: 24,
            t15_coords: 28,
            t31_len: 22,
            t31_s: 24,
            t30_subtype: 2,
            t30_layer: 3,
            t30_next: 8,
            t30_strgraphic: 28,
            t30_font: 20,
            t30_align: 22,
            t30_reversed: 23,
            t30_coords: 40,
            t30_rot: 52,
            t05_layer: 3,
            t05_ptr1: 12,
            t05_firstseg: 56,
            t33_ptr1: 12,
            t33_ptr4: 44,
            t33_coords: 32,
            t28_ptr3: 32,
            t28_firstkeepout: 36,
            t24_class: 2,
            t24_layer: 3,
            t24_coords: 24,
            t34_next: 8,
            t34_firstseg: 24,
            t01_next: 8,
            // x01+3 is the arc direction bit shared by V172/V174:
            // 0x00 = COUNTERCLOCKWISE (SVG sweep=0), 0x40 = CLOCKWISE (sweep=1).
            // extracta view5 confirms this against 20661 board-level ETCH arcs.
            t01_dir: 3,
            t01_width: 24,
            t01_coords: 28,
            t01_x: 44,
            t01_y: 52,
            t01_r: 60,
            t01_bbox: 68,
            t12_ptr1: 8,
            t12_ptr2: 12,
            t12_ptr3: 16,
            t12_un0: 20,
            t12_un1: 24,
            t12_un2: 28,
            t11_strptr: 8,
        }
    }

    /// kA174/kAMax layout (V174/V175): identical to V172 except the six
    /// fields that shift when kA174 conditional fields appear.
    pub const fn v174() -> Self {
        let mut s = Self::v172();
        s.x0d_padptr = 28;
        s.x0d_rot = 44;
        s.t30_strgraphic = 32;
        s.t30_coords = 44;
        s.t30_rot = 56;
        s.t31_s = 28;
        s
    }

    pub const fn for_layout(f: FieldLayout) -> Self {
        match f {
            FieldLayout::V172 => Self::v172(),
            FieldLayout::V174 => Self::v174(),
        }
    }
}

/// Everything version-specific needed to scan one `.brd` layout.
#[derive(Debug)]
pub struct VersionProfile {
    pub version: BrdVersion,
    pub magics: &'static [u32],
    pub support: SupportState,
    pub header: HeaderLayout,
    pub fixed_sizes: &'static [(u8, usize)],
    /// Object types whose parser does not register into C++ `fs.ptrs`.
    pub no_ptr_reg: &'static [u8],
    pub x2a_reference_entry_size: usize,
    pub x36_steps: &'static [(u16, usize)],
    pub fields: FieldLayout,
    /// x1F variable-body per-entry stride (kA172/kA174=280, kAMax/V175=384).
    pub x1f_stride: usize,
    /// Extra bytes inserted in x2A after the 4-byte header and before the
    /// reference entries (kA172=0, kA174+=4; parse_x2A's `version >= kA174`
    /// branch). The trailing 4-byte `k` word after the entries is implicit.
    pub x2a_extra: usize,
    /// Byte offset of the x3C `size` field (kA172=8, kA174+=12).
    pub x3c_size_off: usize,
}

impl VersionProfile {
    /// `sizeof_until_tail` for an object type under this layout.
    pub fn fixed_size(&self, t: u8) -> Option<usize> {
        self.fixed_sizes
            .iter()
            .find_map(|(ty, size)| (*ty == t).then_some(*size))
    }

    /// Variable-length step for an x36 control subtype.
    pub fn x36_step(&self, subtype: u16) -> Option<usize> {
        self.x36_steps
            .iter()
            .find_map(|(code, step)| (*code == subtype).then_some(*step))
    }

    /// True when `magic` selects this profile.
    ///
    /// The low byte of the magic is a revision number (e.g. 17.5 ships
    /// `0x00141502` but other sub-revisions exist). Mask it away before
    /// comparing, exactly as KiCad's `HEADER_PARSER::FormatFromMagic` does with
    /// `aMagic & 0xFFFFFF00`. `self.magics` therefore stores only the masked
    /// base values. Keep in lock-step with the historical C++ parity parser.
    pub fn matches(&self, magic: u32) -> bool {
        self.magics.contains(&(magic & 0xFFFF_FF00))
    }
}

/// Total byte span of an x1D constraint table (kA172+): fixed header, `size_b`
/// 56-byte blocks, `size_a` 256-byte blocks, and the trailing 4-byte key word.
///
/// Both stage 1 (`scanner::object_advance`, which must skip the whole object)
/// and stage 2 (`field_reader::constraints`, which reads the two block arrays)
/// depend on this exact layout. Keep the formula in one place so a future
/// calibration cannot update one side and silently desynchronise the other.
#[inline]
pub fn x1d_span_bytes(fixed: usize, size_a: usize, size_b: usize) -> usize {
    fixed + size_b * 56 + size_a * 256 + 4
}

// Magic values are masked base values (low byte = revision, ignored at match
// time), mirroring C++ `parse_file` (`magic & 0xFFFFFF00`) and KiCad
// `FormatFromMagic`. Every sub-revision of a release collapses onto one base
// entry here.
static MAGICS_160: &[u32] = &[0x0013_0000, 0x0013_0200];
static MAGICS_162: &[u32] = &[0x0013_0400];
static MAGICS_164: &[u32] = &[0x0013_0C00];
static MAGICS_165: &[u32] = &[0x0013_1000];
static MAGICS_166: &[u32] = &[0x0013_1500];
static MAGICS_172: &[u32] = &[0x0014_0400, 0x0014_0500, 0x0014_0600, 0x0014_0700];
static MAGICS_174: &[u32] = &[0x0014_0900, 0x0014_0E00];
static MAGICS_175: &[u32] = &[0x0014_1500];
static MAGICS_180: &[u32] = &[0x0015_0000];
static MAGICS_181: &[u32] = &[0x0015_0200];
static MAGICS_190: &[u32] = &[0x0016_0100];

/// Steps for object types that are absent from the C++ `sizeof_until_tail`
/// dump but have fully specified parsers in KiCad 10 / BoardRipper.
/// Both carry no board geometry, so they are recognised for safe scanning
/// only; neither is projected into BoardIR.
///
/// - 0x29 PIN: KiCad `ParseBlock_0x29_PIN` and BoardRipper
///   `parseBlock0x29` read the same 55 bytes (u8 + u16 + 13×u32; the C
///   struct pads to 56). Both annotate it as a `.dra` symbol pin; no .brd
///   sample contains one.
/// - 0x3E: KiCad `ParseBlock_0x3E` reads 3 pad bytes + u32 key + 9×u32 =
///   44 bytes. Comment: "ordered list of block keys, context-dependent".
///   BoardRipper stops at 0x3C and has no 0x3E (its 0x3C key list is a
///   different, variable-size record already handled by `object_advance`).
const PIN_0X29_STEP: usize = 55;
const KEY_LIST_0X3E_STEP: usize = 44;

/// `sizeof_until_tail<kA172>()` per object type, generated by
/// `toolchain/sizeof_dump_v172.cpp`. V172 files MUST be scanned with kA172
/// layout, not kAMax: kA174+ added conditional fields.
static FIXED_SIZES_V172: &[(u8, usize)] = &[
    (0x01, 84),
    (0x03, 24),
    (0x04, 20),
    (0x05, 68),
    (0x06, 40),
    (0x07, 48),
    (0x08, 32),
    (0x09, 48),
    (0x0A, 72),
    (0x0C, 64),
    (0x0D, 44),
    (0x0E, 68),
    (0x0F, 60),
    (0x10, 36),
    (0x11, 24),
    (0x12, 28),
    (0x14, 36),
    (0x15, 44),
    (0x16, 44),
    (0x17, 44),
    (0x1B, 60),
    (0x1C, 188),
    (0x1D, 24),
    (0x1E, 24),
    (0x1F, 28),
    (0x20, 40),
    (0x21, 12),
    (0x22, 44),
    (0x23, 84),
    (0x24, 56),
    (0x26, 24),
    (0x27, 4),
    (0x28, 76),
    (0x29, PIN_0X29_STEP),
    (0x2A, 4),
    (0x2B, 76),
    (0x2C, 44),
    (0x2D, 72),
    (0x2E, 40),
    (0x2F, 32),
    (0x30, 56),
    (0x31, 24),
    (0x32, 84),
    (0x33, 80),
    (0x34, 36),
    (0x35, 124),
    (0x36, 32),
    (0x37, 428),
    (0x38, 52),
    (0x39, 60),
    (0x3A, 16),
    (0x3B, 180),
    (0x3C, 12),
    (0x3E, KEY_LIST_0X3E_STEP),
];

/// C++ `default_parser`-only registration rule, verified against parser.cpp.
/// Seven `parse_*` functions create objects but do not register into `ptrs`.
static NO_PTR_REG_V172: &[u8] = &[0x1E, 0x21, 0x27, 0x2A, 0x35, 0x36, 0x3B];

/// x36 control subtype -> advance step, from `toolchain/ctrl_v172.cpp`.
static X36_STEPS_V172: &[(u16, usize)] = &[
    (0x02, 108),
    (0x06, 8),
    (0x03, 64),
    (0x05, 28),
    (0x08, 64),
    (0x0B, 1016),
    (0x0C, 232),
    (0x0D, 200),
    (0x0F, 20),
    (0x10, 108),
];

/// `sizeof_until_tail<kA174>()` per object type, generated by
/// `toolchain/layout_dump.exe kA174`. kA174 == kAMax == kA175 for every size
/// (verified), so this one table serves both V174 and V175. Conditional fields
/// added since kA172 enlarge 19 object types; 0x20 grows by a full 40 bytes.
static FIXED_SIZES_V174: &[(u8, usize)] = &[
    (0x01, 84),
    (0x03, 24),
    (0x04, 24),
    (0x05, 68),
    (0x06, 40),
    (0x07, 48),
    (0x08, 32),
    (0x09, 52),
    (0x0A, 76),
    (0x0C, 68),
    (0x0D, 48),
    (0x0E, 68),
    (0x0F, 64),
    (0x10, 40),
    (0x11, 28),
    (0x12, 32),
    (0x14, 36),
    (0x15, 44),
    (0x16, 44),
    (0x17, 44),
    (0x1B, 60),
    (0x1C, 188),
    (0x1D, 24),
    (0x1E, 24),
    (0x1F, 28),
    (0x20, 80),
    (0x21, 12),
    (0x22, 44),
    (0x23, 88),
    (0x24, 56),
    (0x26, 28),
    (0x27, 4),
    (0x28, 76),
    (0x29, PIN_0X29_STEP),
    (0x2A, 4),
    (0x2B, 76),
    (0x2C, 44),
    (0x2D, 72),
    (0x2E, 40),
    (0x2F, 32),
    (0x30, 60),
    (0x31, 28),
    (0x32, 84),
    (0x33, 80),
    (0x34, 36),
    (0x35, 124),
    (0x36, 36),
    (0x37, 432),
    (0x38, 56),
    (0x39, 60),
    (0x3A, 20),
    (0x3B, 180),
    (0x3C, 16),
    (0x3E, KEY_LIST_0X3E_STEP),
];

/// x36 control subtype -> advance step for kA174/kAMax, from
/// `toolchain/ctrl_dump.exe kA174`. Only subtypes 0x03 and 0x08 grow by 4.
static X36_STEPS_V174: &[(u16, usize)] = &[
    (0x02, 108),
    (0x06, 8),
    (0x03, 68),
    (0x05, 28),
    (0x08, 68),
    (0x0B, 1016),
    (0x0C, 232),
    (0x0D, 200),
    (0x0F, 20),
    (0x10, 108),
];

const HEADER_V172: HeaderLayout = HeaderLayout {
    magic: 0,
    unit_divisor: 620,  // 0x26C
    board_units: 384,   // 0x180
    strings_count: 404, // 0x194
    x27_end_offset: 396,
    max_key: 312,
    ll_x04: 60,
    ll_x0e_x28: 84,
    ll_x1b: 100,
    ll_x1c: 108,
    ll_x24_x28: 116,
    ll_x2b: 132,
    ll_x2c: 180,
    ll_x03_x30: 140,
    ll_x38: 172,
    x35_start: 204,
    x35_end: 208,
    layer_map_start: 1072, // 0x430; KiCad reads from 0x428 (leading {0,0})
    layer_map_count: 25,
    string_table_start: 0x1200,
    x27_jump_back: 1,
    unknown1a: 4,          // 0x004
    file_role: 8,          // 0x008
    unknown1b: 12,         // 0x00C
    writer_program: 16,    // 0x010
    object_count: 20,      // 0x014
    unknown_magic: 24,     // 0x018
    unknown_flags: 28,     // 0x01C
    unknown2_pre_v18: 32,  // 0x020
    ll_0x06: 68,           // 0x044
    ll_0x0c: 76,           // 0x04C
    ll_0x14: 92,           // 0x05C
    ll_unknown1: 124,      // 0x07C
    ll_0x0a: 148,          // 0x094
    ll_0x1d_1e_1f: 156,    // 0x09C
    ll_unknown2: 164,      // 0x0A4
    ll_0x0c_2: 188,        // 0x0BC
    ll_unknown3: 196,      // 0x0C4
    ll_0x36: 212,          // 0x0D4
    ll_unknown5: 220,      // 0x0DC
    ll_unknown6: 228,      // 0x0E4
    ll_0x0a_2: 236,        // 0x0EC
    unknown3: 244,         // 0x0F4
    allegro_version: 248,  // 0x0F8, 60 bytes
    unknown4: 308,         // 0x134
    unknown5: 316,         // 0x13C, 17 u32
    unknown6: 388,         // 0x184
    unknown7: 392,         // 0x188
    unknown8: 400,         // 0x190
    unknown9: 408,         // 0x198, 50 u32
    unknown10a: 608,       // 0x260
    unknown10b: 612,       // 0x264
    unknown10c: 616,       // 0x268
    unknown_skip_110: 624, // 0x270, 110 u32
};

/// The only fully calibrated layout today. Behavior is frozen by 6-board parity.
pub const V172: VersionProfile = VersionProfile {
    version: BrdVersion::V172,
    magics: MAGICS_172,
    support: SupportState::Validated,
    header: HEADER_V172,
    fixed_sizes: FIXED_SIZES_V172,
    no_ptr_reg: NO_PTR_REG_V172,
    x2a_reference_entry_size: 12,
    x36_steps: X36_STEPS_V172,
    fields: FieldLayout::V172,
    x1f_stride: 280,
    x2a_extra: 0,
    x3c_size_off: 8,
};

/// kA174 layout for Allegro 17.4 (magic 0x00140900..0x00140E00). Calibrated
/// against the C++ oracle on 5 boards (motor_encoder, fmdemod_long,
/// mib_rev2_v206, beagleplay, mtca_interface_board).
pub const V174: VersionProfile = VersionProfile {
    version: BrdVersion::V174,
    magics: MAGICS_174,
    support: SupportState::Validated,
    header: HEADER_V172,
    fixed_sizes: FIXED_SIZES_V174,
    no_ptr_reg: NO_PTR_REG_V172,
    x2a_reference_entry_size: 12,
    x36_steps: X36_STEPS_V174,
    fields: FieldLayout::V174,
    x1f_stride: 280,
    x2a_extra: 4,
    x3c_size_off: 12,
};

/// kAMax layout for Allegro 17.5 (magic 0x00141502). Same sizes/offsets as
/// kA174; only the x1F variable-body stride grows to 384 (parse_x1F's
/// `version >= kA175` branch).
pub const V175: VersionProfile = VersionProfile {
    version: BrdVersion::V175,
    magics: MAGICS_175,
    support: SupportState::Validated,
    header: HEADER_V172,
    fixed_sizes: FIXED_SIZES_V174,
    no_ptr_reg: NO_PTR_REG_V172,
    x2a_reference_entry_size: 12,
    x36_steps: X36_STEPS_V174,
    fields: FieldLayout::V174,
    x1f_stride: 384,
    x2a_extra: 4,
    x3c_size_off: 12,
};

const fn unvalidated(version: BrdVersion, magics: &'static [u32]) -> VersionProfile {
    VersionProfile {
        version,
        magics,
        support: SupportState::Unvalidated(
            "no calibrated object-size/field-offset table in the Rust parser",
        ),
        // Empty tables make accidental use fail loudly instead of scanning with
        // the wrong layout. `require_supported` rejects these before stage 1.
        header: HEADER_V172,
        fixed_sizes: &[],
        no_ptr_reg: &[],
        x2a_reference_entry_size: 12,
        x36_steps: &[],
        fields: FieldLayout::V172,
        x1f_stride: 280,
        x2a_extra: 0,
        x3c_size_off: 8,
    }
}

/// All recognised versions. `detect_version` is the only magic dispatch point.
pub static PROFILES: &[VersionProfile] = &[
    unvalidated(BrdVersion::V160, MAGICS_160),
    unvalidated(BrdVersion::V162, MAGICS_162),
    unvalidated(BrdVersion::V164, MAGICS_164),
    unvalidated(BrdVersion::V165, MAGICS_165),
    unvalidated(BrdVersion::V166, MAGICS_166),
    V172,
    V174,
    V175,
    unvalidated(BrdVersion::V180, MAGICS_180),
    unvalidated(BrdVersion::V181, MAGICS_181),
    unvalidated(BrdVersion::V190, MAGICS_190),
];

/// Look up a profile by the first four bytes of a `.brd` file.
pub fn detect_version(magic: u32) -> Option<&'static VersionProfile> {
    PROFILES.iter().find(|p| p.matches(magic))
}

/// Select a profile for parsing, rejecting known-but-uncalibrated versions.
pub fn require_supported(magic: u32) -> Result<&'static VersionProfile, String> {
    if let Some(profile) = detect_version(magic) {
        if profile.support == SupportState::Validated {
            return Ok(profile);
        }
        let reason = match profile.support {
            SupportState::Unvalidated(r) => r,
            SupportState::Validated => unreachable!(),
        };
        return Err(format!(
            "Allegro {} (magic 0x{:08X}) is recognised but not validated in the Rust parser: {}. \
             See docs/ADR-003-version-support.md; do not bypass this gate.",
            profile.version.label(),
            magic,
            reason
        ));
    }
    // Magic high word is the Cadence product major + 3. Everything at or
    // below 0x0012 predates 16.0; give a concrete re-save hint instead of a
    // bare "unsupported magic" (KiCad/BoardRipper agree on this boundary).
    let major = magic >> 16;
    if (0x0001..=0x0012).contains(&major) {
        return Err(format!(
            "Allegro {}.x (magic 0x{:08X}) uses a pre-v16 binary layout that is not \
             calibrated here; re-save the board with Allegro 16.0 or newer.",
            major.saturating_sub(3),
            magic
        ));
    }
    let known: Vec<String> = PROFILES
        .iter()
        .flat_map(|p| p.magics.iter().map(|m| format!("0x{:06X}xx", m >> 8)))
        .collect();
    Err(format!(
        "unsupported magic 0x{:08X}; known magic values (low byte = revision, shown as xx): {}. \
         Contribute a real .brd sample plus an authoritative oracle to add a version \
         (docs/ADR-003-version-support.md).",
        magic,
        known.join(", ")
    ))
}

/// Version-independent (T03_HDR1_COMP_VALUE).
pub const T03_HDR1_COMP_VALUE: u16 = 0x0002;
/// Version-independent (T1C_ANTIPAD_COMPONENT).
pub const T1C_ANTIPAD_COMPONENT: usize = 0;
/// Version-independent (T1C_THERMAL_COMPONENT).
pub const T1C_THERMAL_COMPONENT: usize = 1;
/// Version-independent (T1C_PAD_COMPONENT).
pub const T1C_PAD_COMPONENT: usize = 2;
/// V17x (kA172/kA174) x1C plated-hole flag in the flags byte at `t1c_flags`.
/// KiCad <https://github.com/KiCad/kicad-source-mirror> `pcbnew/pcb_io/allegro/
/// convert/allegro_pcb_structs.h:1217-1222,1413-1422`: V17x FLAG_PLATED=0x20
/// (V16x uses 0x01, a layout this reader does not support).
pub const T1C_FLAG_PLATED: u8 = 0x20;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cpp_magic_resolves_to_the_expected_release() {
        for profile in PROFILES {
            for &magic in profile.magics {
                let found = detect_version(magic).expect("magic must be registered");
                assert_eq!(found.version, profile.version);
            }
        }
    }

    #[test]
    fn low_byte_revision_is_masked_for_all_versions() {
        // Any sub-revision of a recognised release must resolve to it (KiCad
        // parity: `aMagic & 0xFFFFFF00`).
        assert_eq!(
            detect_version(0x0014_1500).unwrap().version,
            BrdVersion::V175
        );
        assert_eq!(
            detect_version(0x0014_1502).unwrap().version,
            BrdVersion::V175
        );
        assert_eq!(
            detect_version(0x0014_15FF).unwrap().version,
            BrdVersion::V175
        );
        assert_eq!(
            detect_version(0x0014_0507).unwrap().version,
            BrdVersion::V172
        );
        assert_eq!(
            detect_version(0x0014_0903).unwrap().version,
            BrdVersion::V174
        );
        assert_eq!(
            detect_version(0x0013_15FF).unwrap().version,
            BrdVersion::V166
        );
        // Real low-byte revisions from brd_parser's cache-upgrade table.
        for &(magic, expected) in &[
            (0x0013_0200u32, BrdVersion::V160),
            (0x0013_0402, BrdVersion::V162),
            (0x0013_0C03, BrdVersion::V164),
            (0x0013_1003, BrdVersion::V165),
            (0x0013_1503, BrdVersion::V166),
            (0x0013_1504, BrdVersion::V166),
            (0x0014_0501, BrdVersion::V172),
            (0x0014_0502, BrdVersion::V172),
            (0x0014_0901, BrdVersion::V174),
            (0x0014_0902, BrdVersion::V174),
            (0x0014_1502, BrdVersion::V175),
            (0x0015_0202, BrdVersion::V181),
        ] {
            assert_eq!(
                detect_version(magic).unwrap().version,
                expected,
                "0x{magic:08X}"
            );
        }
    }

    #[test]
    fn v172_v174_v175_are_validated_and_older_are_rejected() {
        assert_eq!(
            require_supported(0x0014_0400).unwrap().version,
            BrdVersion::V172
        );
        assert_eq!(
            require_supported(0x0014_0900).unwrap().version,
            BrdVersion::V174
        );
        assert_eq!(
            require_supported(0x0014_1502).unwrap().version,
            BrdVersion::V175
        );
        // Still-rejected: 17.4's sibling magic resolves to the same V174 profile.
        assert_eq!(
            require_supported(0x0014_0E00).unwrap().version,
            BrdVersion::V174
        );
        let err = require_supported(0x0013_1504).unwrap_err();
        assert!(err.contains("16.6"), "{}", err);
        assert!(err.contains("not validated"), "{}", err);
    }

    #[test]
    fn v18x_and_v19x_are_recognised_but_rejected() {
        for &(magic, label) in &[
            (0x0015_0000u32, "18.0"),
            (0x0015_0200, "18.1"),
            (0x0016_0100, "19.0"),
        ] {
            let profile = detect_version(magic).unwrap_or_else(|| panic!("0x{magic:08X}"));
            assert_eq!(profile.version.label(), label);
            let err = require_supported(magic).unwrap_err();
            assert!(err.contains(label), "{}", err);
            assert!(err.contains("not validated"), "{}", err);
            assert!(!err.contains("unsupported magic"), "{}", err);
        }
    }

    #[test]
    fn pre_v16_magic_gets_a_resave_hint() {
        let err = require_supported(0x0012_0102).unwrap_err();
        assert!(err.contains("15.x"), "{}", err);
        assert!(err.contains("re-save"), "{}", err);
        assert!(err.contains("16.0"), "{}", err);
    }

    #[test]
    fn unknown_magic_lists_known_values() {
        let err = require_supported(0x0017_0000).unwrap_err();
        assert!(err.contains("0x001404xx"), "{}", err);
        assert!(err.contains("0x001502xx"), "{}", err);
        assert!(err.contains("0x001601xx"), "{}", err);
    }

    #[test]
    fn v172_layout_table_covers_every_scanned_type() {
        assert_eq!(V172.fixed_size(0x0D), Some(44));
        assert_eq!(V172.fixed_size(0x1C), Some(188));
        assert_eq!(V172.x36_step(0x02), Some(108));
        assert!(V172.no_ptr_reg.contains(&0x3B));
    }

    #[test]
    fn x1d_span_keeps_block_order_and_trailing_word() {
        // size_a owns the 256-byte blocks and size_b the 56-byte ones; the
        // order and the trailing key word are both load-bearing for the scan
        // stride. Pin them explicitly so a future "cleanup" cannot swap them.
        assert_eq!(x1d_span_bytes(24, 0, 0), 28);
        assert_eq!(x1d_span_bytes(24, 2, 3), 24 + 3 * 56 + 2 * 256 + 4);
        assert_eq!(x1d_span_bytes(48, 1, 7), 48 + 7 * 56 + 256 + 4);
        let old = |fixed: usize, a: usize, b: usize| fixed + b * 56 + a * 256 + 4;
        let mut lcg = crate::hash::test_support::Lcg(0x9E37_79B9_7F4A_7C15);
        for _ in 0..1000 {
            let (a, b) = lcg.next_u16_pair();
            assert_eq!(x1d_span_bytes(24, a, b), old(24, a, b));
        }
    }

    #[test]
    fn v17x_x1c_flags_offset_and_plated_bit_are_stable() {
        // V17x x1C flags live at +30 for both supported layouts (padinfo is
        // at +28). KiCad 10.0.8 allegro_pcb_structs.h defines FLAG_PLATED=0x20
        // for V17x; V16x uses 0x01 but is not a supported layout here.
        assert_eq!(FieldOffsets::for_layout(FieldLayout::V172).t1c_flags, 30);
        assert_eq!(FieldOffsets::for_layout(FieldLayout::V174).t1c_flags, 30);
        assert_eq!(T1C_FLAG_PLATED, 0x20);
    }

    #[test]
    fn v174_layout_grows_conditional_fields() {
        // kA174 adds conditional fields to several object types vs kA172.
        assert_eq!(V174.fixed_size(0x0D), Some(48));
        assert_eq!(V174.fixed_size(0x30), Some(60));
        assert_eq!(V174.fixed_size(0x20), Some(80));
        assert_eq!(V174.fixed_size(0x1C), Some(188)); // padstack unchanged
        assert_eq!(V174.x36_step(0x03), Some(68));
        assert_eq!(V174.x36_step(0x08), Some(68));
        assert_eq!(V175.x1f_stride, 384);
        assert_eq!(V174.x1f_stride, 280);
        assert_eq!(V174.x2a_extra, 4);
        assert_eq!(V174.x3c_size_off, 12);
        assert_eq!(FieldOffsets::for_layout(FieldLayout::V174).x0d_padptr, 28);
        assert_eq!(
            FieldOffsets::for_layout(FieldLayout::V174).t30_strgraphic,
            32
        );
        // x01 direction bit is at +3 in both layouts (extracta-verified).
        assert_eq!(FieldOffsets::for_layout(FieldLayout::V172).t01_dir, 3);
        assert_eq!(FieldOffsets::for_layout(FieldLayout::V174).t01_dir, 3);
    }
}
