//! Stage-2 parity: the pure-Rust field reader must reproduce the C++ v2
//! exporter's faithful-core main data (nets/components/footprints/pads/outline)
//! from the raw .brd, with no C++ runtime involved.
//!
//! Numeric leaves use a relative tolerance (cross-language f64 last-bit
//! differences are representational, not logical — same rationale as the
//! mapper golden test). Strings, keys, arrays and structure are strict.

use serde_json::{json, Value};
use silkbom::field_reader::FieldReader;
use silkbom::format::LengthUnit;
use silkbom::ir::BoardIr;
use silkbom::scanner::ObjectTable;
use std::path::{Path, PathBuf};

fn brd() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("data/samples/Allegro/17.2/beaglebone_ai/beaglebone_ai.brd")
}

/// Parse a BRD into BoardIR (the original per-test path).
fn board_ir_from_file(path: &Path) -> BoardIr {
    let table = ObjectTable::build(path, &|| false).expect("build object table");
    let reader = FieldReader::new(&table, path, LengthUnit::Nm).expect("field reader");
    reader.to_board_ir(&|| false).unwrap()
}

/// The main sample's BoardIR.
///
/// `build.sh --verify` already parses this BRD in verify0 and exports the IR
/// via `SILKBOM_TEST_IR`; nextest runs each test in its own process, so without
/// this helper six tests would each re-parse the same 9.9 MB BRD (~400 ms each).
/// Standalone `cargo nextest run` without the env var falls back to a local
/// parse, preserving independent execution. The core parse-vs-golden test
/// below deliberately calls `board_ir_from_file` directly to keep a real
/// parser regression signal in the gate.
fn main_ir() -> BoardIr {
    if let Ok(path) = std::env::var("SILKBOM_TEST_IR") {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(ir) = serde_json::from_str(&text) {
                return ir;
            }
        }
    }
    board_ir_from_file(&brd())
}

fn golden() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/board_ir_beaglebone_ai.json")
}

/// Recursive compare: numbers within rel/abs tolerance, everything else strict.
fn equiv(a: &Value, b: &Value, path: &str, out: &mut Vec<String>) {
    const REL: f64 = 1e-9;
    const ABS: f64 = 1e-7;
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (xf, yf) = (x.as_f64().unwrap_or(0.0), y.as_f64().unwrap_or(0.0));
            if (xf - yf).abs() > ABS && (xf - yf).abs() > REL * xf.abs() {
                out.push(format!("{}: {} vs {}", path, xf, yf));
            }
        }
        (Value::String(x), Value::String(y)) => {
            if x != y {
                out.push(format!("{}: {:?} vs {:?}", path, x, y));
            }
        }
        (Value::Bool(x), Value::Bool(y)) => {
            if x != y {
                out.push(format!("{}: {} vs {}", path, x, y));
            }
        }
        (Value::Null, Value::Null) => {}
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                out.push(format!("{}: array len {} vs {}", path, x.len(), y.len()));
                return;
            }
            for (i, (u, v)) in x.iter().zip(y).enumerate() {
                equiv(u, v, &format!("{}[{}]", path, i), out);
                if out.len() > 30 {
                    return;
                }
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut keys: Vec<&String> = x.keys().collect();
            keys.sort();
            for k in keys {
                if let Some(v) = y.get(k) {
                    equiv(&x[k], v, &format!("{}/{}", path, k), out);
                } else {
                    // Rust slice may omit optional fields that are empty in C++;
                    // tolerate keys present only in golden when value is null/empty.
                    let gv = &x[k];
                    if !gv.is_null()
                        && gv.as_str() != Some("")
                        && gv.as_array().is_none_or(|a| !a.is_empty())
                    {
                        out.push(format!("{}/{} present in rust, missing in golden", path, k));
                    }
                }
                if out.len() > 30 {
                    return;
                }
            }
            for k in y.keys() {
                if !x.contains_key(k) {
                    // tolerate golden-only nullable/empty keys
                    let gv = &y[k];
                    if !gv.is_null()
                        && gv.as_str() != Some("")
                        && gv.as_array().is_none_or(|a| !a.is_empty())
                    {
                        out.push(format!("{}/{} present in golden, missing in rust", path, k));
                    }
                }
            }
        }
        _ => out.push(format!("{}: type mismatch {:?} vs {:?}", path, a, b)),
    }
}

