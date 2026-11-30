//! Golden equivalence for the faithful-core projection: the Rust mapper
//! must reproduce the golden IBOM produced from the golden BoardIR.
//!
//! Numeric leaves are compared with a tiny relative tolerance (1e-9) because
//! Python's json parser and serde_json can round the same decimal literal to
//! f64 values that differ by 1 ULP. That is a representation artifact, not a
//! semantic divergence — all keys, array sizes, strings and structure are
//! compared exactly.

use std::collections::BTreeMap;
use std::{fs, path::PathBuf};

use serde_json::Value;
use silkbom::format::Nm;
use silkbom::ir::{BoardIr, GraphicItem, GraphicText};
use silkbom::mapper;
use silkbom::model::BboxSource;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name)
}

fn load_core() -> BoardIr {
    let text = fs::read_to_string(fixture("board_ir_beaglebone_ai.json"))
        .expect("read beaglebone_ai golden IR");
    serde_json::from_str(&text).expect("parse beaglebone_ai golden IR")
}

/// Run the strong-typed projection and re-serialize to `Value` for structural
/// assertion. `mapper::convert` returns `IbomDoc`; `to_value` bridges back.
fn convert(core: &BoardIr) -> Value {
    serde_json::to_value(mapper::convert(core, silkbom::format::TargetUnit::Mm))
        .expect("serialize IbomDoc")
}

/// Recursive equivalence: exact for structure/strings, tolerant for numbers.
fn equivalent(a: &Value, b: &Value, path: &str) -> Result<(), String> {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            if x.len() != y.len() {
                return Err(format!(
                    "{} object key count {} vs {}",
                    path,
                    x.len(),
                    y.len()
                ));
            }
            for (k, v) in x {
                let other = y
                    .get(k)
                    .ok_or_else(|| format!("{}/{} missing in golden", path, k))?;
                equivalent(v, other, &format!("{}/{}", path, k))?;
            }
            Ok(())
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                return Err(format!("{} array len {} vs {}", path, x.len(), y.len()));
            }
            for (i, (u, v)) in x.iter().zip(y).enumerate() {
                equivalent(u, v, &format!("{}[{}]", path, i))?;
            }
            Ok(())
        }
        (Value::Number(x), Value::Number(y)) => {
            let a = x.as_f64().unwrap_or(f64::NAN);
            let b = y.as_f64().unwrap_or(f64::NAN);
            if (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0) {
                Ok(())
            } else {
                Err(format!("{} number {} vs {}", path, a, b))
            }
        }
        (x, y) if x == y => Ok(()),
        _ => Err(format!("{} type/value mismatch: {:?} vs {:?}", path, a, b)),
    }
}

/// Golden regression: the IBOM fixture is produced by the Rust mapper from
/// the Rust BoardIR (tests/python/make_golden.py), so this is a **same-source**
/// regression guard. Cross-format correctness is checked by
/// `tests/python/compare_exportjson.py` against official exportJson.
#[test]
fn golden_beaglebone_ai_matches_rust_projection() {
    let core = load_core();
    let actual = convert(&core);
    let text = fs::read_to_string(fixture("ibom_beaglebone_ai.json"))
        .expect("read beaglebone_ai golden IBOM");
    let expected: Value = serde_json::from_str(&text).expect("parse golden IBOM");
    equivalent(&actual, &expected, "")
        .unwrap_or_else(|e| panic!("beaglebone_ai projection diverged from golden: {}", e));
}

/// Projection reads exactly one canonical `footprints[].bbox`. Changing only
/// its provenance label must not move the hot-zone: there is no mapper-level
/// "prefer this field, else fall back" branch to hide a broken boundary.
#[test]
fn footprint_bbox_projection_does_not_branch_on_source() {
    let mut core = load_core();
    let before = convert(&core);
    for fp in &mut core.footprints {
        fp.bbox_source = match fp.bbox_source {
            BboxSource::PlaceBound => BboxSource::PadEnvelope,
            _ => BboxSource::PlaceBound,
        };
    }
    let after = convert(&core);
    assert_eq!(
        before["pcbdata"]["footprints"], after["pcbdata"]["footprints"],
        "bbox_source is provenance only, never a projection switch"
    );
}

