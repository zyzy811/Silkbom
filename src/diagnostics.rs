//! User-facing warning text derived from `BoardIr`.
//!
//! The pipeline owns orchestration and event emission; this module owns the
//! wording, ordering and truncation rules of the notes sent through
//! `Event::Warning`. Keeping them here makes the text independently testable
//! and lets it evolve without touching the stage chain. Both functions are
//! pure: no I/O, no logging, no dependence on a port.

use std::collections::HashMap;

use crate::ir::BoardIr;

/// 从 IR 诊断原文里取计数；原文是证据，不改写，只在日志里压缩。
fn number_after(message: &str, key: &str) -> Option<usize> {
    let index = message.find(key)? + key.len();
    message[index..]
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .collect::<String>()
        .parse()
        .ok()
}

/// Surfaces parser warnings that already live in `BoardIr`.
///
/// Info diagnostics stay in the IR JSON: they are audit evidence, not user
/// alerts. Warnings are capped so a board with many distinct gaps cannot flood
/// stderr; the tail always points to the IR JSON that holds the full list.
pub(crate) fn diagnostic_warning_notes(ir: &BoardIr) -> Vec<String> {
    const MAX: usize = 3;
    let warnings: Vec<&crate::ir::Diagnostic> = ir
        .diagnostics
        .iter()
        .filter(|d| d.severity == "warning")
        .collect();
    let mut notes: Vec<String> = warnings
        .iter()
        .take(MAX)
        .map(|d| {
            if d.code == "W-CONSTRAINT-UNMODELED" {
                let x1d = number_after(&d.message, "x1D=").unwrap_or(0);
                let x2c = number_after(&d.message, "x2C=").unwrap_or(0);
                format!(
                    "[{}] BRD design rules absent from IBOM: x1D {x1d}, x2C {x2c} (BoardIR.constraints only)",
                    d.code
                )
            } else {
                format!("[{}] {}", d.code, d.message)
            }
        })
        .collect();
    if warnings.len() > MAX {
        notes.push(format!(
            "{} more parser warnings; full list in IR JSON diagnostics[]",
            warnings.len() - MAX
        ));
    }
    notes
}