/// Keep only `type == "text"` items from a graphics group (object-of-arrays),
/// so the silkscreen/fabrication parity can ignore the Rust-only x14 strokes.
fn text_only(v: &Value) -> Value {
    match v {
        Value::Object(o) => {
            let mut out = serde_json::Map::new();
            for (k, val) in o {
                out.insert(k.clone(), text_only(val));
            }
            Value::Object(out)
        }
        Value::Array(a) => Value::Array(
            a.iter()
                .filter(|x| x.get("type").and_then(|t| t.as_str()) == Some("text"))
                .cloned()
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Compare a graphics group object-of-arrays. Reuses `equiv` for structure and
/// numbers, but normalizes `svgpath` strings by parsing their numeric tokens so
/// C++ setprecision(10) vs Rust shortest-round-trip formatting doesn't fail.
fn equiv_graphics(a: &Value, b: &Value, path: &str, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let mut keys: Vec<&String> = x.keys().collect();
            keys.sort();
            for k in &keys {
                if let Some(gv) = y.get(*k) {
                    equiv_graphics(&x[*k], gv, &format!("{}/{}", path, k), out);
                } else {
                    out.push(format!("{}/{} layer missing in golden", path, k));
                }
            }
            for k in y.keys() {
                if !x.contains_key(k) {
                    out.push(format!("{}/{} layer missing in rust", path, k));
                }
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                out.push(format!("{}: array len {} vs {}", path, x.len(), y.len()));
                return;
            }
            // C++ iterates fs.ptrs (unordered_map) => hash order, not reproducible.
            // Bucket purely by string fields (no numeric quantization => no
            // boundary artifacts), then tolerance-match within each bucket.
            use std::collections::HashMap;
            let mut buckets: HashMap<String, Vec<usize>> = HashMap::new();
            for (j, v) in y.iter().enumerate() {
                buckets.entry(string_sig(v)).or_default().push(j);
            }
            for (i, u) in x.iter().enumerate() {
                let sig = string_sig(u);
                let mut found = false;
                if let Some(cands) = buckets.get_mut(&sig) {
                    if let Some(pos) = cands.iter().position(|&j| items_equal(u, &y[j])) {
                        cands.remove(pos);
                        found = true;
                    }
                }
                if !found {
                    out.push(format!(
                        "{}[{}]: no golden match ({})",
                        path,
                        i,
                        summarize(u)
                    ));
                    if out.len() > 30 {
                        return;
                    }
                }
            }
        }
        _ => equiv(a, b, path, out),
    }
}

fn equiv_item(a: &Value, b: &Value, path: &str, out: &mut Vec<String>) {
    if let (Value::String(sa), Value::String(sb)) = (a, b) {
        // raw string compare (text/simple fields)
        if sa != sb {
            out.push(format!("{}: {:?} vs {:?}", path, sa, sb));
        }
        return;
    }
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let mut keys: Vec<&String> = x.keys().collect();
            keys.sort();
            for k in &keys {
                let va = &x[*k];
                if let Some(vb) = y.get(*k) {
                    if *k == "svgpath" {
                        // parse all numeric tokens and compare with tolerance
                        let na = parse_nums(va.as_str().unwrap_or(""));
                        let nb = parse_nums(vb.as_str().unwrap_or(""));
                        if na.len() != nb.len() {
                            out.push(format!(
                                "{}/svgpath token count {} vs {}",
                                path,
                                na.len(),
                                nb.len()
                            ));
                        } else {
                            for (i, (p, q)) in na.iter().zip(&nb).enumerate() {
                                if (p - q).abs() > 1e-4 {
                                    out.push(format!("{}/svgpath[{}]: {} vs {}", path, i, p, q));
                                }
                            }
                        }
                    } else {
                        equiv_item(va, vb, &format!("{}/{}", path, k), out);
                    }
                } else {
                    out.push(format!("{}/{} missing in golden", path, k));
                }
                if out.len() > 30 {
                    return;
                }
            }
            for k in y.keys() {
                if !x.contains_key(k) {
                    let vb = &y[k];
                    if vb.is_string() || vb.is_array() || !vb.is_null() {
                        out.push(format!("{}/{} missing in rust", path, k));
                    }
                }
            }
        }
        _ => equiv(a, b, path, out),
    }
}