#[test]
fn golden_key_invariants() {
    let out = convert(&load_core());
    assert_eq!(out["spec_version"], 1);
    let pcb = &out["pcbdata"];

    assert_eq!(pcb["edges"].as_array().unwrap().len(), 8, "real outline");
    let tracks_f = pcb["tracks"]["F"].as_array().unwrap().len();
    let tracks_b = pcb["tracks"]["B"].as_array().unwrap().len();
    assert!(
        tracks_f > 1000 && tracks_b > 1000,
        "tracks projected to F/B"
    );

    // Downgrade boundary: only F/B keys, inner layers dropped.
    for key in ["tracks", "zones"] {
        let obj = pcb[key].as_object().unwrap();
        assert_eq!(obj.len(), 2, "{} must have only F/B keys", key);
        assert!(obj.contains_key("F") && obj.contains_key("B"));
    }

    // BOM main data intact.
    let comps = out["components"].as_array().unwrap();
    let fps = pcb["footprints"].as_array().unwrap();
    // 716 real components + 3 board-only mounting holes (MH_<x2d key>,
    // synthesized refdes; their pads carry the NPTH geometry into IBOM).
    assert_eq!(comps.len(), 719);
    assert_eq!(fps.len(), comps.len(), "index alignment");
    assert_eq!(pcb["nets"].as_array().unwrap().len(), 946);
    assert_eq!(pcb["metadata"]["title"], "beaglebone_ai");
}

/// IBOM's canvas scaler divides by the edges bbox extent. A source board with
/// no resolvable outline has bbox (0,0)-(0,0); the projection must substitute
/// a footprint-derived extent so the board is not rendered as a blank canvas.
#[test]
fn degenerate_outline_bbox_gets_footprint_fallback() {
    let mut core = load_core();
    core.board.outline_bbox.min = [Nm::ZERO, Nm::ZERO];
    core.board.outline_bbox.max = [Nm::ZERO, Nm::ZERO];

    let out = convert(&core);
    let b = &out["pcbdata"]["edges_bbox"];
    let (minx, miny) = (b["minx"].as_f64().unwrap(), b["miny"].as_f64().unwrap());
    let (maxx, maxy) = (b["maxx"].as_f64().unwrap(), b["maxy"].as_f64().unwrap());
    assert!(
        (maxx - minx).abs() > 1.0 && (maxy - miny).abs() > 1.0,
        "fallback bbox must have real extent, got {b}"
    );
    for fp in &core.footprints {
        assert!(fp.center[0].to_mm() >= minx && fp.center[0].to_mm() <= maxx);
        assert!(fp.center[1].to_mm() >= miny && fp.center[1].to_mm() <= maxy);
    }
}

/// A valid outline bbox must pass through untouched (golden parity).
#[test]
fn valid_outline_bbox_is_unchanged() {
    let core = load_core();
    let out = convert(&core);
    let b = &out["pcbdata"]["edges_bbox"];
    assert!((b["minx"].as_f64().unwrap() - core.board.outline_bbox.min[0].to_mm()).abs() < 1e-3);
    assert!((b["miny"].as_f64().unwrap() - core.board.outline_bbox.min[1].to_mm()).abs() < 1e-3);
    assert!((b["maxx"].as_f64().unwrap() - core.board.outline_bbox.max[0].to_mm()).abs() < 1e-3);
    assert!((b["maxy"].as_f64().unwrap() - core.board.outline_bbox.max[1].to_mm()).abs() < 1e-3);
}

/// Silkscreen text from the core must be projected as an IBOM `text` object
/// (runtime glyph rasterization with pcbdata.font_data), not a pre-baked
/// `svgpath`. Without it, all x30 refdes/value text is silently dropped.
#[test]
fn silkscreen_text_is_projected_as_text_object() {
    let mut core = load_core();
    core.graphics.silkscreen.groups = BTreeMap::from([(
        "F.Silkscreen".to_owned(),
        vec![GraphicItem::Text(GraphicText {
            text: "R1".to_owned(),
            start: [Nm::new(10_000_000), Nm::new(-20_000_000)],
            align: 3,
            ..Default::default()
        })],
    )]);
    let out = convert(&core);
    let f = out["pcbdata"]["drawings"]["silkscreen"]["F"]
        .as_array()
        .unwrap();
    assert_eq!(f.len(), 1, "silk text must project to one drawing");
    let t = &f[0];
    assert_eq!(t["type"], "text", "must be a text object: {t}");
    assert_eq!(t["text"], "R1");
    assert!(t["height"].as_f64().unwrap() > 0.0);
    assert!(t["thickness"].as_f64().unwrap() > 0.0);
    assert_eq!(t["ref"], 1);
    assert_eq!(t["justify"][0], 0);
    assert_eq!(t["justify"][1], 1);
    assert!(t.get("svgpath").is_none());
}

