//! Split-out projection helpers: map_shape, map_pad, map_pad_expanded, map_fp.
//! `pub(super)` only; `mapper::*` public API is unchanged.

use super::*;

/// Project a core [`crate::model::PadShape`] onto the IBOM output `shape`
/// string. IBOM has no octagon (maps to "custom"); the exhaustive match is the
/// single place this downgrade is decided.
pub(super) fn map_shape(shape: crate::model::PadShape) -> &'static str {
    use crate::model::PadShape;
    match shape {
        PadShape::Rect => "rect",
        PadShape::Circle => "circle",
        PadShape::Oval => "oval",
        PadShape::Roundrect => "roundrect",
        PadShape::Chamfrect => "chamfrect",
        PadShape::Octagon => "custom", // IBOM has no octagon
        PadShape::Custom => "custom",
    }
}

/// BoardIR keeps `Pad.size` as the LOCAL padstack figure (x1C t13 `w`/`h`)
/// and `Pad.rotation_deg` as the LOCAL x0D angle in BRD-native orientation
/// (+φ; `absolute_pad_angle` sums it with the device angle). IBOM's `drawPad()` rotates
/// the figure by `-angle` exactly once (`ctx.rotate(-deg2rad(pad.angle))` in
/// openscopeproject/InteractiveHtmlBom <https://github.com/openscopeproject/InteractiveHtmlBom> web/render.js). Therefore the projection
/// must pass the local size through unchanged: swapping w/h for odd quarter
/// turns would rotate the pad a SECOND time and draw U41/U46 top+bottom rows
/// horizontal (they collapse into a line at the 0.5 mm pin pitch).
///
/// exportJson's `size` is the *post-rotation* axis-aligned bBox, but it is
/// paired with a local `svgpath` (`shape="custom"`) which IBOM prefers, so
/// its size field is metadata only. Never copy that convention into `size`
/// unless also emitting the matching local `svgpath`.
pub(super) fn map_pad(p: &CorePad, dev_deg: f64, ps: &Padstack, scale: Scale) -> Pad {
    let layers: Vec<String> = p
        .layers
        .iter()
        .take(2)
        .map(|s| face_letter(s, "pad").to_owned())
        .collect();
    let local_deg = p.rotation_deg;
    let abs_deg = absolute_pad_angle(dev_deg, local_deg);
    let size = scale.len2(ps.size);
    // A "custom" figure (BRD shape code 22/23/30) only renders in IBOM when it
    // carries real geometry (`svgpath` / `polygons`). `field_reader` recovers
    // SHAPE_SYMBOL outlines from the linked x28 segment chain in the BRD, but
    // FLASH/NSIDED padstacks without a valid link still have no vertices;
    // emitting shape="custom" with no geometry makes the front-end's
    // `getPolygonsPath` iterate `undefined` and abort the whole page. Degrade
    // to a size-faithful rectangle in that case: the pad's position and
    // envelope stay exact, only the outline detail is approximated. When a
    // real svgpath IS present (BRD segment chain or octagon code 3), keep
    // "custom" so the front-end uses the precise path.
    let mut shape = map_shape(ps.shape);
    if shape == "custom" && ps.svgpath.as_deref().is_none_or(|s| s.is_empty()) {
        shape = "rect";
    }
    let mut out = Pad {
        layers,
        pos: scale.len2(p.pos),
        size,
        shape: shape.to_owned(),
        pad_type: if ps.pad_type == crate::model::PadType::Th {
            "th".to_owned()
        } else {
            "smd".to_owned()
        },
        angle: abs_deg,
        pin1: None,
        net: None,
        svgpath: None,
        drillshape: None,
        drillsize: None,
    };
    if p.number == "1" || p.is_pin1 {
        out.pin1 = Some(1);
    }
    out.net = crate::model::optional_net(p.net.clone());
    if let Some(svg) = &ps.svgpath {
        if !svg.is_empty() {
            out.svgpath = Some(scale.path(svg));
        }
    }
    if ps.pad_type == crate::model::PadType::Th {
        if let Some(d) = &ps.drill {
            let circle = d.shape == crate::model::DrillShape::Circle;
            let drillsize: [f64; 2] = if let Some(sz) = d.size {
                // exportJson carries a real drill envelope: [diameter, 0]
                // for round holes, [width, height] for routed slots.
                scale.len2(sz)
            } else {
                let smallest = ps
                    .size
                    .iter()
                    .map(|v| scale.len(*v))
                    .fold(f64::INFINITY, f64::min);
                let dia = match d.diameter {
                    Some(x) if x.as_i64() != 0 => scale.len(x),
                    _ => smallest * 0.5,
                };
                if circle {
                    [dia, 0.0]
                } else {
                    [dia, dia * 1.5]
                }
            };
            out.drillshape = Some(if circle {
                "circle".to_owned()
            } else {
                // A non-circular drill (routed slot) is IBOM's "oblong", not
                // "oval": the front-end `drawPadHole` only builds an oblong
                // path for "oblong" (and "rect"); any other value falls through
                // to a circle. Emitting "oval" rendered every slot as a round
                // hole (J5's oblong pads showed round mask openings).
                "oblong".to_owned()
            });
            out.drillsize = Some(drillsize);
        } else {
            // IR keeps a missing drill as `None`: that is the faithful BRD
            // reading for zero-sized NPTH pads. IBOM/genericjson instead
            // requires `drillshape` + `drillsize` whenever `type == "th"`,
            // and upstream renderers assume `drillsize` is present. KiCad,
            // EasyEDA and Allegro exportJson all emit a zero drill for this
            // case instead of omitting it. Project it as a zero-area circle:
            // no invented copper/hole fact in IR, no renderer crash here.
            out.drillshape = Some("circle".to_owned());
            out.drillsize = Some([0.0, 0.0]);
        }
    }
    out
}

