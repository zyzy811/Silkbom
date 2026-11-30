//! IBOM genericjson v1 output model (strong-typed projection target).
//!
//! This is the projection's *output* side, mirroring what `mapper::convert`
//! produces for the interactive-BOM front-end. It is strongly typed for the
//! exact same reason `BoardIr` was strongly typed: a `serde_json::Value`
//! tree costs a heap allocation per node and a boxed variant per value, which
//! for a 400+ footprint / 5000+ track / 2000+ zone board amounts to a ~10x
//! memory blow-up and dominates the `project` stage wall-clock.
//!
//! Every geometry field here is `f64` / `[f64; 2]` (never `Value`), so the
//! whole document derives `Serialize` and the CLI streams it straight to the
//! writer with `to_writer` — no intermediate tree, no `json!` macro.
//!
//! The two *genuinely* dynamic corners stay as `serde_json::Value` on purpose:
//!   - `Component::extra_fields` — arbitrary user properties (key/value pairs
//!     whose names and shapes are not known until parse time).
//!   - `Glyph::l` / `Footprint::drawings` — newstroke polyline segments and a
//!     passthrough array the BRD parser leaves empty; neither is a hot path.
//!
//! These are few and cold, so keeping them dynamic is the right trade.
//!
//! Field order: every `struct` declares its fields in alphabetical key order so
//! `to_writer` output matches the historical `json!` + `BTreeMap` byte order.
//! The two internally-tagged enums (`Edge`, `Drawing`) place their `type` tag
//! first — serde's standard internally-tagged layout; the golden equivalence
//! test compares `Value::Object` maps order-insensitively, so this is fine.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Top-level IBOM genericjson v1 document.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IbomDoc {
    pub components: Vec<Component>,
    /// BRD-only pad numbers and mount classification: a first-class field of
    /// our own projection (scheme B), carried in memory to the HTML renderer.
    /// `#[serde(skip)]` keeps the `.ibom.json` file upstream-schema-valid and
    /// byte-identical to the frozen golden; the official `render` path has no
    /// such data and leaves it at its `Default` (empty maps).
    #[serde(skip)]
    pub pad_payload: PadPayload,
    pub pcbdata: PcbData,
    pub spec_version: i64,
}

/// Pad numbers and mount style projected from BRD evidence.
///
/// Previously only reachable as a gzip+base64 JS side channel built straight
/// from `BoardIr`. It is now produced by the mapper alongside the rest of the
/// projection and consumed by the HTML renderer from `IbomDoc`, so the data
/// has one owner and one injection path. `mounts` is declared before
/// `numbers` (alphabetical) so `serde_json::to_string` keeps the historical
/// key order of the old `json!({"numbers":..., "mounts":...})` payload.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PadPayload {
    pub mounts: BTreeMap<String, String>,
    pub numbers: BTreeMap<String, Vec<(String, f64, f64)>>,
}

/// The inner `pcbdata` object the front-end consumes (edges/bbox/footprints/
/// tracks/zones/... plus the injected `bom`/`ibom_version`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PcbData {
    pub drawings: Drawings,
    pub edges: Vec<Edge>,
    pub edges_bbox: EdgesBbox,
    pub font_data: BTreeMap<String, Glyph>,
    pub footprints: Vec<Footprint>,
    pub metadata: Metadata,
    pub nets: Vec<String>,
    pub tracks: FaceLayers<Vec<Track>>,
    pub zones: FaceLayers<Vec<Zone>>,
    /// Injected by the HTML renderer (not present in the `.ibom.json` file).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bom: Option<Value>,
    /// Injected by the HTML renderer (not present in the `.ibom.json` file).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ibom_version: Option<String>,
}

/// F/B face split used by `tracks`, `zones` and `drawings` sub-maps.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaceLayers<T> {
    #[serde(rename = "F")]
    pub front: T,
    #[serde(rename = "B")]
    pub back: T,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EdgesBbox {
    pub maxx: f64,
    pub maxy: f64,
    pub minx: f64,
    pub miny: f64,
}

/// One board-outline edge (segment / circle / arc).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Edge {
    Segment {
        start: [f64; 2],
        end: [f64; 2],
        width: f64,
    },
    Circle {
        start: [f64; 2],
        radius: f64,
        width: f64,
    },
    Arc {
        width: f64,
        svgpath: String,
    },
}

/// Silkscreen + fabrication drawing groups, each F/B split.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Drawings {
    pub fabrication: FaceLayers<Vec<Drawing>>,
    pub silkscreen: FaceLayers<Vec<Drawing>>,
}

/// One silkscreen/fabrication drawing item (discriminated by `type`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Drawing {
    Svgpath {
        svgpath: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        thickness: Option<f64>,
    },
    Segment {
        start: [f64; 2],
        end: [f64; 2],
        width: f64,
    },
    Polygon {
        svgpath: String,
        filled: bool,
        width: f64,
    },
    Circle {
        start: [f64; 2],
        radius: f64,
        width: f64,
    },
    Text {
        pos: [f64; 2],
        text: String,
        height: f64,
        width: f64,
        justify: [i32; 2],
        thickness: f64,
        attr: Vec<String>,
        angle: f64,
        #[serde(rename = "ref")]
        is_ref: i32,
    },
}

