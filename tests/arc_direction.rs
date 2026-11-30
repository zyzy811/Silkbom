//! Full-copper-layer regression for x01 arc direction.
//!
//! The official exportJson oracle only sees F/B top-level pour paths (706
//! arcs). This test reads the BRD's own direction bit at `x01 + 3` and checks
//! every zone arc the Rust reader emits — main paths *and* cut-outs on all
//! copper layers (20623 arcs on the primary sample; full-circle arcs are
//! folded back from their two emitted halves) — against that bit. A
//! bbox-only disambiguator silently reverses CW arcs whenever both sweep
//! candidates have the same envelope; this test would have caught it.

use silkbom::brd_version::FieldOffsets;
use silkbom::byte_reader::{i32_at, u8_at};
use silkbom::field_reader::FieldReader;
use silkbom::format::LengthUnit;
use silkbom::scanner::ObjectTable;
use std::collections::HashMap;
use std::path::PathBuf;

fn board() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("data/samples/Allegro/17.2/beaglebone_ai/beaglebone_ai.brd")
}

/// A decoded point in thousandths of a mil (BoardIR Y is negated vs raw BRD Y).
type PointKey = (i64, i64);
/// Endpoints keyed to the sweep flag the BRD direction bit demands.
type ArcKey = (PointKey, PointKey);

fn key(x: f64, y: f64) -> PointKey {
    ((x * 1000.0).round() as i64, (y * 1000.0).round() as i64)
}

/// BoardIR 1.0.0 emits integer nanometres; the BRD direction table is keyed in
/// thousandths of a mil. Convert at the comparison boundary only.
fn key_nm(x_nm: f64, y_nm: f64) -> PointKey {
    key(x_nm / 25_400.0, y_nm / 25_400.0)
}

/// One emitted arc: start point, end point, SVG sweep flag.
type EmittedArc = ((f64, f64), (f64, f64), u8);

/// Minimal SVG path walker: collect (start, end, sweep) for each `A` command.
/// A full circle is emitted as two 180-degree halves; fold them back only
/// when the BRD actually declares an arc whose start == end at that point
/// (otherwise two genuine half-circle arcs would be merged incorrectly).
fn arcs(path: &str, expected: &HashMap<ArcKey, u8>) -> Vec<EmittedArc> {
    let tokens: Vec<&str> = path
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .collect();
    let mut out: Vec<EmittedArc> = Vec::new();
    let mut i = 0;
    let mut cur = (0.0_f64, 0.0_f64);
    while i < tokens.len() {
        match tokens[i] {
            "M" | "m" | "L" | "l" => {
                if i + 2 >= tokens.len() {
                    break;
                }
                cur = (
                    tokens[i + 1].parse().unwrap(),
                    tokens[i + 2].parse().unwrap(),
                );
                i += 3;
            }
            "H" | "h" => {
                if i + 1 >= tokens.len() {
                    break;
                }
                cur.0 = tokens[i + 1].parse().unwrap();
                i += 2;
            }
            "V" | "v" => {
                if i + 1 >= tokens.len() {
                    break;
                }
                cur.1 = tokens[i + 1].parse().unwrap();
                i += 2;
            }
            "A" | "a" => {
                if i + 7 >= tokens.len() {
                    break;
                }
                let sweep: u8 = tokens[i + 5].parse().unwrap();
                let end = (
                    tokens[i + 6].parse().unwrap(),
                    tokens[i + 7].parse().unwrap(),
                );
                // Full circles are emitted as two 180-degree arcs
                // (W3C SVG 1.1 F.6.2: a single A with start == end is
                // omitted). Fold (s->d),(d->s) back into the original
                // x01 arc (s->s) so the BRD direction-bit table still
                // keys on the BRD's own endpoints. The split itself is
                // covered by field_reader::zones unit tests.
                let fold = out.last().is_some_and(|last| {
                    last.0 == end
                        && last.1 == cur
                        && expected.contains_key(&(
                            key_nm(last.0 .0, last.0 .1),
                            key_nm(last.0 .0, last.0 .1),
                        ))
                });
                if fold {
                    out.last_mut().unwrap().1 = end;
                    cur = end;
                    i += 8;
                    continue;
                }
                out.push((cur, end, sweep));
                cur = end;
                i += 8;
            }
            "Z" | "z" => i += 1,
            _ => break,
        }
    }
    out
}

#[test]
fn every_zone_arc_sweep_matches_the_brd_direction_bit() {
    let path = board();
    if !path.is_file() {
        return;
    }
    let table = ObjectTable::build(&path, &|| false).expect("object table");
    let divisor = table.header.unit_divisor as f64;
    let offs = FieldOffsets::for_layout(table.profile.fields);
    let buf = std::fs::read(&path).expect("read board");

    // x01 direction bit -> expected SVG sweep, keyed by decoded endpoints.
    let mut expected: HashMap<ArcKey, u8> = HashMap::new();
    let mut arc_objects = 0usize;
    for &(ty, o) in table.objects.values() {
        if ty != 0x01 {
            continue;
        }
        let dir = u8_at(&buf, o + offs.t01_dir);
        let sweep = match dir {
            0x40 => 1, // CLOCKWISE
            0x00 => 0, // COUNTERCLOCKWISE
            _ => continue,
        };
        let sx = i32_at(&buf, o + offs.t01_coords) as f64 / divisor;
        let sy = i32_at(&buf, o + offs.t01_coords + 4) as f64 / divisor;
        let ex = i32_at(&buf, o + offs.t01_coords + 8) as f64 / divisor;
        let ey = i32_at(&buf, o + offs.t01_coords + 12) as f64 / divisor;
        expected.insert((key(sx, -sy), key(ex, -ey)), sweep);
        arc_objects += 1;
    }
    assert_eq!(arc_objects, 24431, "all primary-sample x01 objects typed");

    let reader = FieldReader::new(&table, &path, LengthUnit::Nm).expect("field reader");
    let ir = reader.to_board_ir(&|| false).unwrap();

    let (mut total, mut matched) = (0usize, 0usize);
    let mut bad: Vec<String> = Vec::new();
    for zones in ir.graphics.zones.values() {
        for zone in zones {
            for svg in std::iter::once(&zone.svgpath).chain(zone.cutouts.iter()) {
                for (start, end, sweep) in arcs(svg, &expected) {
                    total += 1;
                    let k = (key_nm(start.0, start.1), key_nm(end.0, end.1));
                    if let Some(&want) = expected.get(&k) {
                        matched += 1;
                        if sweep != want && bad.len() < 8 {
                            bad.push(format!("{k:?}: got sweep={sweep}, BRD bit says {want}"));
                        }
                    }
                }
            }
        }
    }
    // Full circles are emitted as two 180-degree arcs (W3C SVG 1.1 F.6.2
    // omits a single A with start == end); `arcs()` folds those halves back
    // into one entry, so the count stays at the BRD's own x01 arc count.
    assert_eq!(
        total, 20623,
        "every zone arc on every copper layer is emitted"
    );
    assert_eq!(
        matched, total,
        "BRD direction bit must resolve every emitted arc: {matched}/{total}"
    );
    assert!(
        bad.is_empty(),
        "sweep must follow the BRD direction bit: {bad:?}"
    );
}