/// Signature from STRING fields only (numbers/`svgpath` omitted). No numeric
/// quantization means no boundary artifacts; string groups shrink each bucket.
fn string_sig(v: &Value) -> String {
    match v {
        Value::String(s) => format!("S{}", s),
        Value::Bool(b) => format!("B{}", b),
        Value::Null => "Z".to_owned(),
        Value::Array(a) => {
            let mut parts: Vec<String> = a
                .iter()
                .filter_map(|x| match x {
                    Value::String(_) | Value::Bool(_) | Value::Null => Some(string_sig(x)),
                    _ => None,
                })
                .collect();
            parts.sort();
            format!("[{}]", parts.join(","))
        }
        Value::Object(o) => {
            let mut parts: Vec<String> = o
                .iter()
                .filter(|(_, val)| matches!(val, Value::String(_) | Value::Bool(_) | Value::Null))
                .map(|(k, val)| format!("{}={}", k, string_sig(val)))
                .collect();
            parts.sort();
            format!("{{{}}}", parts.join(","))
        }
        Value::Number(_) => String::new(),
    }
}

/// Tolerance-aware equality for multiset matching of graphics items.
fn items_equal(a: &Value, b: &Value) -> bool {
    let mut diffs = Vec::new();
    equiv_item(a, b, "", &mut diffs);
    diffs.is_empty()
}

fn summarize(v: &Value) -> String {
    let s = v.to_string();
    s.chars().take(120).collect()
}

fn parse_nums(s: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() || c == '-' || c == '.' {
            cur.push(c);
        } else if !cur.is_empty() {
            if let Ok(v) = cur.parse::<f64>() {
                out.push(v);
            }
            cur.clear();
        }
    }
    if !cur.is_empty() {
        if let Ok(v) = cur.parse::<f64>() {
            out.push(v);
        }
    }
    out
}

#[test]
fn rust_field_reader_matches_cpp_main_data() {
    let table = ObjectTable::build(&brd(), &|| false).expect("build object table");
    let reader = FieldReader::new(&table, &brd(), LengthUnit::Nm).expect("field reader");
    let actual = reader.to_board_ir(&|| false).unwrap();
    let actual: Value = serde_json::to_value(&actual).expect("serialize BoardIR");
    let expected: Value =
        serde_json::from_str(&std::fs::read_to_string(golden()).expect("read golden"))
            .expect("parse golden");

    // Compare every faithful-core section, including graphics.
    let mut diffs = Vec::new();
    for key in ["nets", "components", "footprints"] {
        equiv(&actual[key], &expected[key], key, &mut diffs);
    }
    equiv(
        &actual["outline"]["segments"],
        &expected["outline"]["segments"],
        "outline.segments",
        &mut diffs,
    );
    equiv(
        &actual["board"]["outline_bbox"],
        &expected["board"]["outline_bbox"],
        "board.outline_bbox",
        &mut diffs,
    );

    // graphics: compare all nested numerically. svgpath strings carry embedded
    // numbers formatted by C++ setprecision(10); compare them separately with
    // numeric parsing tolerance to avoid representation-only failures.
    for g in ["tracks", "zones"] {
        equiv_graphics(
            &actual["graphics"][g],
            &expected["graphics"][g],
            &format!("graphics.{}", g),
            &mut diffs,
        );
    }
    // silkscreen/fabrication: text (x30) and strokes (x14) are compared
    // separately — text against golden, strokes by the dedicated x14 test —
    // because their byte/order sensitivity differs. Filter both sides to text
    // so the Rust-only stroke extension never perturbs the text parity.
    for g in ["silkscreen", "fabrication"] {
        let actual_text = text_only(&actual["graphics"][g]);
        let expected_text = text_only(&expected["graphics"][g]);
        equiv_graphics(
            &actual_text,
            &expected_text,
            &format!("graphics.{}", g),
            &mut diffs,
        );
    }

    assert!(
        diffs.is_empty(),
        "Rust faithful-core divergence:\n{}",
        diffs.join("\n")
    );
}

