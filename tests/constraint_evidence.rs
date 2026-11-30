//! x1D/x2C/x12 evidence lands in BoardIR, but never changes the IBOM projection.
//!
//! The primary sample is used because it carries all three object families;
//! the golden IBOM intentionally stays unchanged (these fields are additive
//! and exclusively an IR-level audit layer).

use serde_json::Value;
use silkbom::field_reader::FieldReader;
use silkbom::format::LengthUnit;
use silkbom::ir::{BoardIr, ConstraintEvidence, ConstraintGroup, ConstraintSummary};
use silkbom::mapper;
use silkbom::scanner::ObjectTable;
use std::path::PathBuf;

fn primary_brd() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("data/samples/Allegro/17.2/beaglebone_ai/beaglebone_ai.brd")
}

fn golden_ir() -> BoardIr {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/board_ir_beaglebone_ai.json");
    let text = std::fs::read_to_string(path).expect("read golden BoardIR");
    serde_json::from_str(&text).expect("parse golden BoardIR")
}

#[test]
fn x1d_x2c_evidence_is_parsed_into_board_ir() {
    let brd = primary_brd();
    let table = ObjectTable::build(&brd, &|| false).expect("object table");
    let reader = FieldReader::new(&table, &brd, LengthUnit::Nm).expect("field reader");
    let ir = reader.to_board_ir(&|| false).expect("BoardIR");
    let evidence = ir.constraints.as_ref().expect("constraint evidence");

    let x1d_count = table.counts.get(&0x1D).copied().unwrap_or(0);
    let x2c_count = table.counts.get(&0x2C).copied().unwrap_or(0);
    assert!(
        x1d_count > 0 && x2c_count > 0,
        "sample must carry both families"
    );
    assert_eq!(evidence.summary.x1d_count, x1d_count);
    assert_eq!(evidence.summary.x2c_count, x2c_count);
    assert_eq!(evidence.x1d.len(), x1d_count);
    assert_eq!(evidence.x2c.len(), x2c_count);

    let ascii: Vec<&String> = evidence
        .x1d
        .iter()
        .flat_map(|t| t.blocks_256.iter())
        .flat_map(|b| b.ascii.iter())
        .collect();
    assert!(ascii.iter().any(|s| s.contains("VIA")), "via rule names");
    assert!(
        ascii.iter().filter(|s| s.len() >= 4).count() >= 3,
        "multiple readable x1D names"
    );
    let names: Vec<&String> = evidence
        .x2c
        .iter()
        .filter_map(|g| g.name.as_ref())
        .collect();
    assert!(!names.is_empty(), "named x2C groups");
    assert!(
        evidence.summary.x2c_named_count == names.len(),
        "name count must match grouped evidence"
    );
    assert!(
        evidence.x2c.iter().any(|g| !g.members.is_empty()),
        "x37/x3C member tables"
    );

    let warning = ir
        .diagnostics
        .iter()
        .find(|d| d.code == "W-CONSTRAINT-UNMODELED")
        .expect("warning retained");
    assert!(warning.message.contains("BoardIR.constraints"));
    assert!(!warning.message.contains("already supply zone cut-out"));
}

#[test]
fn constraint_evidence_survives_serialization_roundtrip() {
    let brd = primary_brd();
    let table = ObjectTable::build(&brd, &|| false).expect("object table");
    let reader = FieldReader::new(&table, &brd, LengthUnit::Nm).expect("field reader");
    let ir = reader.to_board_ir(&|| false).expect("BoardIR");
    // Compare the entire evidence layer, not just the group count: a field
    // regression inside a group would keep the count unchanged and pass.
    let before = serde_json::to_value(ir.constraints.as_ref().expect("evidence"))
        .expect("serialize evidence");
    let json = serde_json::to_string(&ir).expect("serialize IR");
    let back: BoardIr = serde_json::from_str(&json).expect("deserialize IR");
    let after =
        serde_json::to_value(back.constraints.expect("evidence")).expect("serialize evidence");
    assert_eq!(after, before);
}

#[test]
fn ibom_projection_ignores_constraint_evidence() {
    let base = golden_ir();
    let before: Value =
        serde_json::to_value(mapper::convert(&base, silkbom::format::TargetUnit::Mm))
            .expect("base IBOM");

    let mut with_evidence = base;
    with_evidence.constraints = Some(ConstraintEvidence {
        summary: ConstraintSummary {
            x1d_count: 1,
            x2c_count: 1,
            ..Default::default()
        },
        x1d: Vec::new(),
        x2c: vec![ConstraintGroup {
            key: 42,
            name: Some("CR_TEST".to_owned()),
            ..Default::default()
        }],
    });
    let after: Value = serde_json::to_value(mapper::convert(
        &with_evidence,
        silkbom::format::TargetUnit::Mm,
    ))
    .expect("IBOM");
    assert_eq!(before, after, "constraints are IR-only evidence");
}

#[test]
fn x12_pin_map_is_parsed_and_never_projected() {
    let brd = primary_brd();
    let table = ObjectTable::build(&brd, &|| false).expect("object table");
    let reader = FieldReader::new(&table, &brd, LengthUnit::Nm).expect("field reader");
    let ir = reader.to_board_ir(&|| false).expect("BoardIR");
    let evidence = ir.pin_map.as_ref().expect("pin_map evidence");
    assert_eq!(
        evidence.summary.x12_count,
        table.counts.get(&0x12).copied().unwrap_or(0)
    );
    assert_eq!(evidence.links.len(), evidence.summary.x12_count);
    assert!(evidence.summary.x11_named_count > 0, "x11 pin names");
    assert!(evidence.summary.x0d_pad_number_count > 0, "x0D pad numbers");
    assert!(
        evidence
            .links
            .iter()
            .all(|l| l.parent_type == Some(0x10) || l.parent_type == Some(0x12)),
        "ptr1 must be x10 root or x12 next link"
    );
    assert!(
        evidence.links.iter().all(|l| l.un0 == 0 && l.un1 == 0),
        "x12 invariant words must stay zero"
    );

    let base = golden_ir();
    let before: Value =
        serde_json::to_value(mapper::convert(&base, silkbom::format::TargetUnit::Mm))
            .expect("base IBOM");
    let mut with_evidence = base;
    with_evidence.pin_map = Some(ir.pin_map.expect("pin_map"));
    let after: Value = serde_json::to_value(mapper::convert(
        &with_evidence,
        silkbom::format::TargetUnit::Mm,
    ))
    .expect("IBOM");
    assert_eq!(before, after, "pin_map is IR-only evidence");
}

#[test]
fn x12_pointer_chain_is_stable_across_v172_and_v174() {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/samples/Allegro");
    for (rel, min_links) in [
        ("17.2/nixie/nixie.brd", 10),
        ("17.4/motor_encoder/motor_encoder.brd", 30),
    ] {
        let brd = base.join(rel);
        let table = ObjectTable::build(&brd, &|| false).expect("object table");
        let reader = FieldReader::new(&table, &brd, LengthUnit::Nm).expect("field reader");
        let ir = reader.to_board_ir(&|| false).expect("BoardIR");
        let map = ir.pin_map.expect("pin_map");
        assert!(
            map.links.len() >= min_links,
            "{rel}: too few x12 links ({})",
            map.links.len()
        );
        assert!(
            map.summary.x11_named_count > 0 && map.summary.x0d_pad_number_count > 0,
            "{rel}: x11/x0D names must resolve"
        );
        assert!(
            map.links.iter().all(|l| l.un0 == 0 && l.un1 == 0),
            "{rel}: x12 invariant words must stay zero"
        );
    }
}
