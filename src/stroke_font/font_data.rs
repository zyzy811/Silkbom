//! Glyph data assembly from the single full table. Both `.ibom.json` and the
//! inlined HTML `pcbdata` use the same upstream contract: only the characters
//! actually drawn on the board, never a fixed ASCII table.

use std::collections::{BTreeMap, BTreeSet};

use crate::ibom::{Drawing, Drawings, Glyph};
use crate::stroke_font::full_glyphs::decode_glyph;
use crate::stroke_font::glyph_table::GlyphOutline;

/// Convert one decoded outline into the IBOM `Glyph` schema. Single conversion
/// point for every generated `font_data` entry.
pub(crate) fn glyph_to_ibom(g: &GlyphOutline) -> Glyph {
    let polylines: Vec<Vec<[f64; 2]>> = g
        .strokes
        .iter()
        .map(|line| line.iter().map(|&(x, y)| [x, y]).collect())
        .collect();
    Glyph {
        w: g.advance,
        l: polylines,
    }
}

/// Build an HTML/JSON `font_data` subset for exactly the characters supplied.
/// Codepoints covered by the full table decode normally; anything else (CJK,
/// astral planes, future extensions) maps to the `?` outline while the
/// original character remains the key, so the front-end can find every glyph
/// it is handed. `BTreeMap` keeps key order deterministic.
pub fn font_data_for_chars(chars: impl Iterator<Item = char>) -> BTreeMap<String, Glyph> {
    let fallback = decode_glyph('?' as u32).expect("'?' must exist in the full font table");
    chars
        .map(|c| {
            let outline = decode_glyph(c as u32).unwrap_or_else(|| fallback.clone());
            (c.to_string(), glyph_to_ibom(&outline))
        })
        .collect()
}

/// Characters the stroke font must render: every `Drawing::Text` string plus
/// a guaranteed space. This mirrors upstream `FontParser.parse_font_for_string`:
/// control characters are ignored, and tab/overline width reads `glyph(' ')`
/// even when no text drawing contains a space. BOM/metadata are DOM/CSS, not
/// stroke-font text.
pub fn chars_for_drawings(drawings: &Drawings) -> BTreeSet<char> {
    let mut chars = BTreeSet::new();
    for face in [
        &drawings.silkscreen.front,
        &drawings.silkscreen.back,
        &drawings.fabrication.front,
        &drawings.fabrication.back,
    ] {
        for item in face {
            if let Drawing::Text { text, .. } = item {
                chars.extend(text.chars().filter(|&c| c >= ' '));
            }
        }
    }
    chars.insert(' ');
    chars
}

/// On-demand `pcbdata.font_data` for a board's drawings — the IBOM contract
/// (`DATAFORMAT.md`): parsed stroke data for characters used on the pcb.
pub fn font_data_for_drawings(drawings: &Drawings) -> BTreeMap<String, Glyph> {
    font_data_for_chars(chars_for_drawings(drawings).into_iter())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_data_for_chars_hits_and_falls_back() {
        let subset = font_data_for_chars(['α', '中'].into_iter());
        assert_eq!(subset.len(), 2);
        let question = glyph_to_ibom(&decode_glyph('?' as u32).unwrap());
        let alpha = glyph_to_ibom(&decode_glyph(0x03B1).unwrap());
        assert_eq!((subset["α"].w, &subset["α"].l), (alpha.w, &alpha.l));
        assert_eq!(
            (subset["中"].w, &subset["中"].l),
            (question.w, &question.l),
            "missing glyph must use '?' outline"
        );
        assert!(
            !subset.contains_key("?"),
            "fallback must keep the original key"
        );
    }
}
