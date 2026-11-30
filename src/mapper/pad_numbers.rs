//! Pad numbers + mount classification projection: BRD evidence -> `PadPayload`.
//!
//! This used to live in `html/padnumbers.rs` as a bare JSON string produced
//! straight from `BoardIr`. It is now a first-class projection step (scheme B):
//! the mapper owns the data, `IbomDoc` carries it in memory, and the HTML
//! renderer only serialises/injects it. Coordinates go through the shared
//! [`crate::html::serialize::round_half_even`] primitive, the same one
//! `pcbdata` uses, so a tiny negative coord cannot leak `-0.0` into the JS
//! chunk. Canonical zero now lives inside that primitive — no caller can skip
//! it.

use std::collections::BTreeMap;

use crate::html::serialize::round_half_even;
use crate::ibom::PadPayload;
use crate::ir::BoardIr;
use crate::model::{PadType, Padstack};

use super::Scale;

/// Project pad numbers and mount style from BRD evidence into the typed
/// payload carried by `IbomDoc`.
///
/// `numbers` keeps the original contract: coordinates are the same absolute
/// board units already used by `PcbData.pads[].pos`, pads with no recorded
/// number are skipped, and BoardIR carries one entry per physical pad (the
/// F/B expansion happens in the mapper), so no de-duplication is needed.
///
/// `mounts` is derived from BRD evidence only: a footprint is `DIP` when any
/// of its pads references a through-hole padstack with the x1C plated bit
/// set; a footprint with pads but no plated through-hole pad is `SMT`; a
/// footprint with no pads gets no entry. No refdes/name/coordinate/sample
/// special-casing is involved.
pub(crate) fn project_pad_payload(board: &BoardIr, scale: Scale) -> PadPayload {
    let padstacks: BTreeMap<&str, &Padstack> = board
        .padstacks
        .iter()
        .map(|ps| (ps.id.as_str(), ps))
        .collect();
    let mut numbers = BTreeMap::new();
    let mut mounts = BTreeMap::new();

    for fp in &board.footprints {
        let mut pads = Vec::new();
        let mut has_plated_th = false;
        for p in &fp.pads {
            if let Some(ps) = padstacks.get(p.padstack.as_str()) {
                has_plated_th |= ps.pad_type == PadType::Th && ps.plated;
            }
            if p.number.is_empty() {
                continue;
            }
            pads.push((
                p.number.clone(),
                round_half_even(scale.len(p.pos[0]), 6),
                round_half_even(scale.len(p.pos[1]), 6),
            ));
        }
        if !pads.is_empty() {
            numbers.insert(fp.component_ref.clone(), pads);
        }
        if !fp.pads.is_empty() {
            let mount = if has_plated_th { "DIP" } else { "SMT" };
            mounts.insert(fp.component_ref.clone(), mount.to_owned());
        }
    }

    PadPayload { mounts, numbers }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::Nm;
    use crate::model::Footprint;
    use serde_json::{json, Value};

    fn th_padstack(id: &str, plated: bool) -> Padstack {
        Padstack {
            id: id.to_owned(),
            pad_type: PadType::Th,
            plated,
            ..Default::default()
        }
    }

    fn smd_padstack(id: &str) -> Padstack {
        Padstack {
            id: id.to_owned(),
            pad_type: PadType::Smd,
            ..Default::default()
        }
    }

    fn fp_with_pads(refdes: &str, pads: Vec<crate::model::Pad>) -> Footprint {
        Footprint {
            component_ref: refdes.to_owned(),
            pads,
            ..Default::default()
        }
    }

    fn pad(number: &str, stack: &str) -> crate::model::Pad {
        crate::model::Pad {
            number: number.to_owned(),
            padstack: stack.to_owned(),
            ..Default::default()
        }
    }

    fn as_value(payload: &PadPayload) -> Value {
        serde_json::to_value(payload).unwrap()
    }

    #[test]
    fn payload_keeps_numbers_shape_and_adds_mounts() {
        let mut board = BoardIr {
            padstacks: vec![smd_padstack("ps_smd")],
            ..Default::default()
        };
        board.footprints.push(fp_with_pads(
            "C1",
            vec![
                crate::model::Pad {
                    number: "1".to_owned(),
                    pos: [Nm::new(1_234_568), Nm::new(-2_000_000)],
                    padstack: "ps_smd".to_owned(),
                    ..Default::default()
                },
                crate::model::Pad {
                    number: String::new(),
                    pos: [Nm::new(3_000_000), Nm::new(4_000_000)],
                    padstack: "ps_smd".to_owned(),
                    ..Default::default()
                },
            ],
        ));
        let payload = as_value(&project_pad_payload(&board, Scale::mm()));
        assert_eq!(payload["numbers"]["C1"][0], json!(["1", 1.234568, -2.0]));
        assert_eq!(payload["numbers"]["C1"].as_array().unwrap().len(), 1);
        assert_eq!(payload["mounts"]["C1"], "SMT");
    }

    #[test]
    fn empty_board_yields_empty_numbers_and_mounts() {
        let payload = as_value(&project_pad_payload(&BoardIr::default(), Scale::mm()));
        assert_eq!(payload["numbers"], json!({}));
        assert_eq!(payload["mounts"], json!({}));
    }

    #[test]
    fn plated_th_is_dip_unplated_th_and_smd_are_smt() {
        let mut board = BoardIr {
            padstacks: vec![
                th_padstack("ps_plated", true),
                th_padstack("ps_npth", false),
                smd_padstack("ps_smd"),
            ],
            ..Default::default()
        };
        board.footprints.push(fp_with_pads(
            "U1",
            vec![pad("1", "ps_smd"), pad("2", "ps_plated")],
        ));
        board
            .footprints
            .push(fp_with_pads("H1", vec![pad("1", "ps_npth")]));
        board
            .footprints
            .push(fp_with_pads("C2", vec![pad("1", "ps_smd")]));
        board.footprints.push(Footprint {
            component_ref: "NO_PADS".to_owned(),
            ..Default::default()
        });

        let payload = as_value(&project_pad_payload(&board, Scale::mm()));
        assert_eq!(payload["mounts"]["U1"], "DIP", "plated TH wins");
        assert_eq!(payload["mounts"]["H1"], "SMT", "unplated TH is not a DIP");
        assert_eq!(payload["mounts"]["C2"], "SMT");
        assert!(
            payload["mounts"].get("NO_PADS").is_none(),
            "padless footprint must not get a mount entry"
        );
        // Number and mount classification are independent: unnumbered pads
        // still decide the mount style.
        board.footprints[0].pads[1].number = String::new();
        let payload = as_value(&project_pad_payload(&board, Scale::mm()));
        assert_eq!(payload["numbers"]["U1"].as_array().unwrap().len(), 1);
        assert_eq!(payload["mounts"]["U1"], "DIP");
    }

    #[test]
    fn near_zero_coords_never_serialize_as_negative_zero() {
        // This payload is serialized straight into the gzip+base64 JS blob,
        // with no later round_floats pass. A tiny negative coord must not
        // become the literal "-0.0" in the injected JSON.
        let mut board = BoardIr {
            padstacks: vec![smd_padstack("ps_smd")],
            ..Default::default()
        };
        board.footprints.push(fp_with_pads(
            "C1",
            vec![crate::model::Pad {
                number: "1".to_owned(),
                pos: [Nm::ZERO, Nm::ZERO],
                padstack: "ps_smd".to_owned(),
                ..Default::default()
            }],
        ));
        let payload = project_pad_payload(&board, Scale::mm());
        let json = serde_json::to_string(&payload).unwrap();
        assert!(!json.contains("-0.0"), "{json}");
        let coord = &payload.numbers["C1"][0];
        assert!(!coord.1.is_sign_negative());
        assert!(!coord.2.is_sign_negative());
    }
}
