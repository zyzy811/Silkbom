//! 设置页「关于」里的 GitHub 徽章。
//!
//! SVG 图标直接复用 HTML 模板 `assets/ibom/ibom.html` 中关于区的 GitHub path；
//! egui 没有 SVG loader，这里把 path  flatten 成多边形交给 painter 填充，
//! 避免引入 resvg/egui_extras 等新依赖，也不会出现两套图标路径。

use std::sync::OnceLock;

use egui::{
    pos2, vec2, CornerRadius, CursorIcon, FontId, FontSelection, Pos2, Rect, Response, Shape,
    Stroke, StrokeKind, TextWrapMode, Ui, Vec2, WidgetText,
};
use epaint::PathShape;

use crate::theme::{current, AccentChoice, FONT_SMALL, ICON_ROW, RADIUS_FULL, SPACE_1, SPACE_2};

pub const REPO_URL: &str = "https://github.com/zyzy811/Silkbom";

/// 与 HTML 关于区上游链接完全相同的 GitHub 图标 path（viewBox 1024×1024）。
const SVG_PATH: &str = "M511.6 76.3C264.3 76.2 64 276.4 64 523.5 64 718.9 189.3 885 363.8 946c23.5 5.9 19.9-10.8 19.9-22.2v-77.5c-135.7 15.9-141.2-73.9-150.3-88.9C215 726 171.5 718 184.5 703c30.9-15.9 62.4 4 98.9 57.9 26.4 39.1 77.9 32.5 104 26 5.7-23.5 17.9-44.5 34.7-60.8-140.6-25.2-199.2-111-199.2-213 0-49.5 16.3-95 48.3-131.7-20.4-60.5 1.9-112.3 4.9-120 58.1-5.2 118.5 41.6 123.2 45.3 33-8.9 70.7-13.6 112.9-13.6 42.4 0 80.2 4.9 113.5 13.9 11.3-8.6 67.3-48.8 121.3-43.9 2.9 7.7 24.7 58.3 5.5 118 32.4 36.8 48.9 82.7 48.9 132.3 0 102.2-59 188.1-200 212.9a127.5 127.5 0 0 1 38.1 91v112.5c.8 9 0 17.9 15 17.9 177.1-59.7 304.6-227 304.6-424.1 0-247.2-200.4-447.3-447.5-447.3z";

const CURVE_STEPS: usize = 14;
static ICON_POINTS: OnceLock<Vec<Pos2>> = OnceLock::new();

#[derive(Clone, Copy)]
enum Token {
    Command(char),
    Number(f32),
}

fn tokenize(path: &str) -> Vec<Token> {
    let bytes = path.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b' ' | b'\t' | b'\r' | b'\n' | b',' => i += 1,
            c if c.is_ascii_alphabetic() => {
                out.push(Token::Command(c as char));
                i += 1;
            }
            _ => {
                let start = i;
                if matches!(bytes[i], b'+' | b'-') {
                    i += 1;
                }
                let mut exponent = false;
                while i < bytes.len() {
                    let ch = bytes[i];
                    if ch.is_ascii_digit() || ch == b'.' {
                        i += 1;
                    } else if matches!(ch, b'e' | b'E') {
                        exponent = true;
                        i += 1;
                    } else if exponent && matches!(ch, b'+' | b'-') {
                        exponent = false;
                        i += 1;
                    } else {
                        break;
                    }
                }
                let value = std::str::from_utf8(&bytes[start..i])
                    .expect("ASCII path number")
                    .parse::<f32>()
                    .expect("valid SVG number");
                out.push(Token::Number(value));
            }
        }
    }
    out
}

fn next_number(tokens: &[Token], i: &mut usize) -> Option<f32> {
    match tokens.get(*i) {
        Some(Token::Number(value)) => {
            *i += 1;
            Some(*value)
        }
        _ => None,
    }
}

fn relative(current: (f32, f32), x: f32, y: f32, relative: bool) -> (f32, f32) {
    if relative {
        (current.0 + x, current.1 + y)
    } else {
        (x, y)
    }
}

fn cubic(
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
    out: &mut Vec<(f32, f32)>,
) {
    for step in 1..=CURVE_STEPS {
        let t = step as f32 / CURVE_STEPS as f32;
        let u = 1.0 - t;
        out.push((
            u * u * u * p0.0 + 3.0 * u * u * t * p1.0 + 3.0 * u * t * t * p2.0 + t * t * t * p3.0,
            u * u * u * p0.1 + 3.0 * u * u * t * p1.1 + 3.0 * u * t * t * p2.1 + t * t * t * p3.1,
        ));
    }
}

