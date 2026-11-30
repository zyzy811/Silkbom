//! Property-based invariants for the projection. Random BoardIR values
//! must always produce a contract-valid IBOM genericjson v1 document.
//! The projection rules live in `mapper::ibom_rules`, so these invariants
//! guard the authoritative path that production actually uses.

use proptest::prelude::*;
use serde_json::Value;
use silkbom::{
    format::Nm,
    ir::BoardIr,
    mapper,
    model::{BboxInput, Component, Drill, Footprint, Net, Pad, Padstack, Property},
};

fn layer_strategy() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("Front".to_owned()),
        Just("Back".to_owned()),
        Just("F".to_owned()),
        Just("B".to_owned()),
        Just("F.Cu".to_owned()),
        Just("B.Cu".to_owned()),
    ]
}

fn pad_strategy() -> impl Strategy<Value = Pad> {
    (
        prop_oneof![
            Just("1".to_owned()),
            Just("2".to_owned()),
            Just(String::new())
        ],
        (-100.0f64..100.0, -100.0f64..100.0),
        -180.0f64..180.0,
        prop::collection::vec(layer_strategy(), 0..3),
        prop_oneof![Just(true), Just(false)],
        prop_oneof![Just("N1".to_owned()), Just(String::new())],
    )
        .prop_map(|(number, pos, rotation_deg, layers, is_pin1, net)| Pad {
            number,
            pos: [Nm::from_f64(pos.0), Nm::from_f64(pos.1)],
            rotation_deg,
            layers,
            is_pin1,
            net,
            // Every generated pad shares the single "ps_default" padstack that
            // board_ir_strategy always injects.
            padstack: "ps_default".to_owned(),
        })
}

fn padstack_strategy() -> impl Strategy<Value = Padstack> {
    use silkbom::model::{DrillShape, PadShape, PadType};
    (
        (0.1f64..10.0, 0.1f64..10.0),
        prop_oneof![
            Just(PadShape::Rect),
            Just(PadShape::Circle),
            Just(PadShape::Oval),
            Just(PadShape::Custom),
        ],
        prop_oneof![Just(PadType::Th), Just(PadType::Smd)],
        prop::option::of((
            0.05f64..5.0,
            prop_oneof![Just(DrillShape::Circle), Just(DrillShape::Oval)],
        )),
        prop::option::of(Just("M 0 0 L 1000000 1000000".to_owned())),
    )
        .prop_map(|(size, shape, pad_type, drill, svgpath)| Padstack {
            id: "ps_default".to_owned(),
            shape,
            size: [Nm::from_f64(size.0), Nm::from_f64(size.1)],
            pad_type,
            plated: false,
            drill: drill.map(|(diameter, shape)| Drill {
                diameter: Some(Nm::from_f64(diameter)),
                shape,
                size: None,
            }),
            svgpath,
            anti_pad_size: None,
            thermal_gap: None,
        })
}

fn footprint_strategy() -> impl Strategy<Value = Footprint> {
    (
        prop_oneof![
            Just("C1".to_owned()),
            Just("U1".to_owned()),
            Just(String::new())
        ],
        prop_oneof![Just("R0603".to_owned()), Just(String::new())],
        (-100.0f64..100.0, -100.0f64..100.0),
        -180.0f64..180.0,
        layer_strategy(),
        prop::option::of((
            (-100.0f64..100.0, -100.0f64..100.0),
            (-100.0f64..100.0, -100.0f64..100.0),
        )),
        prop::collection::vec(pad_strategy(), 0..5),
    )
        .prop_map(
            |(component_ref, name, center, rotation_deg, layer, bbox, pads)| Footprint {
                name,
                component_ref,
                center: [Nm::from_f64(center.0), Nm::from_f64(center.1)],
                rotation_deg,
                layer,
                bbox: match bbox {
                    Some((mn, mx)) => BboxInput {
                        min: [Nm::from_f64(mn.0), Nm::from_f64(mn.1)],
                        max: [Nm::from_f64(mx.0), Nm::from_f64(mx.1)],
                    },
                    None => BboxInput::default(),
                },
                pads,
                ..Default::default()
            },
        )
}

fn component_strategy() -> impl Strategy<Value = Component> {
    (
        prop_oneof![
            Just("C1".to_owned()),
            Just("U1".to_owned()),
            Just(String::new())
        ],
        prop_oneof![Just(Some("100n".to_owned())), Just(None)],
        prop_oneof![Just(Some("MPN-1".to_owned())), Just(None)],
        layer_strategy(),
        prop::collection::vec(
            (
                prop_oneof![
                    Just("VALUE".to_owned()),
                    Just("MPN".to_owned()),
                    Just(String::new())
                ],
                Just(Value::String("x".to_owned())),
            )
                .prop_map(|(key, value)| Property {
                    key,
                    value,
                    source: None,
                    confidence: None,
                }),
            0..3,
        ),
    )
        .prop_map(
            |(refdes, value, user_part_number, layer, properties)| Component {
                refdes,
                value,
                user_part_number,
                layer,
                properties,
                ..Default::default()
            },
        )
}

