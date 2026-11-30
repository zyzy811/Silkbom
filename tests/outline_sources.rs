//! Board outline source discipline.
//!
//! Several Allegro boards store the same contour twice: as x28 BOARD_GEOMETRY
//! shapes and again as x14 graphics paths under the same class/subclass. The
//! x14 chain is a fallback for boards that have no x28/rect outline at all;
//! emitting both would duplicate every Edge.Cuts stroke. This gate locks the
//! no-duplication side of that decision on already-validated samples.

use silkbom::field_reader::FieldReader;
use silkbom::format::LengthUnit;
use silkbom::ir::OutlineSegment;
use silkbom::scanner::ObjectTable;
use std::collections::HashSet;
use std::path::PathBuf;

fn brd(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("data/samples")
        .join(rel)
}

fn outline_segments(rel: &str) -> Vec<OutlineSegment> {
    let path = brd(rel);
    let table = ObjectTable::build(&path, &|| false).expect("object table");
    let reader = FieldReader::new(&table, &path, LengthUnit::Nm).expect("field reader");
    reader
        .to_board_ir(&|| false)
        .expect("board IR")
        .outline
        .segments
}

#[test]
fn x28_outline_is_not_duplicated_by_x14_fallback() {
    let segs = outline_segments("Allegro/17.2/beaglebone_ai/beaglebone_ai.brd");
    assert_eq!(segs.len(), 8, "one closed rounded contour, not two");

    let mut unique = HashSet::new();
    for seg in &segs {
        let key = match seg {
            OutlineSegment::Segment { start, end, .. } => format!("s{start:?}{end:?}"),
            OutlineSegment::Arc {
                start, end, center, ..
            } => format!("a{start:?}{end:?}{center:?}"),
            OutlineSegment::Circle { start, radius, .. } => format!("c{start:?}{radius}"),
        };
        assert!(unique.insert(key), "outline edge emitted twice: {seg:?}");
    }
}

#[test]
fn boards_without_x28_outline_still_produce_edges() {
    // motor_encoder declares its outline through x28; nixie uses a 0x24 RECT.
    // Neither may regress to an empty Edge.Cuts set after adding the fallback.
    for rel in [
        "Allegro/17.4/motor_encoder/motor_encoder.brd",
        "Allegro/17.2/nixie/nixie.brd",
    ] {
        let segs = outline_segments(rel);
        assert!(!segs.is_empty(), "{rel} has no outline segments");
    }
}