/// The board's footprint boundary is real BRD geometry, not an optional
/// side-channel: class 9 / 251|250 x28 shapes must populate `bbox`, and the
/// provenance must separate those from the pad-envelope footprints.
#[test]
fn footprint_bbox_uses_place_bound_from_brd() {
    use silkbom::model::BboxSource;
    let ir = main_ir();
    let mut from_bound = 0;
    let mut from_pads = 0;
    let mut from_symbols = 0;
    for fp in &ir.footprints {
        match fp.bbox_source {
            BboxSource::PlaceBound => from_bound += 1,
            BboxSource::PadEnvelope => from_pads += 1,
            BboxSource::SymbolBounds => from_symbols += 1,
        }
        assert!(
            fp.bbox.min[0] <= fp.bbox.max[0],
            "{} min>max",
            fp.component_ref
        );
        assert!(
            fp.bbox.min[1] <= fp.bbox.max[1],
            "{} min>max",
            fp.component_ref
        );
    }
    // 636 real footprints + 3 board-only mounting holes, all with a real
    // x28 PLACE_BOUND shape in the BRD (verified in the regenerated golden).
    assert_eq!(from_bound, 639, "PLACE_BOUND footprints on primary sample");
    assert!(
        from_pads > 0,
        "pad-only footprints must be labelled honestly"
    );
    assert_eq!(
        from_symbols, 0,
        "SymbolBounds fallback is not triggered by any available 17.2 sample"
    );
    let j91 = ir
        .footprints
        .iter()
        .find(|f| f.component_ref == "J91")
        .expect("J91");
    assert_eq!(j91.bbox_source, BboxSource::PlaceBound);
    assert!(j91.bbox.max[0].to_mm() - j91.bbox.min[0].to_mm() > 6.0);
}

/// The main sample carries both plated through-hole pads and bare NPTH holes.
/// The V17x x1C FLAG_PLATED bit must separate them; that distinction is the
/// only BRD evidence behind DIP-vs-SMT mount classification. No refdes,
/// footprint name or sample id is used — the sample is evidence only.
#[test]
fn main_sample_has_both_plated_and_unplated_through_holes() {
    let ir = main_ir();
    let th: Vec<&silkbom::model::Padstack> = ir
        .padstacks
        .iter()
        .filter(|ps| ps.pad_type == silkbom::model::PadType::Th)
        .collect();
    assert!(!th.is_empty(), "sample must have through-hole padstacks");
    let plated: Vec<&str> = th
        .iter()
        .filter(|ps| ps.plated)
        .map(|ps| ps.id.as_str())
        .collect();
    let unplated: Vec<&str> = th
        .iter()
        .filter(|ps| !ps.plated)
        .map(|ps| ps.id.as_str())
        .collect();
    assert!(!plated.is_empty(), "sample must have plated TH padstacks");
    assert!(
        !unplated.is_empty(),
        "sample must have unplated TH (NPTH) padstacks"
    );
    println!("plated TH padstacks: {plated:?}\nunplated TH padstacks: {unplated:?}");
}

