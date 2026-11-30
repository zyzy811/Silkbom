//! Domain primitives for the BoardIR faithful core.
//!
//! These types describe *what a board is* (components, footprints, pads, nets).
//! BoardIR v1 is retired (ADR-004), so the earlier "format-neutral, shared by
//! v1 and v2" framing no longer applies: these are now the faithful-core
//! shapes, aligned field-for-field with the `to_board_ir` JSON output.
//! See `docs/ADR-001-domain-consolidation.md`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::format::Nm;

/// An empty BRD net name means "unconnected" — one rule shared by the parser
/// and the projector so an empty string never leaks into the IBOM schema as
/// `net: ""`. Accepts both a bare `String` and an `Option<String>` via
/// `Into<Option<String>>`; the generic keeps this statically dispatched.
pub(crate) fn optional_net<N: Into<Option<String>>>(net: N) -> Option<String> {
    net.into().filter(|n| !n.is_empty())
}

/// Footprint-LOCAL boundary `[min, max]` in the device coordinate frame.
///
/// The parser always fills it with geometry actually present in the BRD:
/// PLACE_BOUND (class 9 / subclass 251|250) when the footprint has one, the
/// placed pad envelope when it does not, and the x2B symbol bounds only when
/// the footprint has no pads at all. See [`BboxSource`] for provenance. The
/// front-end draws the box as `translate(center) rotate(-angle)
/// translate(min) rect(0,0,max-min)`, so `min`/`max` must stay local.
#[derive(Debug, Serialize, Deserialize, Default, Clone, Copy, PartialEq)]
#[serde(default)]
pub struct BboxInput {
    pub min: [Nm; 2],
    pub max: [Nm; 2],
}

/// Which BRD geometry produced [`Footprint::bbox`]. Required (not optional)
/// because it is provenance of real data, not a compatibility switch: the
/// mapper never branches on it, but reports and tests do.
#[derive(Debug, Serialize, Deserialize, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BboxSource {
    /// Real assembly boundary from PACKAGE GEOMETRY / PLACE_BOUND.
    PlaceBound,
    /// No PLACE_BOUND in the BRD: envelope of the placed pads.
    PadEnvelope,
    /// No PLACE_BOUND and no pads: x2B symbol bounds (last resort).
    #[default]
    SymbolBounds,
}

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Net {
    /// `net_{key}`; the net identity, stable across re-parses.
    pub id: String,
    pub name: String,
}

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Component {
    /// `inst_{x2d_key}`; one per placed instance.
    pub id: String,
    pub refdes: String,
    /// `null` when the BRD carries no component VALUE for this refdes.
    pub value: Option<String>,
    /// `fp_{x2d_key}`; links to the matching footprint's `id`.
    pub footprint_ref: String,
    pub layer: String,
    /// Do-not-populate flag; always false (the BRD has no DNP record).
    pub dnp: bool,
    /// Provenance of the VALUE field; always "BrdComponentField".
    pub source: String,
    pub properties: Vec<Property>,
    /// External MPN overlay key; not emitted by the BRD parser (projection only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_part_number: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Property {
    pub key: String,
    pub value: Value,
    pub source: Option<String>,
    pub confidence: Option<f64>,
}

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Footprint {
    /// `fp_{x2d_key}`; referenced by the component's `footprint_ref`.
    pub id: String,
    pub name: String,
    /// `null` when the symbol has no library path recorded.
    pub library_path: Option<String>,
    pub component_ref: String,
    pub center: [Nm; 2],
    pub rotation_deg: f64,
    pub layer: String,
    /// Real placed boundary in local coordinates. See [`BboxInput`].
    pub bbox: BboxInput,
    /// Provenance of `bbox`; always emitted by the BRD parser.
    pub bbox_source: BboxSource,
    pub pads: Vec<Pad>,
    /// Footprint-level graphics; the BRD parser emits none (empty array).
    pub graphics: Vec<Value>,
}

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Pad {
    pub number: String,
    pub pos: [Nm; 2],
    /// Local pad rotation in degrees, BRD-native (+φ, same orientation as
    /// the device angle). The projection sums it with the device angle to
    /// get the board-absolute pad angle; it is never pre-negated here.
    pub rotation_deg: f64,
    pub layers: Vec<String>,
    pub is_pin1: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub net: String,
    /// References the shared [`Padstack::id`] (schema 1.0.0).
    pub padstack: String,
}