/// Official exportJson represents one plated through-hole pad as TWO IBOM
/// pad objects at the same position: a `th` pad on the component face
/// (carrying the drill) and an `smd` pad on the OPPOSITE face (no drill).
/// Emitting a single `th` pad halves the visible pad count on connectors/BGAs
/// (J2 10 vs 20, U40 120 vs 240).
pub(super) fn map_pad_expanded(p: &CorePad, dev_deg: f64, ps: &Padstack, scale: Scale) -> Vec<Pad> {
    let primary = map_pad(p, dev_deg, ps, scale);
    if ps.pad_type != crate::model::PadType::Th {
        return vec![primary];
    }
    // The mirror pad belongs to the OPPOSITE face. Hardcoding "B" stacked
    // both objects on the back for back-side components (J3/J4), losing the
    // front copper ring. Official exportJson emits B-th + F-smd there, an
    // exact mirror of the front-side F-th + B-smd case.
    let back_layers = primary
        .layers
        .iter()
        .map(|layer| match layer.as_str() {
            "F" => "B".to_owned(),
            "B" => "F".to_owned(),
            other => other.to_owned(),
        })
        .collect();
    let back = Pad {
        layers: back_layers,
        pad_type: "smd".to_owned(),
        drillshape: None,
        drillsize: None,
        pin1: None,
        ..primary.clone()
    };
    vec![primary, back]
}

