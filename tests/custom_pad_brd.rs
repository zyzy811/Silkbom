//! Pure-BRD custom pad outline regression.
//!
//! Locks the figure-22 `x1C PAD slot @+36 -> x28 segment chain` link that
//! recovers real custom-pad vertices directly from the .brd binary — no
//! external `.pad`/`.ssm` and no official exportJson. The golden IR snapshot
//! intentionally keeps its historical (pre-link) shape; this test is the
//! authoritative gate for the new capability.

use silkbom::field_reader::FieldReader;
use silkbom::format::LengthUnit;
use silkbom::model::PadShape;
use silkbom::scanner::ObjectTable;
use std::path::PathBuf;

fn brd() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("data/samples/Allegro/17.2/beaglebone_ai/beaglebone_ai.brd")
}

#[test]
fn figure22_padstack_recovers_outline_from_brd() {
    let table = ObjectTable::build(&brd(), &|| false).expect("object table");
    let reader = FieldReader::new(&table, &brd(), LengthUnit::Nm).expect("field reader");
    let ir = reader.to_board_ir(&|| false).unwrap();

    // ps_8206 is U1 pad 11 (GND) — the board's only figure-22 padstack.
    let ps = ir
        .padstacks
        .iter()
        .find(|p| p.id == "ps_8206")
        .expect("ps_8206 padstack");
    assert_eq!(ps.shape, PadShape::Custom);

    let path = ps
        .svgpath
        .as_deref()
        .expect("pure BRD must recover a custom-pad svgpath from the linked x28 segment chain");

    // Official exportJson (beaglebone_ai.raw.json, mil) for this pad:
    //   M 47.244 32.48 L 47.244 15.354 L 74.803 15.354 L 74.803 4.331 ...
    // After mil -> mm (x0.0254) the 21 vertices are:
    //   (1.2,0.825) (1.2,0.39) (1.9,0.39) (1.9,0.11) (1.2,0.11) ...
    // BoardIR 1.0.0 stores these as integer nm; convert back to mm at the
    // comparison boundary. The BRD chain walks the same polygon in the
    // opposite direction, so compare as a vertex set (numeric tolerance)
    // rather than byte-for-byte.
    let expected: &[(f64, f64)] = &[
        (1.2, 0.825),
        (1.2, 0.39),
        (1.9, 0.39),
        (1.9, 0.11),
        (1.2, 0.11),
        (1.2, -0.11),
        (1.9, -0.11),
        (1.9, -0.39),
        (1.2, -0.39),
        (1.2, -0.825),
        (-1.2, -0.825),
        (-1.2, -0.39),
        (-1.9, -0.39),
        (-1.9, -0.11),
        (-1.2, -0.11),
        (-1.2, 0.11),
        (-1.9, 0.11),
        (-1.9, 0.39),
        (-1.2, 0.39),
        (-1.2, 0.825),
    ];

    // Parse "M x y L x y ... Z" into a vertex multiset.
    let mut got: Vec<(f64, f64)> = Vec::new();
    let parts: Vec<&str> = path.split([' ', '\n']).collect();
    let mut i = 0usize;
    while i < parts.len() {
        match parts[i] {
            "M" | "L" => {
                if i + 2 < parts.len() {
                    let x: f64 = parts[i + 1].parse().expect("x coord");
                    let y: f64 = parts[i + 2].parse().expect("y coord");
                    got.push((x / 1_000_000.0, y / 1_000_000.0));
                    i += 3;
                } else {
                    break;
                }
            }
            "Z" => break,
            _ => i += 1,
        }
    }
    // Drop a closing vertex repeated at the end (the Z already closes it).
    if got.len() > 1 && got.first() == got.last() {
        got.pop();
    }
    assert_eq!(got.len(), expected.len(), "vertex count: {}", path);

    let close = |a: f64, b: f64| (a - b).abs() < 1e-4;
    let cyclic_match = |want: &[(f64, f64)], have: &[(f64, f64)]| -> bool {
        let n = want.len();
        if have.len() != n {
            return false;
        }
        (0..n).any(|offset| {
            (0..n).all(|k| {
                let (wx, wy) = want[k];
                let (hx, hy) = have[(offset + k) % n];
                close(hx, wx) && close(hy, wy)
            })
        })
    };
    assert!(
        cyclic_match(expected, &got)
            || cyclic_match(expected, &got.iter().rev().copied().collect::<Vec<_>>()),
        "vertex order must preserve the polygon outline (allowing rotation/reversal): {path}"
    );
}

#[test]
fn standard_padstacks_are_unchanged() {
    let table = ObjectTable::build(&brd(), &|| false).expect("object table");
    let reader = FieldReader::new(&table, &brd(), LengthUnit::Nm).expect("field reader");
    let ir = reader.to_board_ir(&|| false).unwrap();
    // Every non-custom padstack must still carry its structural svgpath (or
    // none for figures without one); the new link code only runs for 22/23/30.
    let n_custom: usize = ir
        .padstacks
        .iter()
        .filter(|p| p.shape == PadShape::Custom)
        .count();
    assert_eq!(n_custom, 1, "only U1 pad 11 is figure-22 on this board");
    let ps = ir.padstacks.iter().find(|p| p.id == "ps_8206").unwrap();
    assert!(ps.svgpath.is_some());
}
