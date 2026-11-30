//! BoardIR faithful-core strong-typed model.
//!
//! Mirrors `schemas/board_ir.schema.json`. Reuses the faithful-core shapes in
//! [`crate::model`] (Component/Footprint/Pad/Net) for components, footprints,
//! pads and nets. Length geometry is strongly typed (`Nm`, integer nanometres) — the earlier
//! `serde_json::Value` coordinate types existed only to preserve an int-vs-float
//! spelling that the golden data never actually carries (verified 0 integer
//! coordinates). Strong types let `BoardIr` derive `Serialize` so the CLI can
//! write JSON via `to_writer` without building a `Value` tree.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::format::{BoardUnits, Nm};
use crate::model::{Component, Footprint, Net, Padstack};

/// Top-level BoardIR document (faithful domain core).
#[derive(Debug, Serialize, Deserialize, Default)]
pub struct BoardIr {
    pub schema_version: String,
    #[serde(default)]
    pub source: SourceInfo,
    pub board: BoardInfo,
    #[serde(default)]
    pub layers: Layers,
    #[serde(default)]
    pub nets: Vec<Net>,
    #[serde(default)]
    pub components: Vec<Component>,
    #[serde(default)]
    pub footprints: Vec<Footprint>,
    /// Shared padstack definitions (schema 1.0.0); pads reference them by
    /// [`Padstack::id`] instead of inlining shape/size/drill per pad.
    #[serde(default)]
    pub padstacks: Vec<Padstack>,
    #[serde(default)]
    pub outline: Outline,
    #[serde(default)]
    pub graphics: Graphics,
    #[serde(default)]
    pub diagnostics: Vec<Diagnostic>,
    /// BRD design-rule evidence parsed from x1D/x2C. Purely informational:
    /// the IBOM projection never reads it and never fabricates `constraint_set`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constraints: Option<ConstraintEvidence>,
    /// BRD schematic-pin → symbol-pad links parsed from x12. Purely
    /// informational: pads/refdes on the board come from the placed geometry,
    /// so the IBOM projection never reads this evidence layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin_map: Option<PinMapEvidence>,
}

/// Input-file provenance (never fabricated).
#[derive(Debug, Serialize, Deserialize, Default)]
pub struct SourceInfo {
    pub file_name: String,
    pub file_size: usize,
    pub allegro_version: String,
    pub format_magic: u32,
    pub unit_divisor: u32,
    /// Unit system declared by the BRD header (0x180). Optional so imported
    /// IR from other formats stays valid; Auto falls back to mm when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board_units: Option<BoardUnits>,
    pub parser: String,
    pub parsed_at: String,
}

/// One downgrade / unknown-block / gap report.
#[derive(Debug, Serialize, Deserialize, Default)]
pub struct Diagnostic {
    pub severity: String,
    pub code: String,
    pub message: String,
}

/// Optional BRD constraint evidence. This is a faithful-core *record* of what
/// the BRD carries (names, membership, raw string/object references), not a
/// semantic DRC model: IBOM deliberately ignores it.
#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ConstraintEvidence {
    pub summary: ConstraintSummary,
    pub x1d: Vec<ConstraintTable>,
    pub x2c: Vec<ConstraintGroup>,
}

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ConstraintSummary {
    pub x1d_count: usize,
    pub x2c_count: usize,
    pub x2c_named_count: usize,
    pub x2c_with_member_count: usize,
    pub x2c_with_x28_owner_count: usize,
    pub x2c_with_x26_owner_count: usize,
    pub x1d_block_56_count: usize,
    pub x1d_block_256_count: usize,
    /// Object type histogram for x2C.ptr1, using lowercase hex keys and
    /// `"null"` for absent pointers.
    pub ptr1_type_counts: BTreeMap<String, usize>,
}