/// One IBOM footprint (the projection of a BoardIR footprint).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Footprint {
    pub bbox: Bbox,
    pub center: [f64; 2],
    pub drawings: Vec<Value>,
    pub layer: String,
    pub pads: Vec<Pad>,
    #[serde(rename = "ref")]
    pub refdes: String,
    // Upstream genericjson schema forbids footprint.value; the frontend
    // backfills it from the BOM row. Keep it in memory for preview/render but
    // never serialize it, so our IBOM stays schema-valid.
    #[serde(skip)]
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bbox {
    pub angle: f64,
    pub pos: [f64; 2],
    pub relpos: [f64; 2],
    pub size: [f64; 2],
}

/// One IBOM pad (F/B expansion of a BoardIR pad is pre-applied here).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pad {
    pub angle: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drillshape: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drillsize: Option<[f64; 2]>,
    pub layers: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub net: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin1: Option<i32>,
    pub pos: [f64; 2],
    pub shape: String,
    pub size: [f64; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub svgpath: Option<String>,
    #[serde(rename = "type")]
    pub pad_type: String,
}

/// One IBOM track (segment / arc), or a via zero-length track with a hole.
///
/// All shape-specific fields are `Option`: a segment carries `start`/`end`, an
/// arc carries `center`/`radius`/`startangle`/`endangle`, a via carries a
/// zero-length `start`==`end` plus `drillsize`. Alphabetical key order.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Track {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub center: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drillsize: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endangle: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub net: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub startangle: Option<f64>,
    pub width: f64,
}

/// One IBOM copper zone (filled with evenodd so cut-outs carve holes).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Zone {
    pub fillrule: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub net: Option<String>,
    pub svgpath: String,
}

/// Board metadata block.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Metadata {
    pub company: String,
    pub date: String,
    pub revision: String,
    pub title: String,
}

/// One newstroke glyph `{w, l}` entry in `font_data`. `l` is a list of
/// polylines, each a list of `[x, y]` points.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Glyph {
    pub l: Vec<Vec<[f64; 2]>>,
    pub w: f64,
}

/// One IBOM component (the projection of a BoardIR component).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Component {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extra_fields: Option<BTreeMap<String, Value>>,
    pub footprint: String,
    pub layer: String,
    #[serde(rename = "ref")]
    pub refdes: String,
    pub val: String,
}

