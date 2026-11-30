//! KiCad/IBOM newstroke font support.
//!
//! Text drawings are emitted as `text` + `pcbdata.font_data` and rasterized by
//! the browser (`render.js`), exactly like upstream InteractiveHtmlBom. The
//! full 11232-entry table is embedded once and decoded on demand; only the
//! characters actually used by a board are written to `font_data`, with the
//! `?` outline as fallback for codepoints the table cannot render.
//!
//! Glyph strings are compact 2-char coordinate pairs:
//! - first pair: `(glyph_start_x, glyph_width)` in font units
//! - `" R"` pair: stroke break (new polyline)
//! - other pairs: point `(x, y)` in font units
//!
//! Font units decode as `(byte - 'R') / 21`, with a -10 unit Y offset — a
//! faithful port of `fontparser.py::parse_font_char`.
//!
//! Layout:
//! - `glyph_table`: stateless decoder (`GlyphOutline`, `decode_glyph_raw`)
//! - `full_glyphs`: generated IBOM 11232-entry blob + u32 offsets
//! - `font_data`: on-demand subset assembly for JSON and HTML
//! - `projection`: x30 text → svgpath projection (regression oracle only)

mod font_data;
mod full_glyphs;
mod glyph_table;
mod projection;

pub use font_data::{chars_for_drawings, font_data_for_chars, font_data_for_drawings};
pub use projection::{from_x30, project_text_svgpath, TextAlign, TextPlacement};