/// x1D is the global via/stackup constraint carrier: a fixed header followed
/// by `size_b` 56-byte records and `size_a` 256-byte records.
#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ConstraintTable {
    pub key: u32,
    pub offset: usize,
    pub size_a: usize,
    pub size_b: usize,
    pub span_bytes: usize,
    pub next_key: u32,
    pub next_type: Option<u8>,
    pub un_words: Vec<u32>,
    pub blocks_56: Vec<ConstraintBlock>,
    pub blocks_256: Vec<ConstraintBlock>,
}

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ConstraintBlock {
    pub index: usize,
    pub offset: usize,
    /// Printable ASCII runs (length >= 3), such as via rule and stackup names.
    pub ascii: Vec<String>,
    pub object_refs: Vec<ConstraintRef>,
    pub string_refs: Vec<ConstraintStringRef>,
}

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ConstraintRef {
    pub key: u32,
    #[serde(rename = "type")]
    pub kind: u8,
    pub word_offset: usize,
}

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ConstraintStringRef {
    pub word_offset: usize,
    pub value: String,
}

/// x2C is a named generic group container. Its members come from x37/x3C;
/// owners are discovered from pointer references in x28/x26 objects.
#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ConstraintGroup {
    pub key: u32,
    pub offset: usize,
    pub name: Option<String>,
    pub next_key: u32,
    pub next_type: Option<u8>,
    pub un2: u32,
    pub un3: u32,
    pub un4: u32,
    pub ptr1_key: u32,
    pub ptr1_type: Option<u8>,
    pub ptr2_key: u32,
    pub ptr2_type: Option<u8>,
    pub ptr2_value: Option<String>,
    pub ptr3_key: u32,
    pub ptr3_type: Option<u8>,
    pub bitmask: u32,
    pub members: Vec<ConstraintRef>,
    pub x28_owners: Vec<u32>,
    pub x26_owners: Vec<u32>,
    /// Reverse-reference histogram by owner object type (`0x28`, `0x26`, ...).
    pub referrer_type_counts: BTreeMap<String, usize>,
}

/// x12 links schematic pins (x11) to symbol pads (x32/x0D). The C++ parser
/// calls x12 "unknown", but its pointer fields are stable across V172/V174
/// samples; recording them closes the last unparsed object family without
/// inventing a board-level netlist.
#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PinMapEvidence {
    pub summary: PinMapSummary,
    pub links: Vec<PinLink>,
}

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PinMapSummary {
    pub x12_count: usize,
    pub x11_named_count: usize,
    pub x0d_pad_number_count: usize,
    pub parent_type_counts: BTreeMap<String, usize>,
    pub ptr2_type_counts: BTreeMap<String, usize>,
    pub ptr3_type_counts: BTreeMap<String, usize>,
    pub un0_nonzero_count: usize,
    pub un1_nonzero_count: usize,
}

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PinLink {
    pub key: u32,
    pub offset: usize,
    /// x10 (root) or x12 (next pin in the chain).
    pub parent_key: u32,
    pub parent_type: Option<u8>,
    /// x11 "Schematic Pin"; `pin_name` is its string-table text.
    pub pin_key: u32,
    pub pin_type: Option<u8>,
    pub pin_name: Option<String>,
    /// x32 "Symbol Pad"; `pad_number` resolves x32 -> x0D -> string.
    pub pad_key: u32,
    pub pad_type: Option<u8>,
    pub pad_number: Option<String>,
    pub un0: u32,
    pub un1: u32,
    /// V174-only fourth word (absent on V172).
    pub un2: Option<u32>,
}

/// v2 board metadata.
#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct BoardInfo {
    pub title: String,
    /// `null` when the BRD carries no revision; serde default keeps older
    /// documents (which omitted the field) loadable.
    pub revision: Option<String>,
    /// Board thickness in integer nanometres; `null` when the BRD has no
    /// stackup oracle (L2-03).
    pub thickness_nm: Option<Nm>,
    /// Legacy v1 fields; not emitted by the faithful-core parser.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub company: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub date: String,
    pub outline_bbox: BboxValue,
    /// Layer-stackup materials (Dk/Df/thickness). Not stored in the BRD binary
    /// and no external source is wired into the pure-Rust chain, so the
    /// faithful-core parser always emits `None` (field omitted).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stackup: Option<serde_json::Value>,
}