fn angle(x: f32, y: f32) -> f32 {
    y.atan2(x)
}

/// SVG 椭圆弧的 endpoint → center 转换；当前 path 只用到 small-arc/sweep=1。
fn arc(
    from: (f32, f32),
    rx: f32,
    ry: f32,
    rotation_deg: f32,
    large: bool,
    sweep: bool,
    to: (f32, f32),
    out: &mut Vec<(f32, f32)>,
) {
    if from == to || rx == 0.0 || ry == 0.0 {
        out.push(to);
        return;
    }
    let phi = rotation_deg.to_radians();
    let (cos_phi, sin_phi) = (phi.cos(), phi.sin());
    let dx = (from.0 - to.0) / 2.0;
    let dy = (from.1 - to.1) / 2.0;
    let x1 = cos_phi * dx + sin_phi * dy;
    let y1 = -sin_phi * dx + cos_phi * dy;
    let mut rx = rx.abs();
    let mut ry = ry.abs();
    let lambda = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry);
    if lambda > 1.0 {
        let scale = lambda.sqrt();
        rx *= scale;
        ry *= scale;
    }
    let sign = if large == sweep { -1.0 } else { 1.0 };
    let numerator = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let denominator = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let coef = sign * (numerator / denominator).max(0.0).sqrt();
    let cx1 = coef * rx * y1 / ry;
    let cy1 = -coef * ry * x1 / rx;
    let center = (
        cos_phi * cx1 - sin_phi * cy1 + (from.0 + to.0) / 2.0,
        sin_phi * cx1 + cos_phi * cy1 + (from.1 + to.1) / 2.0,
    );
    let theta1 = angle((x1 - cx1) / rx, (y1 - cy1) / ry);
    let mut delta = angle((-x1 - cx1) / rx, (-y1 - cy1) / ry) - theta1;
    if !sweep && delta > 0.0 {
        delta -= std::f32::consts::TAU;
    } else if sweep && delta < 0.0 {
        delta += std::f32::consts::TAU;
    }
    for step in 1..=CURVE_STEPS {
        let theta = theta1 + delta * step as f32 / CURVE_STEPS as f32;
        let ex = rx * theta.cos();
        let ey = ry * theta.sin();
        out.push((
            center.0 + cos_phi * ex - sin_phi * ey,
            center.1 + sin_phi * ex + cos_phi * ey,
        ));
    }
}

fn parse_svg_path() -> Vec<(f32, f32)> {
    let tokens = tokenize(SVG_PATH);
    let mut i = 0;
    let mut current = (0.0_f32, 0.0_f32);
    let mut start = current;
    let mut points = Vec::new();

    while i < tokens.len() {
        let Token::Command(command) = tokens[i] else {
            i += 1;
            continue;
        };
        i += 1;
        match command {
            'M' | 'm' => {
                while let (Some(x), Some(y)) =
                    (next_number(&tokens, &mut i), next_number(&tokens, &mut i))
                {
                    current = (x, y);
                    start = current;
                    points.push(current);
                }
            }
            'L' | 'l' => {
                while let (Some(x), Some(y)) =
                    (next_number(&tokens, &mut i), next_number(&tokens, &mut i))
                {
                    current = relative(current, x, y, command == 'l');
                    points.push(current);
                }
            }
            'H' | 'h' => {
                while let Some(x) = next_number(&tokens, &mut i) {
                    current.0 = if command == 'h' { current.0 + x } else { x };
                    points.push(current);
                }
            }
            'V' | 'v' => {
                while let Some(y) = next_number(&tokens, &mut i) {
                    current.1 = if command == 'v' { current.1 + y } else { y };
                    points.push(current);
                }
            }
            'C' | 'c' => loop {
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                    next_number(&tokens, &mut i),
                    next_number(&tokens, &mut i),
                    next_number(&tokens, &mut i),
                    next_number(&tokens, &mut i),
                    next_number(&tokens, &mut i),
                    next_number(&tokens, &mut i),
                ) else {
                    break;
                };
                let relative_mode = command == 'c';
                let p1 = relative(current, x1, y1, relative_mode);
                let p2 = relative(current, x2, y2, relative_mode);
                let p3 = relative(current, x, y, relative_mode);
                cubic(current, p1, p2, p3, &mut points);
                current = p3;
            },
            'A' | 'a' => loop {
                let (
                    Some(rx),
                    Some(ry),
                    Some(rotation),
                    Some(large),
                    Some(sweep),
                    Some(x),
                    Some(y),
                ) = (
                    next_number(&tokens, &mut i),
                    next_number(&tokens, &mut i),
                    next_number(&tokens, &mut i),
                    next_number(&tokens, &mut i),
                    next_number(&tokens, &mut i),
                    next_number(&tokens, &mut i),
                    next_number(&tokens, &mut i),
                )
                else {
                    break;
                };
                let end = relative(current, x, y, command == 'a');
                arc(
                    current,
                    rx,
                    ry,
                    rotation,
                    large != 0.0,
                    sweep != 0.0,
                    end,
                    &mut points,
                );
                current = end;
            },
            'Z' | 'z' => {
                current = start;
                points.push(current);
            }
            _ => {}
        }
    }
    points
}