/// Pure-BRD projection note, computed from the IR instead of a blanket string.
///
/// `Footprint.bbox_source` records which real BRD geometry produced each
/// hot-zone: true PLACE_BOUND, placed-pad envelope, or x2B symbol bounds for a
/// padless footprint. A custom/octagon padstack only degrades to `rect` when
/// its outline could not be recovered (`svgpath` absent/empty). Only non-zero
/// degradation is reported: a clean board needs no reassurance sentence.
pub(crate) fn pure_brd_note(ir: &BoardIr) -> String {
    use crate::model::{BboxSource, PadShape};

    let padstacks: HashMap<&str, &crate::model::Padstack> =
        ir.padstacks.iter().map(|ps| (ps.id.as_str(), ps)).collect();
    let mut place_bound_fps = 0usize;
    let mut envelope_fps = 0usize;
    let mut fallback_fps = 0usize;
    let mut degraded_pads = 0usize;
    let mut by_ref: HashMap<&str, usize> = HashMap::new();
    for fp in &ir.footprints {
        match fp.bbox_source {
            BboxSource::PlaceBound => place_bound_fps += 1,
            BboxSource::PadEnvelope => envelope_fps += 1,
            BboxSource::SymbolBounds => fallback_fps += 1,
        }
        for pad in &fp.pads {
            let Some(ps) = padstacks.get(pad.padstack.as_str()) else {
                continue;
            };
            let custom = matches!(ps.shape, PadShape::Custom | PadShape::Octagon);
            if custom && ps.svgpath.as_deref().is_none_or(|s| s.is_empty()) {
                degraded_pads += 1;
                *by_ref.entry(fp.component_ref.as_str()).or_default() += 1;
            }
        }
    }

    let mut parts = Vec::new();
    if place_bound_fps > 0 {
        parts.push(format!("PLACE_BOUND {place_bound_fps}"));
    }
    if envelope_fps > 0 {
        parts.push(format!(
            "pad envelope {envelope_fps} (click/highlight only)"
        ));
    }
    if fallback_fps > 0 {
        parts.push(format!("symbol bounds {fallback_fps} (padless fallback)"));
    }
    if parts.is_empty() {
        parts.push("no footprint geometry".to_owned());
    }
    let mut note = format!("bbox: {}", parts.join(", "));
    if degraded_pads > 0 {
        let mut refs: Vec<(&str, usize)> = by_ref.into_iter().collect();
        refs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        let shown = refs
            .iter()
            .take(8)
            .map(|(r, n)| format!("{r}({n})"))
            .collect::<Vec<_>>()
            .join(", ");
        let more = if refs.len() > 8 {
            format!(",+{} more", refs.len() - 8)
        } else {
            String::new()
        };
        note.push_str(&format!(
            "; custom pads degraded {degraded_pads} [{shown}{more}]"
        ));
    }
    note
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::Diagnostic;
    use crate::model::{BboxSource, Footprint, Pad, PadShape, Padstack};

    #[test]
    fn diagnostic_warnings_are_capped_and_info_stays_in_ir() {
        let mut diagnostics: Vec<Diagnostic> = (0..5)
            .map(|i| Diagnostic {
                severity: "warning".to_owned(),
                code: format!("W-{i}"),
                message: format!("gap {i}"),
            })
            .collect();
        diagnostics.push(Diagnostic {
            severity: "info".to_owned(),
            code: "I-KEEP".to_owned(),
            message: "audit only".to_owned(),
        });
        let ir = BoardIr {
            diagnostics,
            ..Default::default()
        };
        let notes = diagnostic_warning_notes(&ir);
        assert_eq!(notes.len(), 4);
        assert_eq!(notes[0], "[W-0] gap 0");
        assert_eq!(notes[2], "[W-2] gap 2");
        assert!(notes[3].contains("2 more parser warnings"));
        assert!(notes[3].contains("diagnostics[]"));
        assert!(!notes.iter().any(|n| n.contains("I-KEEP")));
    }

    #[test]
    fn ir_evidence_stays_intact_but_constraint_log_is_compact() {
        let ir = BoardIr {
            diagnostics: vec![Diagnostic {
                severity: "warning".to_owned(),
                code: "W-CONSTRAINT-UNMODELED".to_owned(),
                message: "BRD carries design-rule data not modeled by IBOM: x1D via/stackup tables and x2C named groups/membership are parsed into BoardIR.constraints (x1D=1, x2C=7); no constraint_set is fabricated and IBOM does not consume the evidence.".to_owned(),
            }],
            ..Default::default()
        };
        let notes = diagnostic_warning_notes(&ir);
        assert_eq!(
            notes,
            ["[W-CONSTRAINT-UNMODELED] BRD design rules absent from IBOM: x1D 1, x2C 7 (BoardIR.constraints only)"],
            "IR JSON keeps the full diagnostic; the log line stays short"
        );
    }

    #[test]
    fn pure_brd_note_counts_real_degradations_only() {
        let ir = BoardIr {
            padstacks: vec![
                Padstack {
                    id: "ps_ok".to_owned(),
                    shape: PadShape::Custom,
                    svgpath: Some("M 0 0".to_owned()),
                    ..Default::default()
                },
                Padstack {
                    id: "ps_bad".to_owned(),
                    shape: PadShape::Custom,
                    ..Default::default()
                },
            ],
            footprints: vec![
                Footprint {
                    component_ref: "U1".to_owned(),
                    bbox_source: BboxSource::PadEnvelope,
                    pads: vec![Pad {
                        padstack: "ps_ok".to_owned(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                Footprint {
                    component_ref: "J1".to_owned(),
                    bbox_source: BboxSource::PadEnvelope,
                    pads: (0..4)
                        .map(|_| Pad {
                            padstack: "ps_bad".to_owned(),
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                },
                Footprint {
                    component_ref: "H1".to_owned(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let note = pure_brd_note(&ir);
        assert!(note.contains("pad envelope 2"), "{note}");
        assert!(
            note.contains("symbol bounds 1 (padless fallback)"),
            "{note}"
        );
        assert!(note.contains("custom pads degraded 4 [J1(4)]"), "{note}");
        assert!(!note.contains("U1("));
    }

    #[test]
    fn pure_brd_note_omits_custom_clause_when_none_degraded() {
        let ir = BoardIr {
            padstacks: vec![Padstack {
                id: "ps_ok".to_owned(),
                shape: PadShape::Octagon,
                svgpath: Some("M 0 0".to_owned()),
                ..Default::default()
            }],
            footprints: vec![Footprint {
                component_ref: "U1".to_owned(),
                bbox_source: BboxSource::PlaceBound,
                pads: vec![Pad {
                    padstack: "ps_ok".to_owned(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let note = pure_brd_note(&ir);
        assert_eq!(note, "bbox: PLACE_BOUND 1");
    }
}
