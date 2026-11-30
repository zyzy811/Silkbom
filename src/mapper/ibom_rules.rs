//! Projection rules dictated by the **IBOM genericjson output contract**.
//!
//! The module sits under `mapper` because there is exactly one caller: the
//! faithful-core `mapper::convert`. It holds the rules that couple to the
//! IBOM target format itself -- scalar mappings (layer label -> F/B face) and
//! the component/footprint index-alignment contract -- so they can be tested
//! independently of geometry. It is named for what it *is* (output-contract
//! rules), not for a retired v1/v2 code split.
//!
//! Caller-side corrections -- octagon shape, `diameter == 0` drill fallback,
//! and the Y-flip `abs()` -- stay in `mapper/mod.rs`. Do not "unify" those here:
//! they are deliberate corrections relative to the frozen oracle and changing
//! them would break the golden.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::format::Nm;
use crate::ibom::{Component, Footprint as IbomFootprint};
use crate::model::{Component as CoreComponent, Footprint};

/// Canonical projection face for every layer label allowed in BoardIR v2.
///
/// BoardIR keeps the raw Allegro/KiCad-style names for provenance, but the
/// IBOM projection only has F/B faces. The old code had two independent
/// string maps and silently sent every unknown label to F; this enum is the
/// single seam. It is a closed schema vocabulary, not a per-board filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProjectionLayer {
    Front,
    Back,
    Inner,
}

/// Resolve one BoardIR layer label. Unknown labels are errors, never F.
pub(crate) fn projection_layer(name: &str) -> Result<ProjectionLayer, String> {
    match name {
        "F" | "Front" | "F.Cu" | "F.Silkscreen" | "F.Fabrication" => Ok(ProjectionLayer::Front),
        "B" | "Back" | "B.Cu" | "B.Silkscreen" | "B.Fabrication" => Ok(ProjectionLayer::Back),
        "Inner" => Ok(ProjectionLayer::Inner),
        name if name.starts_with("In") && name.ends_with(".Cu") => Ok(ProjectionLayer::Inner),
        name => Err(format!("unsupported BoardIR projection layer '{}'", name)),
    }
}

/// F/B side letter for layer labels that carry placed items.
///
/// Inner copper is valid in BoardIR (tracks/zones/vias may live there and are
/// simply dropped from the F/B projection), but a component, footprint or pad
/// cannot be placed on inner copper. Validation rejects that case before
/// `convert`; this checked seam is shared by validation and the invariant
/// assert below so the two paths cannot drift.
pub(crate) fn face_letter_checked(name: &str, what: &str) -> Result<&'static str, String> {
    match projection_layer(name)? {
        ProjectionLayer::Front => Ok("F"),
        ProjectionLayer::Back => Ok("B"),
        ProjectionLayer::Inner => Err(format!("{what} layer cannot be an inner copper layer")),
    }
}

/// F/B side letter after validation. Panic here means a caller bypassed
/// `validate_projection_layers` — an internal invariant violation, not an
/// input error.
pub(crate) fn face_letter(name: &str, what: &str) -> &'static str {
    face_letter_checked(name, what).expect("validated BoardIR layer")
}

/// Map one component to its IBOM entry; non-VALUE properties become extra_fields.
pub(crate) fn map_component(c: &CoreComponent) -> Component {
    let mut extra = std::collections::BTreeMap::new();
    for prop in &c.properties {
        if !prop.key.is_empty() && prop.key != "VALUE" {
            extra.insert(prop.key.clone(), prop.value.clone());
        }
    }
    if let Some(upn) = &c.user_part_number {
        if !upn.is_empty() {
            extra.insert("MPN".to_owned(), Value::from(upn.as_str()));
        }
    }
    let extra_fields = if extra.is_empty() { None } else { Some(extra) };
    Component {
        refdes: c.refdes.clone(),
        val: c.value.as_deref().unwrap_or("").to_owned(),
        footprint: String::new(), // filled from the matched footprint below
        layer: face_letter(&c.layer, "component").to_owned(),
        extra_fields,
    }
}

