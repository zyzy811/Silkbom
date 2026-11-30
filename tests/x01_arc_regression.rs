//! Regression: x01 arc center/radius must be read as CadenceDouble (8-byte,
//! word-swapped double), never as a plain i32. Reading only the high word
//! produced ~275000mm centers on boards that carry real x01 arcs
//! (beaglebone_ai64, lay_35104_b), which blew up IBOM canvas scaling and drew
//! garbage geometry.
//!
//! The C++ exporter (dist/BeagleBone_AI64_cpp_v2.json) is the reference
//! for this regression only; it is not the geometry truth. Official Cadence
//! exportJson output is the truth (see docs/TESTING.md truth hierarchy).
//! BoardIR 1.0.0 stores these values as integer nanometres. Arc centers must
//! land inside the board bbox, with radius in the same nm range as track
//! widths/segment lengths.

use serde_json::Value;
use silkbom::field_reader::FieldReader;
use silkbom::format::LengthUnit;
use silkbom::scanner::ObjectTable;
use std::path::PathBuf;

fn brd(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("data/samples/Allegro/17.2/{name}/{name}.brd"))
}

fn arcs(ir: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    if let Some(tracks) = ir["graphics"]["tracks"].as_object() {
        for arr in tracks.values() {
            if let Some(items) = arr.as_array() {
                for t in items {
                    if t.get("center").is_some() {
                        out.push(t.clone());
                    }
                }
            }
        }
    }
    out
}

/// An exploded CadenceDouble lands far outside any real board (boards here
/// span < 250 mm). This 2000 mm bound, expressed in nm, catches the i32-misread
/// regression directly.
const MAX_PLAUSIBLE_NM: f64 = 2_000_000_000.0;

#[test]
fn x01_arc_centers_and_radii_are_board_scale() {
    for name in ["beaglebone_ai64_revb1_220602", "lay_35104_b"] {
        let path = brd(name);
        let table = ObjectTable::build(&path, &|| false).expect("build object table");
        let reader = FieldReader::new(&table, &path, LengthUnit::Nm).expect("field reader");
        let ir = reader.to_board_ir(&|| false).unwrap();
        let ir = serde_json::to_value(&ir).expect("serialize BoardIR");

        let found = arcs(&ir);
        assert!(!found.is_empty(), "{name}: expected x01 arcs in tracks");

        for arc in &found {
            let center = arc["center"].as_array().expect("arc center array");
            let cx = center[0].as_f64().unwrap_or(f64::NAN);
            let cy = center[1].as_f64().unwrap_or(f64::NAN);
            let r = arc["radius"].as_f64().unwrap_or(f64::NAN);
            assert!(
                cx.is_finite() && cx.abs() < MAX_PLAUSIBLE_NM,
                "{name}: arc center x {cx} exploded (CadenceDouble misread)"
            );
            assert!(
                cy.is_finite() && cy.abs() < MAX_PLAUSIBLE_NM,
                "{name}: arc center y {cy} exploded (CadenceDouble misread)"
            );
            assert!(
                r.is_finite() && r > 0.0 && r < MAX_PLAUSIBLE_NM,
                "{name}: arc radius {r} exploded (CadenceDouble misread)"
            );
        }
    }
}

#[test]
fn x01_arc_center_matches_cpp_oracle() {
    // First arc of beaglebone_ai64 B.Cu, per C++ oracle:
    //   center = [-4.732274, -69.335396] mm
    // BoardIR 1.0.0 expresses the same point as integer nm.
    let path = brd("beaglebone_ai64_revb1_220602");
    let table = ObjectTable::build(&path, &|| false).expect("build object table");
    let reader = FieldReader::new(&table, &path, LengthUnit::Nm).expect("field reader");
    let ir = reader.to_board_ir(&|| false).unwrap();
    let ir = serde_json::to_value(&ir).expect("serialize BoardIR");

    let found = arcs(&ir);
    let expected = [-4_732_274_f64, -69_335_396_f64];
    assert!(
        found.iter().any(|arc| {
            let c = arc["center"].as_array().unwrap();
            (c[0].as_f64().unwrap_or(f64::NAN) - expected[0]).abs() < 100.0
                && (c[1].as_f64().unwrap_or(f64::NAN) - expected[1]).abs() < 100.0
        }),
        "no arc center matched C++ oracle {expected:?}; got {:?}",
        found
            .iter()
            .take(5)
            .map(|a| a["center"].clone())
            .collect::<Vec<_>>()
    );
}
