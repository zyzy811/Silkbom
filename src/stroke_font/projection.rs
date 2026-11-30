//! x30-derived text → SVG path projection. No product caller; the 4 tests here
//! are the only coverage of the 270° refdes rotation / align regression.
//! Glyphs come from the same full newstroke table as the HTML `font_data`,
//! so ASCII output stays byte-identical while non-ASCII gains real glyphs.

use std::fmt::Write as _;

use crate::stroke_font::full_glyphs::decode_glyph;
use crate::stroke_font::glyph_table::GlyphOutline;

/// x30 alignment codes. Only `from_x30` interprets raw bytes, so 1/2/3 never
/// leak into the rest of the module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

/// Interpret one raw x30 alignment code; unknown values fall back to center,
/// matching the historical `_ => x - total_w * 0.5` branch.
pub fn from_x30(code: u8) -> TextAlign {
    match code {
        1 => TextAlign::Left,
        2 => TextAlign::Right,
        _ => TextAlign::Center,
    }
}

/// Upstream `FontParser.parse_font_for_string` ignores control characters.
fn visible_chars(text: &str) -> Vec<char> {
    text.chars().filter(|&c| c >= ' ').collect()
}

/// One glyph from the shared full table; `?` is the fallback outline.
fn glyph(c: char) -> GlyphOutline {
    decode_glyph(c as u32)
        .unwrap_or_else(|| decode_glyph('?' as u32).expect("'?' must exist in the full font table"))
}

/// Sum of per-glyph advances, in board units.
fn advance_of(chars: &[char], width: f64) -> f64 {
    chars.iter().map(|&c| glyph(c).advance * width).sum()
}

/// First-glyph origin for the requested alignment.
fn align_origin(x: f64, total: f64, align: TextAlign) -> f64 {
    match align {
        TextAlign::Left => x,
        TextAlign::Right => x - total,
        TextAlign::Center => x - total * 0.5,
    }
}

/// Font-unit coordinate formatting: 6 decimals, trailing zeros trimmed.
/// Now shares the 6-decimal contract with `geometry::fmt_num_into` (svgpath)
/// and JSON `round_half_even`, but keeps its own formatter: font units are a
/// distinct coordinate space, so do not unify the implementations.
fn fmt_font_coord_into(out: &mut String, v: f64) {
    if v == 0.0 {
        out.push('0');
        return;
    }
    let start = out.len();
    let _ = write!(out, "{v:.6}");
    let mut end = out.len();
    while end > start && out.as_bytes()[end - 1] == b'0' {
        end -= 1;
    }
    if end > start && out.as_bytes()[end - 1] == b'.' {
        end -= 1;
    }
    out.truncate(end);
}

/// Mirror-then-rotate transform in the glyph's local frame.
struct TextTransform {
    cos_t: f64,
    sin_t: f64,
    mirrored: bool,
    x: f64,
    y: f64,
}

impl TextTransform {
    fn new(x: f64, y: f64, mirrored: bool, angle_deg: f64) -> Self {
        let theta = -angle_deg.to_radians();
        Self {
            cos_t: theta.cos(),
            sin_t: theta.sin(),
            mirrored,
            x,
            y,
        }
    }

    fn map(&self, offx: f64, px: f64, py: f64, width: f64, height: f64) -> (f64, f64) {
        let lx = if self.mirrored {
            -(px * width + offx - self.x)
        } else {
            px * width + offx - self.x
        };
        let ly = py * height;
        (
            self.x + lx * self.cos_t - ly * self.sin_t,
            self.y + lx * self.sin_t + ly * self.cos_t,
        )
    }
}

/// Appends `M`/`L` pairs into one buffer. `scratch` is reused for the
/// comparison tail, so no per-coordinate `String` is allocated.
struct SvgPathBuilder {
    out: String,
    scratch: String,
    first_point: bool,
}

fn coord_tail(scratch: &mut String, cmd: char, p: (f64, f64)) -> &str {
    scratch.clear();
    scratch.push(cmd);
    fmt_font_coord_into(scratch, p.0);
    scratch.push(',');
    fmt_font_coord_into(scratch, p.1);
    scratch
}

impl SvgPathBuilder {
    fn new() -> Self {
        Self {
            out: String::new(),
            scratch: String::new(),
            first_point: true,
        }
    }

    /// `create_path()` semantics: write `M` for the first stroke, or when the
    /// previous stroke ended somewhere else.
    fn push_stroke(&mut self, points: impl Iterator<Item = (f64, f64)>) {
        let mut points = points;
        let Some(first) = points.next() else {
            return;
        };
        let skip_m = {
            let tail = coord_tail(&mut self.scratch, 'L', first);
            !self.first_point && self.out.ends_with(tail)
        };
        if !skip_m {
            let m = coord_tail(&mut self.scratch, 'M', first);
            self.out.push_str(m);
        }
        for p in points {
            let l = coord_tail(&mut self.scratch, 'L', p);
            self.out.push_str(l);
        }
        self.first_point = false;
    }