/// Align mapped footprints with mapped components by refdes.
///
/// IBOM requires footprints[i] to correspond to components[i]. Missing
/// footprints get a synthesized 2x2 placeholder; footprints with no matching
/// component get an UNKNOWN placeholder component. `map_fp` is supplied by the
/// caller because v1 and v2 intentionally map footprint geometry differently.
pub(crate) fn align_footprints_and_components<F>(
    comps: &[CoreComponent],
    fps: &[Footprint],
    map_fp: F,
) -> (Vec<IbomFootprint>, Vec<Component>)
where
    F: Fn(&Footprint) -> IbomFootprint,
{
    let fp_by_ref: HashMap<&str, &Footprint> =
        fps.iter().map(|f| (f.component_ref.as_str(), f)).collect();

    let mut mapped_fps = Vec::with_capacity(comps.len() + fps.len());
    let mut mapped_comps = Vec::with_capacity(mapped_fps.capacity());
    let mut used: HashSet<&str> = HashSet::new();

    for c in comps {
        let synthesized;
        let fp: &Footprint = match fp_by_ref.get(c.refdes.as_str()) {
            Some(f) => f,
            None => {
                synthesized = Footprint {
                    component_ref: c.refdes.clone(),
                    center: [Nm::ZERO, Nm::ZERO],
                    bbox: crate::model::BboxInput {
                        min: [Nm::ZERO, Nm::ZERO],
                        max: [Nm::new(2_000_000), Nm::new(2_000_000)],
                    },
                    bbox_source: crate::model::BboxSource::SymbolBounds,
                    pads: Vec::new(),
                    layer: c.layer.clone(),
                    ..Default::default()
                };
                &synthesized
            }
        };
        used.insert(c.refdes.as_str());
        mapped_fps.push(map_fp(fp));

        let mut comp = map_component(c);
        comp.footprint = fp.name.clone();
        mapped_comps.push(comp);
    }

    for fp in fps {
        if used.contains(fp.component_ref.as_str()) {
            continue;
        }
        mapped_fps.push(map_fp(fp));
        mapped_comps.push(Component {
            refdes: if fp.component_ref.is_empty() {
                "UNKNOWN".to_owned()
            } else {
                fp.component_ref.clone()
            },
            val: String::new(),
            footprint: fp.name.clone(),
            layer: face_letter(&fp.layer, "footprint").to_owned(),
            extra_fields: None,
        });
    }

    (mapped_fps, mapped_comps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_layer_resolves_core_aliases_without_fallback() {
        assert_eq!(projection_layer("F"), Ok(ProjectionLayer::Front));
        assert_eq!(projection_layer("Front"), Ok(ProjectionLayer::Front));
        assert_eq!(projection_layer("F.Cu"), Ok(ProjectionLayer::Front));
        assert_eq!(projection_layer("F.Silkscreen"), Ok(ProjectionLayer::Front));
        assert_eq!(projection_layer("B"), Ok(ProjectionLayer::Back));
        assert_eq!(projection_layer("Back"), Ok(ProjectionLayer::Back));
        assert_eq!(projection_layer("B.Cu"), Ok(ProjectionLayer::Back));
        assert_eq!(projection_layer("In1.Cu"), Ok(ProjectionLayer::Inner));
        assert!(projection_layer("Mystery.Layer").is_err());
    }

    #[test]
    fn placed_items_reject_inner_copper_but_f_and_b_are_accepted() {
        assert_eq!(face_letter_checked("F.Cu", "component"), Ok("F"));
        assert_eq!(face_letter_checked("B.Cu", "pad"), Ok("B"));
        let err = face_letter_checked("In1.Cu", "footprint").unwrap_err();
        assert!(err.contains("inner copper"), "unexpected error: {err}");
        assert!(err.contains("footprint"), "unexpected error: {err}");
    }
}