/// Pad figure shape in the faithful core (BRD figure codes, `field_reader`'s
/// `figure_shape`). Serde renames to lowercase so the wire string is identical
/// to the historical `String` field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PadShape {
    #[default]
    Rect,
    Circle,
    Oval,
    Roundrect,
    Chamfrect,
    Octagon,
    Custom,
}

/// Pad type: through-hole or surface-mount. Closed two-value domain, so an
/// enum replaces the old `"th"`/`"smd"` string state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PadType {
    Th,
    #[default]
    Smd,
}

/// Drill hole cross-section: round or routed-slot (oval).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DrillShape {
    Circle,
    Oval,
}

/// A padstack definition (x1C): the physical pad figure shared by every pad
/// that references it. Lifted out of the per-pad inline fields (schema 1.0.0) so
/// each x1C is parsed once and pads reference it by [`Padstack::id`].
#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Padstack {
    /// `ps_<x1c_key>`; stable across re-parses.
    pub id: String,
    pub shape: PadShape,
    pub size: [Nm; 2],
    /// Through-hole or surface-mount.
    pub pad_type: PadType,
    /// V17x x1C plated flag (`flags & T1C_FLAG_PLATED != 0`). BoardIR evidence
    /// field only: used to distinguish a plated through-hole pad from a bare
    /// NPTH hole when classifying footprint mount style. Only meaningful when
    /// `pad_type == Th`; never projected into IBOM `PcbData` (upstream `Pad`
    /// is `additionalProperties: false`). Serialized with serde default so
    /// older IR documents without the key remain loadable.
    #[serde(default)]
    pub plated: bool,
    /// Drill envelope; present only for through-hole padstacks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drill: Option<Drill>,
    /// Custom-pad path; present only for custom shapes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub svgpath: Option<String>,
    /// Anti-pad envelope [width, height] on the first copper layer, present for
    /// through-hole pads. Copper-to-zone clearance is `(anti_w - pad_w) / 2`
    /// (KiCad `allegro_builder.cpp:2777`).
    ///
    /// Retained in BoardIR as evidence only: upstream genericjson v1 forbids
    /// extra `Pad` keys (`additionalProperties: false`), so this is never
    /// projected into IBOM. BRD pour cut-outs come from 0x34 keepouts instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anti_pad_size: Option<[Nm; 2]>,
    /// Thermal-relief gap (clearance between pad copper and the surrounding
    /// zone fill), derived from `(anti_pad_w - pad_w) / 2` when a thermal-relief
    /// component is defined (KiCad `allegro_builder.cpp:2803`). IR-only for the
    /// same schema reason as `anti_pad_size`; no front-end consumer today.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thermal_gap: Option<Nm>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Drill {
    pub diameter: Option<Nm>,
    // Match Python `d.get("shape", "circle")` when the key is absent.
    #[serde(default = "default_drill_shape")]
    pub shape: DrillShape,
    /// V172 structural drill envelope: [width, height], height 0 for round.
    /// Older BoardIR files omit it, so the projection keeps a legacy fallback.
    #[serde(default)]
    pub size: Option<[Nm; 2]>,
}

fn default_drill_shape() -> DrillShape {
    DrillShape::Circle
}

impl Default for Drill {
    fn default() -> Self {
        Self {
            diameter: None,
            shape: DrillShape::Circle,
            size: None,
        }
    }
}
