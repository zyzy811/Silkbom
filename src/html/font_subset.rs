//! Character collection for the loose `Value` render path. The strongly-typed
//! counterpart lives in `stroke_font::chars_for_drawings`; a test pins both to
//! the same set.
//!
//! Only `Drawing::Text` strings contribute characters: refdes/value labels
//! reach the canvas through those same drawings, and the BOM/metadata are
//! rendered by DOM/CSS, not by the stroke font. Space is always included
//! because `render.js` reads `glyph(' ').w` for tab and overline widths even
//! when no text drawing contains a space.

use std::collections::BTreeSet;

use serde_json::Value;

/// Loose `Value` path (`silkbom render`, official exportJson superset).
/// `drawings` is the `pcbdata["drawings"]` node; non-text items and unknown
/// face/group keys are ignored.
pub(crate) fn collect_chars_value(drawings: Option<&Value>) -> BTreeSet<char> {
    let mut chars = BTreeSet::new();
    if let Some(drawings) = drawings {
        for group in ["silkscreen", "fabrication"] {
            for face in ["F", "B"] {
                let Some(items) = drawings
                    .get(group)
                    .and_then(|g| g.get(face))
                    .and_then(Value::as_array)
                else {
                    continue;
                };
                for item in items {
                    if item.get("type").and_then(Value::as_str) != Some("text") {
                        continue;
                    }
                    if let Some(text) = item.get("text").and_then(Value::as_str) {
                        chars.extend(text.chars().filter(|&c| c >= ' '));
                    }
                }
            }
        }
    }
    chars.insert(' ');
    chars
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ibom::{Drawing, Drawings, EdgesBbox, FaceLayers, Metadata, PcbData};
    use std::collections::BTreeMap;

    fn text(s: &str) -> Drawing {
        Drawing::Text {
            pos: [0.0, 0.0],
            text: s.to_owned(),
            height: 1.0,
            width: 1.0,
            justify: [0, 0],
            thickness: 0.1,
            attr: vec![],
            angle: 0.0,
            is_ref: 0,
        }
    }

    fn empty_pcbdata() -> PcbData {
        fn empty<T>() -> FaceLayers<Vec<T>> {
            FaceLayers {
                front: vec![],
                back: vec![],
            }
        }
        PcbData {
            drawings: Drawings {
                fabrication: empty(),
                silkscreen: empty(),
            },
            edges: vec![],
            edges_bbox: EdgesBbox {
                maxx: 0.0,
                maxy: 0.0,
                minx: 0.0,
                miny: 0.0,
            },
            font_data: BTreeMap::new(),
            footprints: vec![],
            metadata: Metadata {
                company: String::new(),
                date: String::new(),
                revision: String::new(),
                title: String::new(),
            },
            nets: vec![],
            tracks: empty(),
            zones: empty(),
            bom: None,
            ibom_version: None,
        }
    }

    #[test]
    fn collect_chars_value_matches_typed() {
        let mut p = empty_pcbdata();
        p.drawings.silkscreen.front = vec![text("AB")];
        p.drawings.fabrication.back = vec![text("α")];
        let value = serde_json::to_value(&p).expect("pcbdata Value");
        assert_eq!(
            collect_chars_value(value.get("drawings")),
            crate::stroke_font::chars_for_drawings(&p.drawings)
        );
        assert_eq!(collect_chars_value(None), BTreeSet::from([' ']));
    }
}