/// A drawn svgpath/segment drawing still passes through unchanged.
#[test]
fn silkscreen_graphic_types_pass_through() {
    let mut core = load_core();
    core.graphics.silkscreen.groups = BTreeMap::from([(
        "F.Silkscreen".to_owned(),
        vec![
            GraphicItem::Svgpath {
                svgpath: "M1000000 2000000L3000000 4000000".to_owned(),
                thickness: None,
            },
            GraphicItem::Segment {
                start: [Nm::new(1_000_000), Nm::new(2_000_000)],
                end: Some([Nm::new(3_000_000), Nm::new(4_000_000)]),
                width: Some(Nm::new(100_000)),
            },
            GraphicItem::Text(GraphicText {
                text: "skip-non-ascii-\u{4e2d}".to_owned(),
                start: [Nm::ZERO, Nm::ZERO],
                align: 3,
                ..Default::default()
            }),
        ],
    )]);
    let out = convert(&core);
    let f = out["pcbdata"]["drawings"]["silkscreen"]["F"]
        .as_array()
        .unwrap();
    assert!(f.len() >= 2, "svgpath + segment must survive");
    assert!(f
        .iter()
        .any(|d| d.get("type").and_then(|v| v.as_str()) == Some("segment")));
}

/// V172 padstack regression: copper figure comes from the fixed PAD slot,
/// and round drill diameter comes from the padstack header. Both were
/// previously chosen by area/x2-x3 heuristics and disagreed with exportJson.
#[test]
fn v172_padstack_uses_structural_slots() {
    let core = load_core();
    let cases = [("J41", Nm::new(1_651_000), Nm::new(1_016_000))];
    for (refdes, pad_size, drill_d) in cases {
        let fp = core
            .footprints
            .iter()
            .find(|f| f.component_ref == refdes)
            .unwrap_or_else(|| panic!("missing {refdes} in golden IR"));
        let padstack = |p: &silkbom::model::Pad| {
            core.padstacks
                .iter()
                .find(|ps| ps.id == p.padstack)
                .unwrap_or_else(|| panic!("pad references missing padstack {}", p.padstack))
        };
        let pad = fp
            .pads
            .iter()
            .find(|p| padstack(p).pad_type == silkbom::model::PadType::Th)
            .unwrap_or_else(|| panic!("{refdes} has no through-hole pad"));
        let ps = padstack(pad);
        assert!(
            (ps.size[0].to_mm() - pad_size.to_mm()).abs() < 1e-3,
            "{refdes} pad size {:?}",
            ps.size
        );
        let d = ps.drill.as_ref().expect("structural drill");
        assert_eq!(d.shape, silkbom::model::DrillShape::Circle);
        assert!((d.diameter.unwrap().to_mm() - drill_d.to_mm()).abs() < 1e-3);
        let sz = d.size.expect("drill envelope");
        assert!((sz[0].to_mm() - drill_d.to_mm()).abs() < 1e-3);
        assert_eq!(sz[1], Nm::ZERO);
    }

    let out = convert(&core);
    let pads = out["pcbdata"]["footprints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["ref"] == "J41")
        .expect("J41 IBOM footprint")["pads"]
        .as_array()
        .unwrap();
    let th = pads
        .iter()
        .find(|p| p["type"] == "th")
        .expect("J41 IBOM through-hole pad");
    assert_eq!(th["drillshape"], "circle");
    let ds = th["drillsize"].as_array().unwrap();
    assert!((ds[0].as_f64().unwrap() - 1.0159999999999998).abs() < 1e-3);
    assert_eq!(ds[1], 0.0);
}
