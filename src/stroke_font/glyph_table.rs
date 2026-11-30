//! Raw KiCad newstroke glyph decoder. Pure/stateless: `&str` in,
//! `GlyphOutline` out. All glyph data lives in `full_glyphs`; this module
//! only decodes one glyph string. No cache, no global state.

pub(crate) const SCALE: f64 = 1.0 / 21.0;
pub(crate) const FONT_OFFSET: i32 = -10;

/// Decoded glyph: advance width plus polylines, in font units.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GlyphOutline {
    pub(crate) advance: f64,
    pub(crate) strokes: Vec<Vec<(f64, f64)>>,
}

/// Decode one raw KiCad glyph string into font-unit polylines.
/// Pure: no cache and no state; the caller selects the glyph string.
pub(crate) fn decode_glyph_raw(src: &str) -> GlyphOutline {
    let src = src.as_bytes();
    let mut lines: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut line: Vec<(f64, f64)> = Vec::new();
    let mut glyph_x = 0.0;
    let mut glyph_w = 0.0;
    let mut i = 0;
    while i + 1 < src.len() {
        let a = src[i] as i32;
        let b = src[i + 1] as i32;
        if i == 0 {
            glyph_x = (a - 'R' as i32) as f64 * SCALE;
            glyph_w = (b - a) as f64 * SCALE;
        } else if a == ' ' as i32 && b == 'R' as i32 {
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
        } else {
            line.push((
                (a - 'R' as i32) as f64 * SCALE - glyph_x,
                (b - 'R' as i32 + FONT_OFFSET) as f64 * SCALE,
            ));
        }
        i += 2;
    }
    if !line.is_empty() {
        lines.push(line);
    }
    GlyphOutline {
        advance: glyph_w,
        strokes: lines,
    }
}