/// Round every geometry float in the document to 6 decimals through
/// [`crate::html::serialize::round_half_even`], mirroring the Python
/// renderer's `round(x, 6)` numerically. The shared primitive canonicalizes
/// `-0.0`, which is what keeps it out of the emitted bytes.
///
/// This is the strong-typed replacement for the old `round_floats(&mut Value)`
/// recursive walk: instead of descending a `serde_json::Value` tree (one heap
/// node per value), it walks the `IbomDoc` fields the compiler already knows,
/// so a field added here is guaranteed to be rounded (or explicitly skipped)
/// rather than silently missed by a map-key string match.
///
/// `bom` is deliberately left untouched — its `fields` values are `String`s,
/// never geometry floats, so there is nothing to round there.
impl IbomDoc {
    pub fn round_floats(&mut self) {
        use crate::html::serialize::round_half_even;
        fn r6(v: &mut f64) {
            *v = round_half_even(*v, 6);
        }
        fn pair(v: &mut [f64; 2]) {
            r6(&mut v[0]);
            r6(&mut v[1]);
        }
        fn opt(v: &mut Option<f64>) {
            if let Some(x) = v.as_mut() {
                r6(x);
            }
        }
        fn opt_pair(v: &mut Option<[f64; 2]>) {
            if let Some(x) = v.as_mut() {
                pair(x);
            }
        }

        let p = &mut self.pcbdata;

        p.edges_bbox.maxx = round_half_even(p.edges_bbox.maxx, 6);
        p.edges_bbox.maxy = round_half_even(p.edges_bbox.maxy, 6);
        p.edges_bbox.minx = round_half_even(p.edges_bbox.minx, 6);
        p.edges_bbox.miny = round_half_even(p.edges_bbox.miny, 6);

        for e in &mut p.edges {
            match e {
                Edge::Segment { start, end, width } => {
                    pair(start);
                    pair(end);
                    r6(width);
                }
                Edge::Circle {
                    start,
                    radius,
                    width,
                } => {
                    pair(start);
                    r6(radius);
                    r6(width);
                }
                Edge::Arc { width, .. } => r6(width),
            }
        }

        for g in [&mut p.drawings.fabrication, &mut p.drawings.silkscreen] {
            for d in g.front.iter_mut().chain(g.back.iter_mut()) {
                match d {
                    Drawing::Svgpath { thickness, .. } => opt(thickness),
                    Drawing::Segment { start, end, width } => {
                        pair(start);
                        pair(end);
                        r6(width);
                    }
                    Drawing::Polygon { width, .. } => r6(width),
                    Drawing::Circle {
                        start,
                        radius,
                        width,
                    } => {
                        pair(start);
                        r6(radius);
                        r6(width);
                    }
                    Drawing::Text {
                        pos,
                        height,
                        width,
                        angle,
                        ..
                    } => {
                        pair(pos);
                        r6(height);
                        r6(width);
                        r6(angle);
                    }
                }
            }
        }

        for fp in &mut p.footprints {
            pair(&mut fp.center);
            r6(&mut fp.bbox.angle);
            pair(&mut fp.bbox.pos);
            pair(&mut fp.bbox.relpos);
            pair(&mut fp.bbox.size);
            for pad in &mut fp.pads {
                r6(&mut pad.angle);
                opt_pair(&mut pad.drillsize);
                pair(&mut pad.pos);
                pair(&mut pad.size);
            }
        }

        for t in p.tracks.front.iter_mut().chain(p.tracks.back.iter_mut()) {
            if let Some(c) = t.center.as_mut() {
                pair(c);
            }
            opt(&mut t.drillsize);
            if let Some(e) = t.end.as_mut() {
                pair(e);
            }
            opt(&mut t.endangle);
            opt(&mut t.radius);
            if let Some(s) = t.start.as_mut() {
                pair(s);
            }
            opt(&mut t.startangle);
            r6(&mut t.width);
        }

        // `zones` carry only `fillrule`/`net`/`svgpath` (all strings), so there
        // is no geometry float to round there.

        for glyph in p.font_data.values_mut() {
            r6(&mut glyph.w);
            for polyline in &mut glyph.l {
                for pt in polyline {
                    pair(pt);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_doc() -> IbomDoc {
        IbomDoc {
            components: vec![],
            pad_payload: PadPayload::default(),
            pcbdata: PcbData {
                drawings: Drawings {
                    fabrication: FaceLayers {
                        front: vec![],
                        back: vec![],
                    },
                    silkscreen: FaceLayers {
                        front: vec![],
                        back: vec![],
                    },
                },
                edges: vec![],
                edges_bbox: EdgesBbox {
                    maxx: 0.0,
                    maxy: 0.0,
                    minx: 0.0,
                    miny: 0.0,
                },
                font_data: BTreeMap::new(),
                footprints: vec![],
                metadata: Metadata {
                    company: String::new(),
                    date: String::new(),
                    revision: String::new(),
                    title: String::new(),
                },
                nets: vec![],
                tracks: FaceLayers {
                    front: vec![],
                    back: vec![],
                },
                zones: FaceLayers {
                    front: vec![],
                    back: vec![],
                },
                bom: None,
                ibom_version: None,
            },
            spec_version: 1,
        }
    }

    /// Scheme B keeps the pad payload in memory for the HTML renderer but
    /// never serialises it: the `.ibom.json` file (and its frozen golden) must
    /// stay upstream-schema-valid and byte-stable regardless of payload data.
    #[test]
    fn pad_payload_is_in_memory_only() {
        let mut doc = empty_doc();
        doc.pad_payload
            .numbers
            .insert("U1".to_owned(), vec![("1".to_owned(), 1.0, 2.0)]);
        doc.pad_payload
            .mounts
            .insert("U1".to_owned(), "SMT".to_owned());
        let json = serde_json::to_string(&doc).unwrap();
        assert!(!json.contains("pad_payload"), "{json}");
        assert!(!json.contains("\"mounts\""), "{json}");
        assert!(!json.contains("\"numbers\""), "{json}");
        // Round-trip: the official render path reads a JSON with no payload
        // and must get the empty Default, not an error.
        let back: IbomDoc = serde_json::from_str(&json).unwrap();
        assert!(back.pad_payload.numbers.is_empty());
        assert!(back.pad_payload.mounts.is_empty());
    }

    #[test]
    fn round_floats_normalizes_negative_zero_in_edges_bbox() {
        // edges_bbox used to call the old rounding primitive directly,
        // bypassing sign-of-zero normalization. Exercise that field
        // explicitly so a future refactor cannot reintroduce the leak.
        let mut doc = empty_doc();
        doc.pcbdata.edges_bbox = EdgesBbox {
            maxx: -0.0,
            maxy: -1e-7, // rounds to -0 before normalization
            minx: -12.5, // a genuine negative must survive
            miny: 0.0,
        };
        doc.round_floats();
        let b = &doc.pcbdata.edges_bbox;
        for v in [b.maxx, b.maxy, b.miny] {
            assert_eq!(v, 0.0);
            assert!(!v.is_sign_negative(), "negative zero leaked: {v:?}");
        }
        // Non-zero negatives are real geometry and must keep their sign.
        assert_eq!(b.minx, -12.5);
        let json = serde_json::to_string(&doc).unwrap();
        assert!(!json.contains("-0.0"), "{json}");
    }
}
