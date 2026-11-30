//! BoardIR faithful core -> IBOM genericjson v1 projection adapter.
//!
//! Pure-Rust replacement of the historical Python mapper. All downgrades happen
//! at this boundary (never in the core). Verified byte-for-semantics against the
//! golden projection by tests/golden_equivalence.rs.
//!
//! `convert` returns a strongly-typed [`crate::ibom::IbomDoc`] rather than a
//! `serde_json::Value` tree. Strong typing eliminates the per-node heap
//! allocation / per-value boxed variant that a `Value` tree costs for a
//! 400+ footprint / 5000+ track / 2000+ zone board — the `project` stage
//! hot spot.

use std::collections::HashMap;

use crate::format::{Nm, TargetUnit};
use crate::geometry::norm_angle;
use crate::ibom::{
    Bbox, Drawing, Edge, EdgesBbox, FaceLayers, Footprint as IbomFootprint, IbomDoc, Metadata, Pad,
    PcbData, Track, Zone,
};
use crate::ir::{BoardIr, Outline};
use crate::model::{Footprint, Pad as CorePad, Padstack};
use ibom_rules::{
    align_footprints_and_components, face_letter, face_letter_checked, projection_layer,
    ProjectionLayer,
};

/// Default silkscreen text height (mm). Allegro stores glyph size in a
/// board-global font table (x36_x08), not per-text; 1.0 mm is the common
/// refdes height and matches KiCad's default F.SilkS text size.
const SILK_TEXT_HEIGHT_MM: f64 = 1.0;

mod drawings;
mod footprint;
mod ibom_rules;
mod pad_numbers;
mod tracks;
mod zones;

use drawings::*;
use footprint::*;
use pad_numbers::project_pad_payload;
use tracks::*;
use zones::*;

/// Projection scale chosen by the caller (`--unit auto|mm|mil`).
///
/// BoardIR geometry is always integer nm; IBOM numbers are emitted in the
/// resolved target unit. `nm_divisor` handles geometry, `default_scale`
/// converts mm-authored projection defaults (e.g. the 1 mm silk text height)
/// into the same target domain. Keeping both in one value prevents a caller
/// from mixing mm geometry with mil defaults.
#[derive(Debug, Clone, Copy)]
pub(super) struct Scale {
    nm_divisor: f64,
    pub(super) default_scale: f64,
}

impl Scale {
    pub(super) const fn new(unit: TargetUnit) -> Self {
        Self {
            nm_divisor: unit.nm_per_unit(),
            default_scale: unit.default_scale(),
        }
    }

    /// mm scale used by unit-focused tests and by callers that compare
    /// projection values against the historical mm golden.
    #[cfg(test)]
    pub(super) fn mm() -> Self {
        Self::new(TargetUnit::Mm)
    }

    #[inline]
    pub(super) fn len(self, v: Nm) -> f64 {
        v.as_f64() / self.nm_divisor
    }

    #[inline]
    pub(super) fn len2(self, v: [Nm; 2]) -> [f64; 2] {
        [self.len(v[0]), self.len(v[1])]
    }

    #[inline]
    pub(super) fn len_opt(self, v: Option<Nm>) -> Option<f64> {
        v.map(|x| self.len(x))
    }

    /// Rescale a BoardIR 1.0.0 SVG path (integer nm text) into the target unit.
    fn path(self, path: &str) -> String {
        scale_svgpath(path, self.nm_divisor)
    }
}

