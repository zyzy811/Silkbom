//! Split-out projection helpers: copper_to_ibom, layer_index, project_tracks.
//! `pub(super)` only; `mapper::*` public API is unchanged.

use super::*;

/// Map a core copper layer name to IBOM F/B; inner -> None.
///
/// The layer name is authoritative: it is validated by
/// [`validate_projection_layers`](super::validate_projection_layers) before
/// `convert`, and remains usable even when the index table is empty or
/// inconsistent. Index/n are kept only as a consistency diagnostic — a
/// missing or disagreeing table must never panic or flip front copper to B.
pub(super) fn copper_to_ibom(name: &str, index: Option<i64>, n: i64) -> Option<&'static str> {
    let face = match projection_layer(name) {
        Ok(face) => face,
        Err(error) => {
            log::warn!("skip unsupported layer: {error}");
            return None;
        }
    };
    let by_face = match face {
        ProjectionLayer::Front => Some("F"),
        ProjectionLayer::Back => Some("B"),
        ProjectionLayer::Inner => None,
    };
    if let (Some(ib), Some(i)) = (by_face, index) {
        let by_index = if i == 0 {
            Some("F")
        } else if n > 0 && i == n - 1 {
            Some("B")
        } else {
            None
        };
        if let Some(expected) = by_index {
            if expected != ib {
                log::warn!("layer {name}: index {i}/{n} != face {ib}; keep name-derived face");
            }
        }
    }
    by_face
}

pub(super) fn layer_index(layers: &crate::ir::Layers) -> HashMap<String, i64> {
    layers
        .layers
        .iter()
        .map(|l| (l.name.clone(), l.index))
        .collect()
}

pub(super) fn project_tracks(
    core: &BoardIr,
    idx: &HashMap<String, i64>,
    scale: Scale,
) -> FaceLayers<Vec<Track>> {
    let n = core.layers.copper_count;
    let mut front: Vec<Track> = Vec::new();
    let mut back: Vec<Track> = Vec::new();
    // exportJson has no via array: board vias become zero-length tracks on
    // every face they span. BoardIR keeps the physical hole once; only this
    // projection duplicates it.
    for via in &core.graphics.vias {
        let pos = scale.len2(via.pos);
        let mut nt = Track {
            start: Some(pos),
            end: Some(pos),
            width: scale.len(via.diameter),
            center: None,
            drillsize: via.drill.map(|v| scale.len(v)),
            net: None,
            radius: None,
            startangle: None,
            endangle: None,
        };
        if let Some(net) = &via.net {
            if !net.is_empty() {
                nt.net = Some(net.clone());
            }
        }
        for lname in &via.layers {
            let i = idx.get(lname).copied();
            if let Some(ib) = copper_to_ibom(lname, i, n) {
                if ib == "F" {
                    front.push(nt.clone());
                } else {
                    back.push(nt.clone());
                }
            }
        }
    }
    for (lname, items) in &core.graphics.tracks {
        let i = idx.get(lname).copied();
        let ib = match copper_to_ibom(lname, i, n) {
            Some(x) => x,
            None => continue,
        };
        for t in items {
            let nt = match t {
                crate::ir::Track::Arc {
                    center,
                    radius,
                    startangle,
                    endangle,
                    width,
                    net,
                    ..
                } => Track {
                    center: Some(scale.len2(*center)),
                    startangle: *startangle,
                    endangle: *endangle,
                    radius: Some(scale.len(*radius)),
                    width: scale.len_opt(*width).unwrap_or(0.1 * scale.default_scale),
                    start: None,
                    end: None,
                    net: crate::model::optional_net(net.clone()),
                    drillsize: None,
                },
                crate::ir::Track::Segment {
                    start,
                    end,
                    width,
                    net,
                    ..
                } => Track {
                    start: Some(scale.len2(*start)),
                    end: Some(scale.len2(*end)),
                    width: scale.len_opt(*width).unwrap_or(0.1 * scale.default_scale),
                    center: None,
                    startangle: None,
                    endangle: None,
                    radius: None,
                    net: crate::model::optional_net(net.clone()),
                    drillsize: None,
                },
            };
            if ib == "F" {
                front.push(nt);
            } else {
                back.push(nt);
            }
        }
    }
    FaceLayers { front, back }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_layer_index_uses_name_and_never_misprojects() {
        // An empty/inconsistent layer table must not panic or flip F/B:
        // the validated name remains authoritative (W-X21 class of defect).
        assert_eq!(copper_to_ibom("F.Cu", None, 0), Some("F"));
        assert_eq!(copper_to_ibom("B.Cu", None, 0), Some("B"));
        assert_eq!(copper_to_ibom("In1.Cu", None, 0), None);
    }

    #[test]
    fn disagreeing_index_keeps_name_derived_face() {
        // B.Cu at index 0 used to panic; In1.Cu at 0 used to land on F.
        assert_eq!(copper_to_ibom("B.Cu", Some(0), 0), Some("B"));
        assert_eq!(copper_to_ibom("In1.Cu", Some(0), 0), None);
        assert_eq!(copper_to_ibom("F.Cu", Some(1), 2), Some("F"));
    }
}