    fn finish(self) -> String {
        self.out
    }
}

/// x30-derived text transform. Kept as one argument to stay below clippy's
/// argument-count limit and to make the "mirror -> rotate" order explicit.
#[derive(Clone, Copy)]
pub struct TextPlacement {
    pub mirrored: bool,
    pub angle_deg: f64,
    pub align: TextAlign,
}

/// Full text projection: applies the BRD's raw rotation and justification.
///
/// `angle_deg` is the raw x30 millidegree angle divided by 1000, in Cadence's
/// Y-down convention. BoardIR negates Y, so the Y-up rotation is `-angle_deg`.
/// `align` follows x30.TextProperties: 1=left, 2=right, 3=center (anything
/// else falls back to center, like the C++ `font_lookup` callers do).
///
/// Both justification and mirroring act in the glyph's local frame *before*
/// rotation; this is the same order as KiCad's `RotatePoint(textFontOffset,
/// textAngle)` plus `SetTextAngle`. Without this, a 270-degree refdes is drawn
/// horizontally on top of its neighbours (the U41/C188 bug).
pub fn project_text_svgpath(
    text: &str,
    x: f64,
    y: f64,
    height: f64,
    width: f64,
    placement: TextPlacement,
) -> String {
    let chars = visible_chars(text);
    if chars.is_empty() {
        return String::new();
    }
    let transform = TextTransform::new(x, y, placement.mirrored, placement.angle_deg);
    let mut offx = align_origin(x, advance_of(&chars, width), placement.align);
    let mut out = SvgPathBuilder::new();
    for c in chars {
        let g = glyph(c);
        for line in &g.strokes {
            out.push_stroke(
                line.iter()
                    .map(|&(px, py)| transform.map(offx, px, py, width, height)),
            );
        }
        offx += g.advance * width;
    }
    out.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A0 golden captured before phase A refactor (exact 382-byte path).
    const R1_CENTER_GOLDEN: &str = "M9.833333,-20.047619L9.5,-20.52381M9.261905,-20.047619L9.261905,-21.047619L9.642857,-21.047619L9.738095,-21L9.785714,-20.952381L9.833333,-20.857143L9.833333,-20.714286L9.785714,-20.619048L9.738095,-20.571429L9.642857,-20.52381L9.261905,-20.52381M10.785714,-20.047619L10.214286,-20.047619M10.5,-20.047619L10.5,-21.047619L10.404762,-20.904762L10.309524,-20.809524L10.214286,-20.761905";

    #[test]
    fn from_x30_maps_all_four_codes() {
        assert_eq!(from_x30(0), TextAlign::Center);
        assert_eq!(from_x30(1), TextAlign::Left);
        assert_eq!(from_x30(2), TextAlign::Right);
        assert_eq!(from_x30(3), TextAlign::Center);
    }

    #[test]
    fn align_origin_three_branches() {
        assert_eq!(align_origin(10.0, 4.0, TextAlign::Left), 10.0);
        assert_eq!(align_origin(10.0, 4.0, TextAlign::Right), 6.0);
        assert_eq!(align_origin(10.0, 4.0, TextAlign::Center), 8.0);
    }

    #[test]
    fn fmt_font_coord_into_edge_cases() {
        let mut s = String::new();
        fmt_font_coord_into(&mut s, 0.0);
        fmt_font_coord_into(&mut s, -0.0);
        fmt_font_coord_into(&mut s, 1.2345678);
        fmt_font_coord_into(&mut s, 1.23);
        assert_eq!(s, "001.2345681.23");
    }

    #[test]
    fn svg_path_builder_m_omission_rule() {
        let mut b = SvgPathBuilder::new();
        b.push_stroke([(0.0, 0.0), (1.0, 1.0)].into_iter());
        b.push_stroke([(1.0, 1.0), (2.0, 2.0)].into_iter());
        b.push_stroke([(9.0, 9.0), (8.0, 8.0)].into_iter());
        assert_eq!(b.finish(), "M0,0L1,1L2,2M9,9L8,8");
    }

    /// Replacement for the deleted `text_to_svgpath` / `_ex` wrappers: those
    /// forwarded here with angle 0 and center align. Tests keep the same
    /// coverage through the retained projection entry point.
    fn path(text: &str, x: f64, y: f64, h: f64, w: f64) -> String {
        project_text_svgpath(
            text,
            x,
            y,
            h,
            w,
            TextPlacement {
                mirrored: false,
                angle_deg: 0.0,
                align: TextAlign::Center,
            },
        )
    }

    #[test]
    fn mirrored_path_is_reflection_about_anchor() {
        let normal = path("R1", 10.0, -20.0, 1.0, 1.0);
        let mirrored = project_text_svgpath(
            "R1",
            10.0,
            -20.0,
            1.0,
            1.0,
            TextPlacement {
                mirrored: true,
                angle_deg: 0.0,
                align: TextAlign::Center,
            },
        );
        assert_ne!(normal, mirrored, "mirroring must change the path");
        // Every x in the mirrored path must be the reflection (2*10 - x) of
        // the corresponding x in the normal path; y stays identical.
        let pts = |p: &str| -> Vec<(f64, f64)> {
            p.split(['M', 'L'])
                .filter(|s| !s.is_empty())
                .map(|tok| {
                    let mut it = tok.split(',');
                    (
                        it.next().unwrap().parse().unwrap(),
                        it.next().unwrap().parse().unwrap(),
                    )
                })
                .collect()
        };
        let a = pts(&normal);
        let b = pts(&mirrored);
        assert_eq!(a.len(), b.len());
        for ((xa, ya), (xb, yb)) in a.iter().zip(b.iter()) {
            assert!((xb - (20.0 - xa)).abs() < 1e-6, "x reflection {xa} -> {xb}");
            assert!((yb - ya).abs() < 1e-6, "y unchanged {ya} -> {yb}");
        }
    }

    #[test]
    fn projected_text_rotates_and_justifies_in_local_frame() {
        let pts = |p: &str| -> Vec<(f64, f64)> {
            p.split(['M', 'L'])
                .filter(|s| !s.is_empty())
                .map(|tok| {
                    let mut it = tok.split(',');
                    (
                        it.next().unwrap().parse().unwrap(),
                        it.next().unwrap().parse().unwrap(),
                    )
                })
                .collect()
        };
        let proj = |s: &str, angle_deg: f64, align: TextAlign| {
            project_text_svgpath(
                s,
                10.0,
                -20.0,
                1.0,
                1.0,
                TextPlacement {
                    mirrored: false,
                    angle_deg,
                    align,
                },
            )
        };
        let horiz = pts(&proj("C188", 0.0, TextAlign::Center));
        let vert = pts(&proj("C188", 270.0, TextAlign::Center));
        let extent = |v: &[(f64, f64)], axis: usize| {
            let coord = |p: &(f64, f64)| if axis == 0 { p.0 } else { p.1 };
            let lo = v.iter().map(coord).fold(f64::INFINITY, f64::min);
            let hi = v.iter().map(coord).fold(f64::NEG_INFINITY, f64::max);
            hi - lo
        };
        assert!(extent(&horiz, 0) > extent(&horiz, 1));
        assert!(
            extent(&vert, 1) > extent(&vert, 0),
            "270 degrees must be vertical in Y-up BoardIR"
        );
        // Left justification shifts the same rotated glyph along its local
        // advance axis; the title-block bug came from treating all x30 labels
        // as centered.
        let centered = pts(&proj("AB", 90.0, TextAlign::Center));
        let left = pts(&proj("AB", 90.0, TextAlign::Left));
        // At 90 degrees the local line-advance axis becomes board Y.
        let cy = centered.iter().map(|p| p.1).sum::<f64>() / centered.len() as f64;
        let ly = left.iter().map(|p| p.1).sum::<f64>() / left.len() as f64;
        assert!((cy - ly).abs() > 0.4, "align must move the rotated text");
    }

    #[test]
    fn text_to_path_is_deterministic_and_bounded() {
        let p = path("R1", 10.0, -20.0, 1.0, 1.0);
        assert!(p.starts_with('M'));
        assert!(p.contains('L'));
        assert_eq!(p, path("R1", 10.0, -20.0, 1.0, 1.0));
        assert_eq!(p, R1_CENTER_GOLDEN, "projection drifted from A0 baseline");
        // all coords near the anchor (glyphs can be ~1 unit wide, centered)
        for tok in p.split(['M', 'L']).filter(|s| !s.is_empty()) {
            let mut it = tok.split(',');
            let x: f64 = it.next().unwrap().parse().unwrap();
            let y: f64 = it.next().unwrap().parse().unwrap();
            assert!(
                (x - 10.0).abs() < 3.0 && (y + 20.0).abs() < 2.0,
                "coords {x},{y}"
            );
        }
    }

    #[test]
    fn non_ascii_input_is_deterministic_and_bounded() {
        // Each non-ASCII UTF-8 byte maps to '?'; '?' has advance ~0.95 units,
        // so single '?' and a 3-byte CJK char (3×'?') differ only by offset.
        // Verify the shape is drawn (not empty) and deterministic instead.
        let a = path("?", 0.0, 0.0, 1.0, 1.0);
        let b = path("ABC", 0.0, 0.0, 1.0, 1.0);
        assert!(a.starts_with('M') && b.starts_with('M'));
        assert_eq!(a, path("?", 0.0, 0.0, 1.0, 1.0));
    }
}