/// Rescale a BoardIR 1.0.0 SVG path (integer nm text) into IBOM target-unit text.
///
/// Generated paths use uppercase `M/L/A/Z`. For `A`, arguments 3-5 are the
/// x-axis rotation and two flags — not lengths — so only radii and endpoints
/// are scaled. Unknown commands scale all numeric arguments, which is correct
/// for every path this parser emits.
fn scale_svgpath(path: &str, divisor: f64) -> String {
    let bytes = path.as_bytes();
    let mut out = String::with_capacity(path.len() + 8);
    let mut i = 0;
    let mut cmd = b'\0';
    let mut arg = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_alphabetic() {
            cmd = b.to_ascii_uppercase();
            arg = 0;
            out.push(b as char);
            i += 1;
        } else if b == b'-' || b == b'+' || b == b'.' || b.is_ascii_digit() {
            let start = i;
            if b == b'-' || b == b'+' {
                i += 1;
            }
            while i < bytes.len() {
                let c = bytes[i];
                let exponent_sign = (c == b'-' || c == b'+')
                    && matches!(bytes.get(i.wrapping_sub(1)), Some(b'e' | b'E'));
                if c.is_ascii_digit() || c == b'.' || c == b'e' || c == b'E' || exponent_sign {
                    i += 1;
                } else {
                    break;
                }
            }
            let token = &path[start..i];
            let is_arc_meta = cmd == b'A' && (2..=4).contains(&(arg % 7));
            if is_arc_meta {
                out.push_str(token);
            } else if let Ok(v) = token.parse::<f64>() {
                crate::geometry::fmt_num_into(&mut out, v / divisor);
            } else {
                out.push_str(token);
            }
            arg += 1;
        } else {
            out.push(b as char);
            i += 1;
        }
    }
    out
}

/// BoardIR keeps angles in the BRD-native orientation (+θ, same as the
/// official exportJson `SYM_ROTATE`): device F = norm(dev_raw/1000),
/// pad L = pad_raw/1000. Cadence's board-absolute pad angle is simply
/// `F + L` normalised — no negation needed now that the core is native.
/// Derived purely from two real BRD fields (x2D.rotation and x0D.rotation),
/// so it works for every refdes without any oracle lookup.
/// A 2-pad passive's "+180" exportJson quirk is deliberately omitted: for a
/// rectangular pad 180 deg is visually identical and cannot be inferred from
/// BRD structure without a refdes/value whitelist (which the spec forbids).
pub fn absolute_pad_angle(dev_deg: f64, local_deg: f64) -> f64 {
    norm_angle(dev_deg + local_deg)
}