#[derive(Debug, Serialize, Deserialize, Default)]
pub struct BboxValue {
    pub min: [Nm; 2],
    pub max: [Nm; 2],
}

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Layers {
    /// Length unit of every coordinate/length field in this document.
    /// Strong-typed so an unknown unit is rejected at the serde boundary,
    /// matching the `const "nm"` constraint in board_ir.schema.json.
    /// IBOM output is deliberately unit-free (genericjson units are
    /// arbitrary); this contract belongs to the IR only.
    pub units: crate::format::LengthUnit,
    /// Coordinate axis convention; always "y-up" for BoardIR (raw BRD Y is
    /// negated at parse time). The projection boundary flips to Y-down.
    pub axis: String,
    pub copper_count: i64,
    pub layers: Vec<LayerDef>,
}

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LayerDef {
    pub index: i64,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub side: String,
    pub is_copper: bool,
}

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Outline {
    /// "exact" / "approx" / "unknown"
    pub source: String,
    pub segments: Vec<OutlineSegment>,
}

/// One board-outline segment (line / circle / arc). Internally tagged by
/// `type`, variant owns its fields. An `Arc` carries either a pre-built
/// `svgpath` (official exportJson) or the structural `start`/`end`/`center`/
/// `radius` from which the projection rebuilds the path.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum OutlineSegment {
    Segment {
        start: [Nm; 2],
        end: [Nm; 2],
        #[serde(skip_serializing_if = "Option::is_none")]
        width: Option<Nm>,
    },
    Circle {
        start: [Nm; 2],
        radius: Nm,
        #[serde(skip_serializing_if = "Option::is_none")]
        width: Option<Nm>,
    },
    Arc {
        #[serde(skip_serializing_if = "Option::is_none")]
        svgpath: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        start: Option<[Nm; 2]>,
        #[serde(skip_serializing_if = "Option::is_none")]
        end: Option<[Nm; 2]>,
        #[serde(skip_serializing_if = "Option::is_none")]
        center: Option<[Nm; 2]>,
        #[serde(skip_serializing_if = "Option::is_none")]
        radius: Option<Nm>,
        #[serde(skip_serializing_if = "Option::is_none")]
        width: Option<Nm>,
    },
}

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Graphics {
    pub silkscreen: LayerGroups,
    pub fabrication: LayerGroups,
    /// Layer name -> routed copper segments/arcs.
    pub tracks: BTreeMap<String, Vec<Track>>,
    /// Physical plated vias, each kept once before F/B projection.
    pub vias: Vec<Via>,
    pub zones: BTreeMap<String, Vec<Zone>>,
}

/// Routed copper geometry: a line segment or a centre/radius arc. Internally
/// tagged by `type` (serde's derive emits `{"type":"segment",...}` identical to
/// the historical `kind` string + parallel `Option` fields), so the wire shape
/// is unchanged while the variant now owns its fields — a `Segment` always has
/// `start`/`end`, an `Arc` always has `center`/`radius`.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Track {
    Segment {
        net: Option<String>,
        start: [Nm; 2],
        end: [Nm; 2],
        #[serde(skip_serializing_if = "Option::is_none")]
        width: Option<Nm>,
    },
    Arc {
        net: Option<String>,
        start: [Nm; 2],
        end: [Nm; 2],
        center: [Nm; 2],
        radius: Nm,
        #[serde(skip_serializing_if = "Option::is_none")]
        startangle: Option<f64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        endangle: Option<f64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        width: Option<Nm>,
    },
}

/// Physical via: the IBOM F/B zero-length tracks are a projection of this one
/// object, never stored twice in the faithful core.
#[derive(Debug, Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Via {
    pub pos: [Nm; 2],
    pub diameter: Nm,
    /// Drill (hole) diameter from the padstack's x1C drillsize field. `None`
    /// when the padstack carries no drill (rare). Populated so the IBOM
    /// projection can emit `drillsize`, turning the zero-length track into a
    /// tented-via-with-hole that renders distinct from a plain track.
    pub drill: Option<Nm>,
    pub net: Option<String>,
    pub layers: Vec<String>,
}

