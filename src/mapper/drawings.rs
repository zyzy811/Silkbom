//! Split-out projection helpers: pair_xy, outline_arc_svgpath, project_outline, project_drawings, safe_edges_bbox.
//! `pub(super)` only; `mapper::*` public API is unchanged.

use super::*;

pub(super) fn pair_xy(p: &Option<[Nm; 2]>, scale: Scale) -> Option<(f64, f64)> {
    let [x, y] = p.as_ref()?;
    Some((scale.len(*x), scale.len(*y)))
}

/// Project a structural BoardIR arc (start/end/center/radius from BRD x01)
/// into the SVG path IBOM uses for edge arcs.
///
/// The sweep flag follows the same signed-cross calibration as the official
/// exportJson zone path builder (`cross >= 0 -> 1`) in C++ `brd2ir/main.cpp`.
/// The large-arc flag stays 0 because that is what the calibrated builder
/// emits for these sub/half-turn outline chains; radius is never computed
/// from a bounding box or filtered by coordinate heuristics.
pub(super) fn outline_arc_svgpath(
    start: Option<[Nm; 2]>,
    end: Option<[Nm; 2]>,
    center: Option<[Nm; 2]>,
    radius: Option<Nm>,
    scale: Scale,
) -> Option<String> {
    let (sx, sy) = pair_xy(&start, scale)?;
    let (ex, ey) = pair_xy(&end, scale)?;
    let (cx, cy) = pair_xy(&center, scale)?;
    let r = radius.map(|v| scale.len(v))?;
    if !r.is_finite() || r <= 0.0 {
        return None;
    }
    let cross = (sx - cx) * (ey - cy) - (sy - cy) * (ex - cx);
    let sweep = if cross >= 0.0 { 1 } else { 0 };
    Some(format!(
        "M {} {} A {} {} 0 0 {} {} {}",
        sx, sy, r, r, sweep, ex, ey
    ))
}

pub(super) fn project_outline(outline: &Outline, scale: Scale) -> Vec<Edge> {
    use crate::ir::OutlineSegment;
    let mut edges = Vec::new();
    for seg in &outline.segments {
        match seg {
            OutlineSegment::Segment { start, end, width } => {
                edges.push(Edge::Segment {
                    start: scale.len2(*start),
                    end: scale.len2(*end),
                    width: scale.len_opt(*width).unwrap_or(0.1 * scale.default_scale),
                });
            }
            OutlineSegment::Circle {
                start,
                radius,
                width,
            } => {
                edges.push(Edge::Circle {
                    start: scale.len2(*start),
                    radius: scale.len(*radius),
                    width: scale.len_opt(*width).unwrap_or(0.1 * scale.default_scale),
                });
            }
            OutlineSegment::Arc {
                svgpath,
                start,
                end,
                center,
                radius,
                width,
            } => {
                let path = match svgpath {
                    Some(path) => scale.path(path),
                    None => match outline_arc_svgpath(*start, *end, *center, *radius, scale) {
                        Some(path) => path,
                        None => continue,
                    },
                };
                edges.push(Edge::Arc {
                    width: scale.len_opt(*width).unwrap_or(0.1 * scale.default_scale),
                    svgpath: path,
                });
            }
        }
    }
    edges
}