#[test]
fn rust_field_reader_counts() {
    let ir = main_ir();
    assert_eq!(ir.nets.len(), 946);
    // 716 real components + 3 board-only instances (mounting holes with no
    // BRD refdes). The latter are synthesized as MH_<x2d key> so their pads
    // reach IBOM; official exportJson omits them but the faithful IR keeps
    // them (see board_only_holes.rs). C++ parity snapshot regenerated with
    // the same 3 additions.
    assert_eq!(ir.components.len(), 719);
    assert_eq!(ir.footprints.len(), 719);
    let pads: usize = ir.footprints.iter().map(|f| f.pads.len()).sum();
    assert_eq!(pads, 3140);
    assert_eq!(ir.outline.segments.len(), 8);
}

/// The x14 graphics-path sweep emits silkscreen/fabrication *strokes* (lines
/// and arcs) and the x28 PACKAGE GEOMETRY sweep emits *polygons* (filled silk
/// regions), on top of the x30 text. Lock the beaglebone_ai population so a
/// regression in the chain walk, the x2B template filter, or the class-dependent
/// subclass mapping is caught.
///
/// Counts are rebaselined from the primary sample's golden IR: silk non-text
/// items are 1648 F + 2961 B, plus 3 F / 1 B silk polygons. Place bound is
/// deliberately excluded — it is a courtyard, not silk. Fabrication non-text
/// items are 414 F + 416 B.
#[test]
fn x14_silkscreen_strokes_are_emitted() {
    use silkbom::ir::GraphicItem;
    let ir = main_ir();
    let count = |g: &silkbom::ir::LayerGroups, name: &str| -> usize {
        g.groups
            .get(name)
            .map(|v| {
                v.iter()
                    .filter(|i| !matches!(i, GraphicItem::Text(_)))
                    .count()
            })
            .unwrap_or(0)
    };
    let polys = |g: &silkbom::ir::LayerGroups, name: &str| -> usize {
        g.groups
            .get(name)
            .map(|v| {
                v.iter()
                    .filter(|i| matches!(i, GraphicItem::Polygon { .. }))
                    .count()
            })
            .unwrap_or(0)
    };
    let circles = |g: &silkbom::ir::LayerGroups, name: &str| -> usize {
        g.groups
            .get(name)
            .map(|v| {
                v.iter()
                    .filter(|i| matches!(i, GraphicItem::Circle { .. }))
                    .count()
            })
            .unwrap_or(0)
    };
    let arcs = |g: &silkbom::ir::LayerGroups, name: &str| -> usize {
        g.groups
            .get(name)
            .map(|v| {
                v.iter()
                    .filter(|i| matches!(i, GraphicItem::Svgpath { .. }))
                    .count()
            })
            .unwrap_or(0)
    };
    assert_eq!(count(&ir.graphics.silkscreen, "F.Silkscreen"), 1648);
    assert_eq!(count(&ir.graphics.silkscreen, "B.Silkscreen"), 2961);
    assert_eq!(count(&ir.graphics.fabrication, "F.Fabrication"), 414);
    assert_eq!(count(&ir.graphics.fabrication, "B.Fabrication"), 416);
    // The filled silkscreen polygons are a distinct population from the line
    // strokes; footprint-library templates filtered by ptr1 are excluded.
    assert_eq!(polys(&ir.graphics.silkscreen, "F.Silkscreen"), 3);
    assert_eq!(polys(&ir.graphics.silkscreen, "B.Silkscreen"), 1);
    // Full 360° rings (start==end x01 arcs) are emitted as `circle`, while arc
    // segments stay as svgpath. On beaglebone_ai all F silk arcs are svgpaths.
    assert_eq!(circles(&ir.graphics.silkscreen, "F.Silkscreen"), 0);
    assert_eq!(arcs(&ir.graphics.silkscreen, "F.Silkscreen"), 304);
}

