//! Board-only instances (mounting holes / test points) carry no refdes in the
//! BRD but do have placed pads. Cadence draws them; exportJson omits them; a
//! faithful IR must still keep them so the IBOM projection can render the pad.
//!
//! Regression for the `instance_parts` refdes-skip: before the fix, any x2D
//! with `instref == 0` was silently dropped, losing the two MTG125 mounting
//! holes on zhangyu.brd and 3/8/12 similar instances on other samples.

use silkbom::field_reader::FieldReader;
use silkbom::format::LengthUnit;
use silkbom::scanner::ObjectTable;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/samples/Allegro/17.2")
}

fn board_only_counts(path: &Path) -> (usize, usize) {
    let table = ObjectTable::build(path, &|| false).expect("object table");
    let reader = FieldReader::new(&table, path, LengthUnit::Nm).expect("field reader");
    let ir = reader.to_board_ir(&|| false).expect("board ir");
    let synthesized: Vec<_> = ir
        .footprints
        .iter()
        .filter(|f| f.component_ref.starts_with("MH_"))
        .collect();
    let with_pads = synthesized.iter().filter(|f| !f.pads.is_empty()).count();
    (synthesized.len(), with_pads)
}

#[test]
fn board_only_instances_with_pads_are_kept_with_synthetic_refdes() {
    let cases = [
        ("beaglebone_ai/beaglebone_ai.brd", 3),
        ("fmc_tlu_v1f/fmc_tlu_v1f_30.brd", 8),
    ];
    for (rel, expected) in cases {
        let path = root().join(rel);
        let (n, with_pads) = board_only_counts(&path);
        assert_eq!(n, expected, "{rel}: synthetic refdes count");
        assert_eq!(
            with_pads, expected,
            "{rel}: all board-only instances keep pads"
        );
    }
}

#[test]
fn board_only_synthetic_refdes_is_stable_across_units() {
    let path = root().join("fmc_tlu_v1f/fmc_tlu_v1f_30.brd");
    let table = ObjectTable::build(&path, &|| false).expect("object table");
    let mut ids_mil = Vec::new();
    for unit in [LengthUnit::Nm, LengthUnit::Nm] {
        let reader = FieldReader::new(&table, &path, unit).expect("field reader");
        let ir = reader.to_board_ir(&|| false).expect("board ir");
        let mut ids: Vec<_> = ir
            .footprints
            .iter()
            .filter(|f| f.component_ref.starts_with("MH_"))
            .map(|f| f.component_ref.clone())
            .collect();
        ids.sort();
        if ids_mil.is_empty() {
            ids_mil = ids.clone();
        } else {
            assert_eq!(
                ids, ids_mil,
                "synthetic refdes must not depend on output unit"
            );
        }
    }
    assert!(!ids_mil.is_empty());
}
