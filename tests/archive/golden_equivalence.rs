//! Golden equivalence: Rust mapper output must match the Python mapper
//! (src/mapper/mapper.py) byte-for-semantics on the am3352 BoardIR fixture.

use std::{fs, path::PathBuf};

use serde_json::Value;
use silkbom::{ir::BoardIr, mapper};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name)
}

fn load_ir() -> BoardIr {
    let text = fs::read_to_string(fixture("board_ir_am3352.json")).expect("read golden IR");
    serde_json::from_str(&text).expect("parse golden IR")
}

#[test]
fn golden_am3352_matches_python_mapper() {
    let ir = load_ir();
    let actual = mapper::convert(&ir);

    let text = fs::read_to_string(fixture("ibom_am3352.json")).expect("read golden IBOM");
    let expected: Value = serde_json::from_str(&text).expect("parse golden IBOM");

    assert_eq!(
        actual, expected,
        "Rust mapper diverged from Python mapper on the am3352 golden fixture"
    );
}

#[test]
fn golden_am3352_key_invariants() {
    let out = mapper::convert(&load_ir());

    assert_eq!(out["spec_version"], 1);
    let comps = out["components"].as_array().expect("components array");
    let fps = out["pcbdata"]["footprints"]
        .as_array()
        .expect("footprints array");
    assert_eq!(comps.len(), 427);
    assert_eq!(fps.len(), comps.len(), "index alignment must hold");
    // 533 nets in IR, 368 carry a non-empty name after mapping.
    assert_eq!(out["pcbdata"]["nets"].as_array().unwrap().len(), 368);

    // Conditionally-required IBOM contract keys are always emitted.
    let pcb = &out["pcbdata"];
    for key in ["tracks", "zones"] {
        assert!(pcb[key]["F"].is_array() && pcb[key]["B"].is_array());
    }
    assert_eq!(pcb["edges_bbox"]["minx"], 0.7686);

    // Spot-check real component data survived the port.
    let c181 = comps
        .iter()
        .find(|c| c["ref"] == "C181")
        .expect("C181 present");
    assert_eq!(c181["layer"], "F");
    assert_eq!(c181["footprint"], "RC1210_XR");
}