/// Copper pours are ETCH (class 6) x28 shapes only. BOUNDARY (0x15), ROUTE/
/// VIA_KEEPOUT (0x0F/0x13) x28 share low layer bytes but are not fill regions
/// and must not be painted as net-less zones. Also, a BOUNDARY shape's group
/// references the pour it bounds — it must NOT mark that pour as a cut-out
/// (GND and rail pours vanished this way before the fix), and an ETCH shape
/// whose ptr1 -> x2B is a footprint-library template (not placed copper) must
/// be skipped like the silk sweeps. Lock F.Cu == 84 / B.Cu == 66 (both match
/// official exportJson), GND == 28 on B.Cu, and zero net-less ghost zones.
#[test]
fn zones_are_etch_only_with_resolved_nets() {
    let ir = main_ir();
    for (lname, expected) in [("F.Cu", 84usize), ("B.Cu", 66)] {
        let layer = ir.graphics.zones.get(lname).expect("copper layer zones");
        assert_eq!(
            layer.len(),
            expected,
            "{lname} pours must match official exportJson ({expected})"
        );
        let ghost = layer.iter().filter(|z| z.net.is_none()).count();
        assert_eq!(ghost, 0, "{lname}: no net-less ghost pours allowed");
    }
    let bc = ir.graphics.zones.get("B.Cu").expect("B.Cu zones");
    let gnd = bc
        .iter()
        .filter(|z| z.net.as_deref() == Some("GND"))
        .count();
    assert_eq!(gnd, 28, "GND pours must survive the cut-out filter");
}

/// 0x34 KEEPOUT blocks are the *holes* (voids) of a copper pour — KiCad
/// `shapeToPolySet` walks each x28 shape's `m_FirstKeepoutPtr` chain and adds
/// every keepout's segment chain as a polygon hole (thermal-relief spokes, pad
/// and via clearances). Missing them paints the pour solid where the board has
/// clearance. The primary sample carries 8233 keepout contours; every one must
/// land as a zone cut-out (subtracted by evenodd fill).
#[test]
fn keepout_holes_become_zone_cutouts() {
    let ir = main_ir();
    let total: usize = ir
        .graphics
        .zones
        .values()
        .flat_map(|zs| zs.iter())
        .map(|z| z.cutouts.len())
        .sum();
    assert_eq!(total, 8233, "all ETCH 0x34 keepouts must become pour holes");
    // The holes must be real closed contours (they end with `Z`), not empty.
    let any_hole = ir
        .graphics
        .zones
        .values()
        .flat_map(|zs| zs.iter())
        .flat_map(|z| z.cutouts.iter())
        .next()
        .expect("at least one pour hole");
    assert!(
        any_hole.trim_end().ends_with('Z'),
        "pour hole must be a closed contour: {any_hole}"
    );
}

/// A board whose outline is a plain rectangle stores it as a 0x24 RECT
/// (BOARD_GEOMETRY / BGEOM_OUTLINE) rather than an x28 segment chain. nixie.brd
/// is exactly this: before the RECT sweep its outline was empty (source
/// "unknown", 0 segments). The rectangle must surface as four closed edges.
#[test]
fn rect_board_geometry_produces_outline() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/samples/Allegro/17.2/nixie/nixie.brd");
    let table = ObjectTable::build(&path, &|| false).expect("build object table");
    let reader = FieldReader::new(&table, &path, LengthUnit::Nm).expect("field reader");
    let ir = reader.to_board_ir(&|| false).unwrap();
    assert_eq!(ir.outline.source, "exact");
    assert_eq!(ir.outline.segments.len(), 4, "rectangle outline = 4 edges");
    assert!(
        ir.outline
            .segments
            .iter()
            .all(|s| matches!(s, silkbom::ir::OutlineSegment::Segment { .. })),
        "RECT outline edges are all straight: {:?}",
        ir.outline.segments
    );
    let (min, max) = (ir.board.outline_bbox.min, ir.board.outline_bbox.max);
    let width = (max[0].to_mm() - min[0].to_mm()).abs();
    let height = (max[1].to_mm() - min[1].to_mm()).abs();
    assert!(
        width > 10.0 && height > 10.0,
        "degenerate RECT outline bbox: {:?}",
        (min, max)
    );
}