/// Validate every layer label consumed by the projection before `convert`.
/// `convert` is a pure function returning a Value; the CLI calls this seam so
/// unsupported labels are a usage error instead of an F-side fallback.
pub fn validate_projection_layers(core: &BoardIr) -> Result<(), String> {
    fn push(errors: &mut Vec<String>, where_: &str, result: Result<(), String>) {
        if let Err(e) = result {
            errors.push(format!("{}: {}", where_, e));
        }
    }
    // Copper-layer tables and graphics may name inner layers: those graphics
    // are intentionally dropped by the F/B projection. Placed items may not.
    fn copper(errors: &mut Vec<String>, where_: &str, name: &str) {
        push(errors, where_, projection_layer(name).map(|_| ()));
    }
    fn placed(errors: &mut Vec<String>, where_: &str, name: &str) {
        push(
            errors,
            where_,
            face_letter_checked(name, where_).map(|_| ()),
        );
    }

    let mut errors = Vec::new();
    for l in &core.layers.layers {
        copper(&mut errors, "layers[].name", &l.name);
    }
    for c in &core.components {
        placed(&mut errors, "components[].layer", &c.layer);
    }
    for f in &core.footprints {
        placed(&mut errors, "footprints[].layer", &f.layer);
        for p in &f.pads {
            for l in &p.layers {
                placed(&mut errors, "pads[].layers[]", l);
            }
        }
    }
    for l in core.graphics.tracks.keys() {
        copper(&mut errors, "graphics.tracks key", l);
    }
    for l in core.graphics.zones.keys() {
        copper(&mut errors, "graphics.zones key", l);
    }
    for v in &core.graphics.vias {
        for l in &v.layers {
            copper(&mut errors, "vias[].layers[]", l);
        }
    }
    for (group, faces) in [
        ("silkscreen", &core.graphics.silkscreen),
        ("fabrication", &core.graphics.fabrication),
    ] {
        for l in faces.groups.keys() {
            placed(&mut errors, &format!("graphics.{} key", group), l);
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

/// Convert a BoardIR document into IBOM genericjson v1 (projection).
///
/// `unit` is the already-resolved target unit (`OutputUnit::resolve`), never
/// the raw user choice: Auto is resolved by the caller against
/// `source.board_units` so render (IR input) and preview (BRD input) share
/// exactly one projection rule.
pub fn convert(core: &BoardIr, unit: TargetUnit) -> IbomDoc {
    let scale = Scale::new(unit);
    let padstack_by_id: HashMap<&str, &Padstack> = core
        .padstacks
        .iter()
        .map(|ps| (ps.id.as_str(), ps))
        .collect();
    // refdes -> VALUE for footprint value injection (front-end renders the
    // value at the component centre, following its rotation).
    let value_by_ref: HashMap<&str, &str> = core
        .components
        .iter()
        .map(|c| (c.refdes.as_str(), c.value.as_deref().unwrap_or("")))
        .collect();
    let (mapped_fps, mapped_comps) =
        align_footprints_and_components(&core.components, &core.footprints, |fp| {
            let value = value_by_ref
                .get(fp.component_ref.as_str())
                .copied()
                .unwrap_or("");
            map_fp(fp, scale, &padstack_by_id, value)
        });

    let nets: Vec<String> = core
        .nets
        .iter()
        .filter(|n| !n.name.is_empty())
        .map(|n| n.name.clone())
        .collect();

    let title = if core.board.title.is_empty() {
        "Silkbom".to_owned()
    } else {
        core.board.title.clone()
    };
    // Built once: both track and zone projection look layers up by name.
    let idx = layer_index(&core.layers);
    let drawings = crate::ibom::Drawings {
        silkscreen: project_drawings(&core.graphics.silkscreen, scale, true),
        fabrication: project_drawings(&core.graphics.fabrication, scale, true),
    };
    // Upstream contract: font_data covers exactly the characters drawn on
    // the board (plus space), not a fixed ASCII table.
    let font_data = crate::stroke_font::font_data_for_drawings(&drawings);

    IbomDoc {
        pad_payload: project_pad_payload(core, scale),
        spec_version: 1,
        pcbdata: PcbData {
            edges_bbox: safe_edges_bbox(core, scale),
            edges: project_outline(&core.outline, scale),
            drawings,
            footprints: mapped_fps,
            font_data,
            tracks: project_tracks(core, &idx, scale),
            zones: project_zones(core, &idx, scale),
            metadata: Metadata {
                title,
                revision: core.board.revision.as_deref().unwrap_or("").to_owned(),
                company: core.board.company.clone(),
                date: core.board.date.clone(),
            },
            nets,
            bom: None,
            ibom_version: None,
        },
        components: mapped_comps,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::OutlineSegment;

    #[test]
    fn absolute_angle_from_structural_rotation() {
        // BoardIR stores the native F=dev, L=local (exportJson SYM_ROTATE).
        // Official abs = (F+L) mod 360, so the expected angles match the
        // oracle field-for-field with no convention translation.
        // U46: dev=90; local 0 -> abs 90, local 90 -> abs 180.
        assert_eq!(absolute_pad_angle(90.0, 0.0), 90.0);
        assert_eq!(absolute_pad_angle(90.0, 90.0), 180.0);
        // U41: dev=180; local 0 -> 180, local 90 -> 270.
        assert_eq!(absolute_pad_angle(180.0, 0.0), 180.0);
        assert_eq!(absolute_pad_angle(180.0, 90.0), 270.0);
        // U50 dev=270, local 0 -> 270; U78 dev=90 -> 90.
        assert_eq!(absolute_pad_angle(270.0, 0.0), 270.0);
        assert_eq!(absolute_pad_angle(90.0, 0.0), 90.0);
    }

    #[test]
    fn structural_outline_arc_projects_to_svgpath() {
        // BoardIR keeps only the BRD x01 structural fields. The projection
        // must turn them into a renderable edge without a coordinate/refdes
        // whitelist or an area heuristic.
        let outline = Outline {
            segments: vec![OutlineSegment::Arc {
                svgpath: None,
                start: Some([Nm::ZERO, Nm::ZERO]),
                end: Some([Nm::new(1_000_000), Nm::new(1_000_000)]),
                center: Some([Nm::ZERO, Nm::new(1_000_000)]),
                radius: Some(Nm::new(1_000_000)),
                width: Some(Nm::new(100_000)),
            }],
            ..Default::default()
        };
        let edges = project_outline(&outline, Scale::mm());
        assert_eq!(edges.len(), 1);
        match &edges[0] {
            Edge::Arc { width, svgpath } => {
                assert_eq!(*width, 0.1);
                assert_eq!(svgpath, "M 0 0 A 1 1 0 0 1 1 1");
            }
            other => panic!("expected arc, got {other:?}"),
        }
    }

    #[test]
    fn local_pad_size_is_not_pre_rotated() {
        // U41 top/bottom pin: local padstack figure 1.7 x 0.3 (horizontal),
        // device 180 + native local 90 => board-absolute 270. IBOM rotates the
        // LOCAL figure by -270 => vertical pin. Swapping to [0.3, 1.7] here
        // would double-rotate and draw a horizontal bar (the 2026-11-22
        // screenshot showed top/bottom pin rows fused into a line).
        let ps = Padstack {
            size: [Nm::new(1_700_000), Nm::new(300_000)],
            shape: crate::model::PadShape::Rect,
            pad_type: crate::model::PadType::Smd,
            ..Default::default()
        };
        let p = CorePad {
            rotation_deg: 90.0,
            ..Default::default()
        };
        let out = map_pad(&p, 180.0, &ps, Scale::mm());
        assert_eq!(out.angle, 270.0);
        assert_eq!(out.size, [1.7, 0.3]);

        // A native 270-degree device with local 0 keeps the local figure
        // size, and its absolute angle is 270 (official exportJson: U4/R10
        // et al. at native dev 270 all carry pad.angle 270).
        let ps2 = Padstack {
            size: [Nm::new(300_000), Nm::new(1_700_000)],
            shape: crate::model::PadShape::Rect,
            pad_type: crate::model::PadType::Smd,
            ..Default::default()
        };
        let p2 = CorePad {
            rotation_deg: 0.0,
            ..Default::default()
        };
        let out2 = map_pad(&p2, 270.0, &ps2, Scale::mm());
        assert_eq!(out2.angle, 270.0);
        assert_eq!(out2.size, [0.3, 1.7]);
    }

    #[test]
    fn custom_pad_without_geometry_degrades_to_rect() {
        // BRD figure code 22/23/30 maps to shape="custom"; when the linked x28
        // segment chain is unavailable (e.g. FLASH/NSIDED with no valid link),
        // emitting "custom" without svgpath/polygons crashes the front-end
        // (getPolygonsPath iterates undefined). Must degrade to a size-faithful
        // rect so the whole page still renders.
        let ps = Padstack {
            size: [Nm::new(1_000_000), Nm::new(1_000_000)],
            shape: crate::model::PadShape::Custom,
            pad_type: crate::model::PadType::Smd,
            svgpath: None,
            ..Default::default()
        };
        let out = map_pad(&CorePad::default(), 0.0, &ps, Scale::mm());
        assert_eq!(out.shape, "rect");
        assert_eq!(out.size, [1.0, 1.0]);
        assert!(out.svgpath.is_none());

        // With a real svgpath, keep "custom" so IBOM uses the precise outline.
        let ps2 = Padstack {
            shape: crate::model::PadShape::Custom,
            svgpath: Some("M 0 0 L 1000000 0 L 1000000 1000000 Z".to_owned()),
            ..ps
        };
        let out2 = map_pad(&CorePad::default(), 0.0, &ps2, Scale::mm());
        assert_eq!(out2.shape, "custom");
        assert_eq!(out2.svgpath.as_deref(), Some("M 0 0 L 1 0 L 1 1 Z"));
    }

    #[test]
    fn validation_allows_inner_copper_only_for_graphics() {
        let mut core = BoardIr::default();
        core.graphics.tracks.insert("In1.Cu".to_owned(), Vec::new());
        core.graphics.vias.push(crate::ir::Via {
            layers: vec!["In1.Cu".to_owned()],
            ..Default::default()
        });
        assert!(validate_projection_layers(&core).is_ok());

        let mut core = BoardIr::default();
        core.components.push(crate::model::Component {
            layer: "In1.Cu".to_owned(),
            ..Default::default()
        });
        let err = validate_projection_layers(&core).unwrap_err();
        assert!(
            err.contains("components[].layer") && err.contains("inner copper"),
            "{err}"
        );

        let mut core = BoardIr::default();
        core.footprints.push(Footprint {
            pads: vec![CorePad {
                layers: vec!["In1.Cu".to_owned()],
                ..Default::default()
            }],
            ..Default::default()
        });
        let err = validate_projection_layers(&core).unwrap_err();
        assert!(
            err.contains("pads[].layers[]") && err.contains("inner copper"),
            "{err}"
        );
    }
}