fn icon_points() -> &'static [Pos2] {
    ICON_POINTS.get_or_init(|| {
        let raw = parse_svg_path();
        let min_x = raw.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
        let min_y = raw.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
        let max_x = raw.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);
        let max_y = raw.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
        let size = (max_x - min_x).max(max_y - min_y);
        let offset_x = (size - (max_x - min_x)) / 2.0;
        let offset_y = (size - (max_y - min_y)) / 2.0;
        raw.iter()
            .map(|p| {
                pos2(
                    (p.0 - min_x + offset_x) / size,
                    (p.1 - min_y + offset_y) / size,
                )
            })
            .collect()
    })
}

fn paint_mark(ui: &Ui, accent: AccentChoice, rect: Rect) {
    let palette = current(ui.ctx(), accent).palette;
    let points = icon_points()
        .iter()
        .map(|p| {
            pos2(
                rect.min.x + p.x * rect.width(),
                rect.min.y + p.y * rect.height(),
            )
        })
        .collect();
    ui.painter().add(Shape::Path(PathShape {
        points,
        closed: true,
        fill: palette.text,
        stroke: Stroke::NONE.into(),
    }));
}

/// 画一个可点击的 GitHub 徽章；调用方负责在 clicked 时打开 `REPO_URL`。
pub fn badge(ui: &mut Ui, accent: AccentChoice, text: impl Into<WidgetText>) -> Response {
    let palette = current(ui.ctx(), accent).palette;
    let galley = text.into().into_galley(
        ui,
        Some(TextWrapMode::Extend),
        f32::INFINITY,
        FontSelection::FontId(FontId::proportional(FONT_SMALL)),
    );
    let icon_size = ICON_ROW;
    let desired = Vec2::new(
        galley.size().x + icon_size + SPACE_2 + SPACE_1 * 2.0,
        galley.size().y + SPACE_2,
    );
    let (rect, response) = ui.allocate_exact_size(desired, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if response.hovered() {
            palette.primary_soft
        } else {
            palette.card
        };
        ui.painter().rect(
            rect,
            CornerRadius::same(RADIUS_FULL as u8),
            fill,
            Stroke::new(1.0, palette.primary),
            StrokeKind::Inside,
        );
        let icon_rect = Rect::from_min_size(
            pos2(rect.min.x + SPACE_1, rect.center().y - icon_size / 2.0),
            vec2(icon_size, icon_size),
        );
        paint_mark(ui, accent, icon_rect);
        ui.painter().galley(
            pos2(
                icon_rect.max.x + SPACE_1,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            palette.text,
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_path_is_flattened_into_a_normalized_silhouette() {
        let points = icon_points();
        assert!(points.len() > 100, "too few path points: {}", points.len());
        assert!(points
            .iter()
            .all(|p| (0.0..=1.0).contains(&p.x) && (0.0..=1.0).contains(&p.y)));
        let width = points.iter().map(|p| p.x).fold(0.0_f32, f32::max)
            - points.iter().map(|p| p.x).fold(1.0_f32, f32::min);
        assert!(width > 0.9, "github icon collapsed: {width}");
    }

    #[test]
    fn repo_url_matches_the_html_badge_target() {
        assert_eq!(REPO_URL, "https://github.com/zyzy811/Silkbom");
    }
}