/// V172 `BGEOM_OUTLINE` may use either 0xEA or 0xFD. BeagleBone AI64 only
/// carries 0xFD; the old 234-only check emitted an empty outline there.
#[test]
fn board_geometry_fd_subclass_produces_outline() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
        "data/samples/Allegro/17.2/beaglebone_ai64_revb1_220602/beaglebone_ai64_revb1_220602.brd",
    );
    let table = ObjectTable::build(&path, &|| false).expect("build object table");
    let reader = FieldReader::new(&table, &path, LengthUnit::Nm).expect("field reader");
    let ir = reader.to_board_ir(&|| false).unwrap();
    let n_segments = ir.outline.segments.len();
    assert!(
        n_segments >= 4,
        "0xFD BOARD_GEOMETRY outline must keep its segment chain, got {}",
        n_segments
    );
    let has_arc = ir
        .outline
        .segments
        .iter()
        .any(|s| matches!(s, silkbom::ir::OutlineSegment::Arc { .. }));
    assert!(has_arc, "0xFD outline must retain x01 arcs");
    let has_segment = ir
        .outline
        .segments
        .iter()
        .any(|s| matches!(s, silkbom::ir::OutlineSegment::Segment { .. }));
    assert!(has_segment, "0xFD outline must retain lines");
    let (min, max) = (ir.board.outline_bbox.min, ir.board.outline_bbox.max);
    let width = (max[0].to_mm() - min[0].to_mm()).abs();
    let height = (max[1].to_mm() - min[1].to_mm()).abs();
    assert!(
        width > 10.0 && height > 10.0,
        "degenerate outline bbox: {:?}",
        (min, max)
    );

    // Projection closure: every structural segment reaches IBOM `edges`,
    // and each arc is rendered as an SVG path (IBOM's native edge-arc form).
    let core = ir;
    let out = serde_json::to_value(silkbom::mapper::convert(
        &core,
        silkbom::format::TargetUnit::Mm,
    ))
    .expect("serialize IbomDoc");
    let edges = out["pcbdata"]["edges"].as_array().expect("IBOM edges");
    assert_eq!(edges.len(), n_segments, "outline segments must all project");
    assert!(
        edges.iter().any(|e| e["type"] == json!("arc")
            && e["svgpath"].as_str().is_some_and(|p| p.contains(" A "))),
        "structural x01 arc must project to a renderable SVG path: {edges:?}"
    );
}

/// fmc_tlu_v1f_30 carries both BGEOM_OUTLINE (0xEA) and BGEOM_DESIGN_OUTLINE
/// (0xFD) contours. KiCad sends both to Edge.Cuts; the old "largest area"
/// picker kept only one. Both chains must survive (no area heuristic).
#[test]
fn multiple_board_geometry_outlines_are_all_kept() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("data/samples/Allegro/17.2/fmc_tlu_v1f/fmc_tlu_v1f_30.brd");
    let table = ObjectTable::build(&path, &|| false).expect("build object table");
    let reader = FieldReader::new(&table, &path, LengthUnit::Nm).expect("field reader");
    let ir = reader.to_board_ir(&|| false).unwrap();
    let segments = &ir.outline.segments;
    assert!(
        segments.len() >= 8,
        "both structurally declared outlines must be kept, got {}",
        segments.len()
    );
}