/// Copper pour stored as its real outline path (thermal spokes/droplets
/// included), grouped by original layer name.
#[derive(Debug, Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Zone {
    pub net: Option<String>,
    pub svgpath: String,
    pub layer: Option<String>,
    /// Cut-out (island/hole) outlines of the same pour; each is an independent
    /// closed SVG path subtracted from the boundary (evenodd fill). Empty when
    /// the pour has no cut-outs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cutouts: Vec<String>,
}

/// Layer-group maps (F.Silkscreen -> list of graphics, etc.). Strong-typed as a
/// heterogeneous `GraphicItem` enum (L6): the schema permits svgpath/segment/
/// text/... item shapes, but the BRD parser today emits only `text`; the other
/// variants are passthrough for overlays/future readers. Strong typing removes
/// the per-item `serde_json::Value` node overhead that the coordinate narrowing
/// (L1-L5) could not reach.
#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LayerGroups {
    #[serde(flatten)]
    pub groups: BTreeMap<String, Vec<GraphicItem>>,
}

/// One silkscreen/fabrication graphic item, discriminated by its `type`.
///
/// Internally tagged by `type` so the serialized shape stays identical to the
/// historical object-with-`type` JSON; serde's derive (not a hand-written
/// serializer) handles the dispatch. The BRD parser only ever produces the
/// [`GraphicItem::Text`] variant (x30 REF DES / value labels); `Svgpath` and
/// `Segment` are schema passthrough used by the drawings overlay.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum GraphicItem {
    /// REF DES / value text (x30), the only variant the BRD parser emits.
    Text(GraphicText),
    /// Pre-rendered SVG path (passthrough; official exportJson strokes, and
    /// BRD x14 line-segment/arc strokes). `thickness` is the stroke width in
    /// output units; the viewer strokes it only when present.
    Svgpath {
        svgpath: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        thickness: Option<Nm>,
    },
    /// Line segment (passthrough). `end` defaults to `start`, `width` to the
    /// projection stroke width when absent.
    Segment {
        start: [Nm; 2],
        #[serde(skip_serializing_if = "Option::is_none")]
        end: Option<[Nm; 2]>,
        #[serde(skip_serializing_if = "Option::is_none")]
        width: Option<Nm>,
    },
    /// Filled polygon: a 0x28 PACKAGE GEOMETRY shape (silkscreen/assembly
    /// filled region — fiducial, logo, pin-1 marker). `svgpath` is the closed
    /// contour; the viewer fills it when `filled` is true. `width` is the
    /// outline stroke width (0 for pure fills).
    Polygon {
        svgpath: String,
        filled: bool,
        width: Nm,
    },
    /// Full circle: a BRD x01 arc whose start==end (a closed 360° ring —
    /// silkscreen fiducials, round capacitor body outlines). `start` is the
    /// *centre* (matching official exportJson's `circle`), `radius` the ring
    /// radius, `width` the stroke width. A start==end SVG arc would otherwise
    /// degenerate to nothing, so full circles get their own variant.
    Circle {
        start: [Nm; 2],
        radius: Nm,
        #[serde(skip_serializing_if = "Option::is_none")]
        width: Option<Nm>,
    },
}

/// x30 silkscreen/fabrication text with first-class layer semantics (class /
/// subclass / face as Allegro stores them, plus the raw numeric codes for
/// cross-checking). Field order matches the historical alphabetical JSON key
/// order so `to_writer` output stays byte-stable.
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct GraphicText {
    pub align: u8,
    pub char_width: Nm,
    pub class: String,
    pub class_code: u8,
    pub face: String,
    pub height: Nm,
    pub layer: String,
    pub reversed: bool,
    pub rotation_deg: f64,
    pub start: [Nm; 2],
    pub stroke: Nm,
    pub subclass: String,
    pub subclass_code: u8,
    pub text: String,
}