fn board_ir_strategy() -> impl Strategy<Value = BoardIr> {
    (
        prop::collection::vec(component_strategy(), 0..6),
        prop::collection::vec(footprint_strategy(), 0..6),
        prop::collection::vec(
            prop_oneof![Just("N1".to_owned()), Just(String::new())].prop_map(|name| Net {
                name,
                ..Default::default()
            }),
            0..4,
        ),
        padstack_strategy(),
    )
        .prop_map(|(components, footprints, nets, padstack)| BoardIr {
            schema_version: "1.0.0".to_owned(),
            nets,
            components,
            footprints,
            padstacks: vec![padstack],
            // outline_bbox must be numeric for the edges_bbox contract key.
            board: silkbom::ir::BoardInfo {
                outline_bbox: silkbom::ir::BboxValue {
                    min: [Nm::ZERO, Nm::ZERO],
                    max: [Nm::new(10_000_000), Nm::new(10_000_000)],
                },
                ..Default::default()
            },
            ..Default::default()
        })
}

fn as_array<'a>(v: &'a Value, key: &str) -> &'a Vec<Value> {
    v[key].as_array().expect("expected array")
}

/// Run the strong-typed projection and re-serialize to `Value` for structural
/// assertion. `mapper::convert` returns `IbomDoc` (see `src/ibom.rs`);
/// `to_value` is the single serde-derived bridge back to a `Value` tree.
fn convert(core: &BoardIr) -> Value {
    serde_json::to_value(mapper::convert(core, silkbom::format::TargetUnit::Mm))
        .expect("serialize IbomDoc")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn components_and_footprints_always_align(ir in board_ir_strategy()) {
        let out = convert(&ir);
        let n = as_array(&out, "components").len();
        prop_assert_eq!(as_array(&out["pcbdata"], "footprints").len(), n);
    }

    #[test]
    fn all_layers_are_f_or_b(ir in board_ir_strategy()) {
        let out = convert(&ir);
        for c in as_array(&out, "components") {
            let layer = c["layer"].as_str().unwrap();
            prop_assert!(layer == "F" || layer == "B", "bad layer {}", layer);
        }
        for f in as_array(&out["pcbdata"], "footprints") {
            let layer = f["layer"].as_str().unwrap();
            prop_assert!(layer == "F" || layer == "B", "bad layer {}", layer);
            for p in as_array(f, "pads") {
                for l in as_array(p, "layers") {
                    let l = l.as_str().unwrap();
                    prop_assert!(l == "F" || l == "B", "bad pad layer {}", l);
                }
            }
        }
    }

    #[test]
    fn pad_shapes_and_types_stay_in_enum(ir in board_ir_strategy()) {
        let out = convert(&ir);
        const SHAPES: [&str; 6] = ["rect", "circle", "oval", "roundrect", "chamfrect", "custom"];
        for f in as_array(&out["pcbdata"], "footprints") {
            for p in as_array(f, "pads") {
                let shape = p["shape"].as_str().unwrap();
                prop_assert!(SHAPES.contains(&shape), "bad shape {}", shape);
                let ty = p["type"].as_str().unwrap();
                prop_assert!(ty == "th" || ty == "smd", "bad type {}", ty);
            }
        }
    }

    #[test]
    fn footprint_bbox_never_degenerate(ir in board_ir_strategy()) {
        let out = convert(&ir);
        for f in as_array(&out["pcbdata"], "footprints") {
            for v in as_array(&f["bbox"], "size") {
                let size = v.as_f64().unwrap();
                prop_assert!(size > 0.0, "non-positive bbox size {}", size);
            }
        }
    }

    #[test]
    fn contract_keys_always_present(ir in board_ir_strategy()) {
        let out = convert(&ir);
        prop_assert_eq!(out["spec_version"].as_i64(), Some(1));
        let pcb = &out["pcbdata"];
        for key in ["tracks", "zones"] {
            prop_assert!(pcb[key]["F"].is_array());
            prop_assert!(pcb[key]["B"].is_array());
        }
        prop_assert!(pcb["edges_bbox"]["minx"].is_number());
        prop_assert!(pcb["nets"].is_array());
    }
}

#[test]
fn pad_svgpath_survives_projection() {
    let core: BoardIr = serde_json::from_value(serde_json::json!({
        "schema_version": "1.0.0",
        "board": {},
        "layers": { "copper_count": 2, "layers": [] },
        "components": [{ "refdes": "SVG1", "layer": "Front" }],
        "footprints": [{
            "name": "CUSTOM",
            "component_ref": "SVG1",
            "center": [0, 0],
            "rotation_deg": 0,
            "layer": "Front",
            "pads": [{
                "number": "1",
                "pos": [0, 0],
                "rotation_deg": 0,
                "layers": ["F"],
                "is_pin1": false,
                "net": "",
                "padstack": "ps_custom"
            }]
        }],
        "padstacks": [{
            "id": "ps_custom",
            "shape": "custom",
            "size": [1000000, 1000000],
            "pad_type": "smd",
            "svgpath": "M 0 0 L 1000000 1000000"
        }]
    }))
    .expect("minimal BoardIR");
    let out = serde_json::to_string(&convert(&core)).unwrap();
    assert!(out.contains("M 0 0 L 1 1"), "pad svgpath was dropped");
}

#[test]
fn unknown_layer_is_rejected_before_projection() {
    let core: BoardIr = serde_json::from_value(serde_json::json!({
        "schema_version": "1.0.0",
        "board": {},
        "layers": { "copper_count": 2, "layers": [] },
        "components": [{ "refdes": "BAD1", "layer": "weird" }],
        "footprints": []
    }))
    .expect("minimal invalid-layer BoardIR");
    let err = mapper::validate_projection_layers(&core)
        .expect_err("unknown layer must not silently project to F");
    assert!(
        err.contains("unsupported BoardIR projection layer 'weird'"),
        "{}",
        err
    );
}