pub(super) fn map_fp(
    fp: &Footprint,
    scale: Scale,
    padstacks: &HashMap<&str, &Padstack>,
    value: &str,
) -> IbomFootprint {
    let pos = scale.len2(fp.center);
    // The IR carries one canonical footprint-local boundary, resolved by the
    // parser from real BRD geometry (PLACE_BOUND -> pad envelope -> x2B).
    // Projection is a single transform; there is no optional-field priority
    // logic here. IBOM semantics: pos = device origin, angle = placement
    // rotation, relpos = local lower-left corner, size = local extent.
    let relpos = scale.len2(fp.bbox.min);
    let bbox_max = scale.len2(fp.bbox.max);
    let mut bbox_size = [
        (bbox_max[0] - relpos[0]).abs(),
        (bbox_max[1] - relpos[1]).abs(),
    ];
    if bbox_size.iter().any(|&v| v <= 0.0) {
        bbox_size = [2.0 * scale.default_scale, 2.0 * scale.default_scale];
    }
    IbomFootprint {
        refdes: fp.component_ref.clone(),
        value: value.to_owned(),
        center: pos,
        bbox: Bbox {
            pos,
            relpos,
            size: bbox_size,
            angle: fp.rotation_deg,
        },
        pads: fp
            .pads
            .iter()
            .flat_map(|p| {
                // A pad referencing a padstack absent from the IR is a broken
                // BRD/IR pair, not an internal invariant: skip that pad rather
                // than panic the whole projection. The footprint outline and
                // all other pads stay exact. Warn with refdes + padstack id so
                // the loss is reproducible and auditable (no sample paths).
                let Some(ps) = padstacks.get(p.padstack.as_str()) else {
                    log::warn!(
                        refdes = fp.component_ref.as_str(),
                        padstack = p.padstack.as_str();
                        "pad {}: padstack {} missing; skip",
                        fp.component_ref,
                        p.padstack
                    );
                    return Vec::new();
                };
                map_pad_expanded(p, fp.rotation_deg, ps, scale)
            })
            .collect(),
        drawings: Vec::new(),
        layer: face_letter(&fp.layer, "footprint").to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::Nm;
    use crate::model::{BboxInput, PadShape, PadType};

    #[test]
    fn missing_padstack_skips_only_the_broken_pad() {
        // A pad with a padstack absent from the IR must not panic the whole
        // projection; only that pad is dropped, valid pads stay exact.
        let good = CorePad {
            number: "1".to_owned(),
            padstack: "ps-good".to_owned(),
            ..Default::default()
        };
        let broken = CorePad {
            number: "2".to_owned(),
            padstack: "ps-missing".to_owned(),
            ..Default::default()
        };
        let fp = Footprint {
            component_ref: "U1".to_owned(),
            layer: "F.Cu".to_owned(),
            bbox: BboxInput {
                min: [Nm::ZERO, Nm::ZERO],
                max: [Nm::new(2_000_000), Nm::new(2_000_000)],
            },
            pads: vec![good, broken],
            ..Default::default()
        };
        let ps = Padstack {
            id: "ps-good".to_owned(),
            size: [Nm::new(1_000_000), Nm::new(1_000_000)],
            shape: PadShape::Rect,
            pad_type: PadType::Smd,
            ..Default::default()
        };
        let padstacks: HashMap<&str, &Padstack> = [("ps-good", &ps)].into_iter().collect();
        let out = map_fp(&fp, Scale::mm(), &padstacks, "VAL");
        assert_eq!(out.pads.len(), 1, "only the valid pad should be emitted");
        assert_eq!(out.pads[0].pos, [0.0, 0.0]);
    }

    #[test]
    fn th_without_ir_drill_projects_zero_area_circle() {
        // Zero-sized NPTH padstacks stay drill=None in IR, but IBOM's th
        // contract requires a drillsize. The projection must synthesize a
        // zero-area circle so drawPadHole() does not abort the whole page.
        let p = CorePad::default();
        let ps = Padstack {
            size: [Nm::ZERO, Nm::ZERO],
            shape: PadShape::Rect,
            pad_type: PadType::Th,
            ..Default::default()
        };

        let out = map_pad(&p, 0.0, &ps, Scale::mm());

        assert_eq!(out.pad_type, "th");
        assert_eq!(out.drillshape.as_deref(), Some("circle"));
        assert_eq!(out.drillsize, Some([0.0, 0.0]));
    }

    #[test]
    fn th_back_pad_lands_on_opposite_face() {
        // Official exportJson mirrors a plated hole: F-th + B-smd for a front
        // component, B-th + F-smd for a back one. Hardcoding "B" used to stack
        // both pads on the back for J3/J4, dropping the front copper ring.
        let ps = Padstack {
            size: [Nm::new(1_000_000), Nm::new(1_000_000)],
            shape: PadShape::Circle,
            pad_type: PadType::Th,
            ..Default::default()
        };
        for (ir_layer, front, back) in [("F.Cu", "F", "B"), ("B.Cu", "B", "F")] {
            let p = CorePad {
                layers: vec![ir_layer.to_owned()],
                ..Default::default()
            };
            let out = map_pad_expanded(&p, 0.0, &ps, Scale::mm());
            assert_eq!(out.len(), 2, "layer {ir_layer}");
            assert_eq!(out[0].layers, vec![front], "layer {ir_layer}");
            assert_eq!(out[0].pad_type, "th");
            assert_eq!(out[1].layers, vec![back], "layer {ir_layer}");
            assert_eq!(out[1].pad_type, "smd");
            assert_eq!(out[1].pos, out[0].pos);
        }
    }

    #[test]
    fn smd_pad_keeps_no_drill_fields() {
        let p = CorePad::default();
        let ps = Padstack {
            size: [Nm::new(1_000_000), Nm::new(1_000_000)],
            shape: PadShape::Rect,
            pad_type: PadType::Smd,
            ..Default::default()
        };

        let out = map_pad(&p, 0.0, &ps, Scale::mm());

        assert_eq!(out.pad_type, "smd");
        assert_eq!(out.drillshape, None);
        assert_eq!(out.drillsize, None);
    }
}
