//! IBOM output unit contract: IR stays integer nm; the projection chooses
//! mm or mil via `auto`/explicit, and every length-bearing field follows.

use serde_json::{json, Value};

use silkbom::format::{BoardUnits, OutputUnit, TargetUnit};
use silkbom::ir::{BoardIr, SourceInfo};
use silkbom::mapper;

fn project(ir: &BoardIr, unit: TargetUnit) -> Value {
    serde_json::to_value(mapper::convert(ir, unit)).expect("serialize IbomDoc")
}

fn ir_with_units(units: Option<BoardUnits>) -> BoardIr {
    BoardIr {
        schema_version: "1.0.0".to_owned(),
        source: SourceInfo {
            board_units: units,
            ..Default::default()
        },
        ..Default::default()
    }
}

#[test]
fn output_unit_parse_accepts_auto_mm_mil_and_rejects_others() {
    assert_eq!(OutputUnit::parse("AUTO").unwrap(), OutputUnit::Auto);
    assert_eq!(OutputUnit::parse("mm").unwrap(), OutputUnit::Mm);
    assert_eq!(OutputUnit::parse("mils").unwrap(), OutputUnit::Mil);
    assert!(OutputUnit::parse("nm").is_err());
    assert_eq!(OutputUnit::default(), OutputUnit::Auto);
}

#[test]
fn auto_maps_imperial_boards_to_mil_and_metric_to_mm() {
    assert_eq!(
        OutputUnit::Auto.resolve(Some(BoardUnits::Mils)),
        TargetUnit::Mil
    );
    assert_eq!(
        OutputUnit::Auto.resolve(Some(BoardUnits::Inches)),
        TargetUnit::Mil
    );
    assert_eq!(
        OutputUnit::Auto.resolve(Some(BoardUnits::Millimeters)),
        TargetUnit::Mm
    );
    assert_eq!(
        OutputUnit::Auto.resolve(Some(BoardUnits::Centimeters)),
        TargetUnit::Mm
    );
    assert_eq!(
        OutputUnit::Auto.resolve(Some(BoardUnits::Micrometers)),
        TargetUnit::Mm
    );
    // No provenance -> historical mm domain.
    assert_eq!(OutputUnit::Auto.resolve(None), TargetUnit::Mm);
    // Explicit choices never consult the board.
    assert_eq!(
        OutputUnit::Mm.resolve(Some(BoardUnits::Mils)),
        TargetUnit::Mm
    );
    assert_eq!(
        OutputUnit::Mil.resolve(Some(BoardUnits::Millimeters)),
        TargetUnit::Mil
    );
}

#[test]
fn nm_geometry_scales_into_the_selected_unit() {
    use silkbom::format::Nm;
    use silkbom::ir::{BboxValue, Outline, OutlineSegment};

    let ir = BoardIr {
        board: silkbom::ir::BoardInfo {
            outline_bbox: BboxValue {
                min: [Nm::ZERO, Nm::ZERO],
                max: [Nm::new(2_540_000), Nm::new(1_000_000)],
            },
            ..Default::default()
        },
        outline: Outline {
            segments: vec![OutlineSegment::Segment {
                start: [Nm::ZERO, Nm::ZERO],
                end: [Nm::new(2_540_000), Nm::new(1_000_000)],
                width: Some(Nm::new(100_000)),
            }],
            ..Default::default()
        },
        ..Default::default()
    };
    let mm = project(&ir, TargetUnit::Mm);
    let mil = project(&ir, TargetUnit::Mil);
    assert_eq!(mm["pcbdata"]["edges_bbox"]["maxx"], json!(2.54));
    assert_eq!(mil["pcbdata"]["edges_bbox"]["maxx"], json!(100.0));
    assert_eq!(mm["pcbdata"]["edges"][0]["width"], json!(0.1));
    let width = mil["pcbdata"]["edges"][0]["width"].as_f64().unwrap();
    assert!(
        (width - 100_000.0 / 25_400.0).abs() < 1e-9,
        "width = {width}"
    );
}

#[test]
fn svgpath_numbers_follow_the_selected_unit() {
    use silkbom::format::Nm;
    use silkbom::ir::{Outline, OutlineSegment};

    let ir = BoardIr {
        outline: Outline {
            segments: vec![OutlineSegment::Arc {
                svgpath: Some("M 2540000 0 A 2540000 2540000 0 0 1 0 2540000".to_owned()),
                start: None,
                end: None,
                center: None,
                radius: Some(Nm::new(2_540_000)),
                width: None,
            }],
            ..Default::default()
        },
        ..Default::default()
    };
    let mm = project(&ir, TargetUnit::Mm);
    let mil = project(&ir, TargetUnit::Mil);
    assert_eq!(
        mm["pcbdata"]["edges"][0]["svgpath"],
        json!("M 2.54 0 A 2.54 2.54 0 0 1 0 2.54")
    );
    assert_eq!(
        mil["pcbdata"]["edges"][0]["svgpath"],
        json!("M 100 0 A 100 100 0 0 1 0 100")
    );
}

#[test]
fn board_units_travel_through_serialization_for_auto() {
    let ir = ir_with_units(Some(BoardUnits::Mils));
    let text = serde_json::to_string(&ir).unwrap();
    let back: BoardIr = serde_json::from_str(&text).unwrap();
    assert_eq!(
        OutputUnit::Auto.resolve(back.source.board_units),
        TargetUnit::Mil
    );

    // Older IRs without the additive field still load and fall back to mm.
    let mut legacy = serde_json::to_value(ir_with_units(None)).unwrap();
    legacy["source"]
        .as_object_mut()
        .unwrap()
        .remove("board_units");
    let legacy: BoardIr = serde_json::from_value(legacy).unwrap();
    assert_eq!(legacy.source.board_units, None);
    assert_eq!(
        OutputUnit::Auto.resolve(legacy.source.board_units),
        TargetUnit::Mm
    );
}
