//! Split-out projection helpers: project_zones.
//! `pub(super)` only; `mapper::*` public API is unchanged.

use super::*;

pub(super) fn project_zones(
    core: &BoardIr,
    idx: &HashMap<String, i64>,
    scale: Scale,
) -> FaceLayers<Vec<Zone>> {
    let n = core.layers.copper_count;
    let mut front: Vec<Zone> = Vec::new();
    let mut back: Vec<Zone> = Vec::new();
    for (lname, items) in &core.graphics.zones {
        let i = idx.get(lname).copied();
        let ib = match copper_to_ibom(lname, i, n) {
            Some(x) => x,
            None => continue,
        };
        for z in items {
            if z.svgpath.is_empty() {
                continue;
            }
            // Merge cut-out subpaths into the same svgpath string (SVG evenodd
            // fill subtracts them), matching official exportJson's single-path
            // zone encoding. No separate cutouts field survives the projection.
            let svg_nm = if z.cutouts.is_empty() {
                z.svgpath.clone()
            } else {
                format!("{} {}", z.svgpath, z.cutouts.join(" "))
            };
            let svg = scale.path(&svg_nm);
            // Copper zones merge cut-out subpaths into one svgpath; they MUST
            // be filled with evenodd so the cut-outs actually carve holes.
            // Without this field the frontend falls back to `nonzero` and
            // fills the holes solid (official exportJson always sets evenodd).
            let nz = Zone {
                svgpath: svg,
                fillrule: "evenodd".to_owned(),
                net: crate::model::optional_net(z.net.clone()),
            };
            if ib == "F" {
                front.push(nz);
            } else {
                back.push(nz);
            }
        }
    }
    FaceLayers { front, back }
}