/// Project silkscreen/fabrication graphics into IBOM's `drawings` structure.
///
/// `include_text` gates whether `Text` graphics reach the projection. Both
/// silkscreen and fabrication keep them: fabrication text is the assembly
/// refdes printed on ASSEMBLY top/bottom, a near-duplicate of the silkscreen
/// refdes offset by a few mm. It used to be dropped to avoid doubled labels;
/// the frontend now has an independent "assembly refs" switch, so the data is
/// projected again and users can hide either set without losing the outlines.
pub(super) fn project_drawings(
    groups: &crate::ir::LayerGroups,
    scale: Scale,
    include_text: bool,
) -> FaceLayers<Vec<Drawing>> {
    use crate::ir::GraphicItem;
    let mut front: Vec<Drawing> = Vec::new();
    let mut back: Vec<Drawing> = Vec::new();
    for (lname, items) in &groups.groups {
        // Group name now carries the real face from the BRD layer table
        // (F.Silkscreen / B.Silkscreen / F.Fabrication / B.Fabrication).
        let is_back = lname.starts_with("B.");
        let bucket = if is_back { &mut back } else { &mut front };
        for it in items {
            match it {
                GraphicItem::Svgpath { svgpath, thickness } => {
                    bucket.push(Drawing::Svgpath {
                        svgpath: scale.path(svgpath),
                        thickness: scale.len_opt(*thickness),
                    });
                }
                GraphicItem::Segment { start, end, width } => {
                    bucket.push(Drawing::Segment {
                        start: scale.len2(*start),
                        end: scale.len2(end.unwrap_or(*start)),
                        width: scale.len_opt(*width).unwrap_or(0.1 * scale.default_scale),
                    });
                }
                GraphicItem::Polygon {
                    svgpath,
                    filled,
                    width,
                } => {
                    bucket.push(Drawing::Polygon {
                        svgpath: scale.path(svgpath),
                        filled: *filled,
                        width: scale.len(*width),
                    });
                }
                GraphicItem::Circle {
                    start,
                    radius,
                    width,
                } => {
                    bucket.push(Drawing::Circle {
                        start: scale.len2(*start),
                        radius: scale.len(*radius),
                        width: scale.len_opt(*width).unwrap_or(0.1 * scale.default_scale),
                    });
                }
                GraphicItem::Text(t) => {
                    // `include_text=false` remains available for callers that
                    // want outlines only; the IBOM mapper keeps assembly refs
                    // so the frontend can toggle them independently.
                    if !include_text {
                        continue;
                    }
                    // C1: emit an IBOM `text` object and let the browser raster
                    // it glyph-by-glyph with pcbdata.font_data (runtime
                    // `ctx.rotate`), instead of pre-baking an `svgpath`.
                    let [x, y] = scale.len2(t.start);
                    // Font metrics are first-class BoardIR fields read from
                    // x30/x36 (no oracle lookup). Only a zero legacy value
                    // falls back to the projection default.
                    let h = if t.height.as_i64() > 0 {
                        scale.len(t.height)
                    } else {
                        SILK_TEXT_HEIGHT_MM * scale.default_scale
                    };
                    let char_width = if t.char_width.as_i64() > 0 {
                        scale.len(t.char_width)
                    } else {
                        h
                    };
                    let thickness = if t.stroke.as_i64() > 0 {
                        scale.len(t.stroke)
                    } else {
                        h * 0.12
                    };
                    // x30 align: 1=left, 2=right, 3=center -> IBOM justify[0]
                    let justify0 = match t.align {
                        1 => -1,
                        2 => 1,
                        _ => 0,
                    };
                    // IBOM flips the back-side canvas; mirror glyphs so labels
                    // read upright like official exportJson.
                    let mirrored = t.reversed || is_back;
                    let attr = if mirrored {
                        vec!["mirrored".to_owned()]
                    } else {
                        Vec::new()
                    };
                    bucket.push(Drawing::Text {
                        pos: [x, y],
                        text: t.text.clone(),
                        height: h,
                        width: char_width,
                        justify: [justify0, 1],
                        thickness,
                        attr,
                        angle: t.rotation_deg,
                        is_ref: 1,
                    });
                }
            }
        }
    }
    FaceLayers { front, back }
}

/// Return an IBOM-safe edges bbox. IBOM's `recalcLayerScale` divides by
/// `(maxx - minx)` / `(maxy - miny)`; a degenerate outline bbox (all zeros —
/// common when the source board has no resolvable Edge.Cuts x28 object)
/// makes that scale explode and leaves the canvas blank.
///
/// The faithful core keeps the original outline_bbox untouched. Only this
/// projection boundary substitutes a fallback derived from real footprint
/// geometry when the outline bbox has no extent. Boards with a valid outline
/// return the exact source values, preserving golden parity.
pub(super) fn safe_edges_bbox(core: &BoardIr, scale: Scale) -> EdgesBbox {
    let min = scale.len2(core.board.outline_bbox.min);
    let max = scale.len2(core.board.outline_bbox.max);
    let [minx, miny] = min;
    let [maxx, maxy] = max;

    if (maxx - minx).abs() > 1e-9 && (maxy - miny).abs() > 1e-9 {
        return EdgesBbox {
            minx,
            miny,
            maxx,
            maxy,
        };
    }

    // Fallback extent from footprint centers + pad positions (absolute board
    // coordinates). Expand by 2% so pad edges are not clipped at the border.
    let mut xs = Vec::with_capacity(core.footprints.len() * 2);
    let mut ys = Vec::with_capacity(core.footprints.len() * 2);
    for fp in &core.footprints {
        let [x, y] = scale.len2(fp.center);
        xs.push(x);
        ys.push(y);
        for pad in &fp.pads {
            let [x, y] = scale.len2(pad.pos);
            xs.push(x);
            ys.push(y);
        }
    }
    if xs.is_empty() || ys.is_empty() {
        // Nothing to derive from: keep the original values rather than invent.
        return EdgesBbox {
            minx,
            miny,
            maxx,
            maxy,
        };
    }
    let (fx0, fx1) = xs
        .iter()
        .copied()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
            (a.min(v), b.max(v))
        });
    let (fy0, fy1) = ys
        .iter()
        .copied()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
            (a.min(v), b.max(v))
        });
    let mx = (fx1 - fx0) * 0.02;
    let my = (fy1 - fy0) * 0.02;
    EdgesBbox {
        minx: fx0 - mx,
        miny: fy0 - my,
        maxx: fx1 + mx,
        maxy: fy1 + my,
    }
}
