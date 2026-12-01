//! 设置页「关于」里的 GitHub 徽章。
//!
//! 图标源 `assets/github.svg` = Primer Octicons `mark-github-16.svg`
//! (<https://github.com/primer/octicons>)，MIT，Copyright (c) 2026 GitHub Inc.
//! 构建前预渲染为 64×64 RGBA PNG 内置。运行时按明暗模式给白色剪影上纯黑 /
//! 纯白，保持 GitHub 商标允许的配色；不跟随主题色随意染色。

use std::sync::OnceLock;

use egui::{
    pos2, vec2, ColorImage, CornerRadius, CursorIcon, FontId, FontSelection, Rect, Response,
    TextWrapMode, TextureHandle, TextureOptions, Ui, Vec2, WidgetText,
};

use crate::theme::{
    current, github_mark_tint, pressed_fill, AccentChoice, FONT_BODY, ICON_REGULAR, RADIUS_FULL,
    SPACE_1, SPACE_2,
};

pub const REPO_URL: &str = "https://github.com/zyzy811/Silkbom";

/// 官方 Octicons 预渲染的白色剪影 + 透明背景，运行时只上纯黑 / 纯白。
const ICON_PNG: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/github.png"));

fn icon_image() -> &'static ColorImage {
    static ICON: OnceLock<ColorImage> = OnceLock::new();
    ICON.get_or_init(|| {
        let decoded = image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png)
            .expect("decode embedded GitHub icon")
            .to_rgba8();
        let (width, height) = decoded.dimensions();
        ColorImage::from_rgba_unmultiplied([width as usize, height as usize], decoded.as_raw())
    })
}

fn icon_texture(ui: &Ui) -> TextureHandle {
    ui.ctx().load_texture_cached(
        "silkbom-github-icon".to_owned(),
        ui.scope_id().with("github-icon"),
        icon_image().clone(),
        TextureOptions::LINEAR,
    )
}

fn paint_mark(ui: &Ui, tint: egui::Color32, rect: Rect) {
    ui.painter().image(
        icon_texture(ui).id(),
        rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        tint,
    );
}

/// 胶囊控件共用绘制：徽标与「检查更新」按钮同高、同圆角、同描边、同反馈。
fn capsule(ui: &mut Ui, accent: AccentChoice, text: impl Into<WidgetText>, mark: bool) -> Response {
    let palette = current(ui.ctx(), accent).palette;
    let galley = text.into().into_galley(
        ui,
        Some(TextWrapMode::Extend),
        f32::INFINITY,
        FontSelection::FontId(FontId::proportional(FONT_BODY)),
    );
    let icon_size = ICON_REGULAR;
    let icon_width = if mark { icon_size + SPACE_2 } else { 0.0 };
    let desired = Vec2::new(
        galley.size().x + icon_width + SPACE_1 * 2.0,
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
            egui::Stroke::new(1.0, palette.primary),
            egui::StrokeKind::Inside,
        );
        if response.is_pointer_button_down_on() {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(RADIUS_FULL as u8),
                pressed_fill(palette.primary),
            );
        }
        let text_x = if mark {
            let icon_rect = Rect::from_min_size(
                pos2(rect.min.x + SPACE_1, rect.center().y - icon_size / 2.0),
                vec2(icon_size, icon_size),
            );
            paint_mark(ui, github_mark_tint(ui.ctx()), icon_rect);
            icon_rect.max.x + SPACE_1
        } else {
            rect.min.x + SPACE_1
        };
        ui.painter().galley(
            pos2(text_x, rect.center().y - galley.size().y / 2.0),
            galley,
            palette.text,
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// 画一个可点击的 GitHub 徽章；调用方负责在 clicked 时打开 `REPO_URL`。
pub fn badge(ui: &mut Ui, accent: AccentChoice, text: impl Into<WidgetText>) -> Response {
    capsule(ui, accent, text, true)
}

/// 与徽标同款同高的胶囊按钮，供「检查更新」等关于页次级操作使用。
pub fn pill_button(ui: &mut Ui, accent: AccentChoice, text: impl Into<WidgetText>) -> Response {
    capsule(ui, accent, text, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_icon_is_a_transparent_white_silhouette() {
        let image = icon_image();
        assert_eq!(image.width(), 64);
        assert_eq!(image.height(), 64);
        let solid: Vec<_> = image.pixels.iter().filter(|p| p.a() > 200).collect();
        assert!(
            solid.len() > 500,
            "icon looks empty: {} solid pixels",
            solid.len()
        );
        assert!(
            solid
                .iter()
                .all(|p| p.r() > 250 && p.g() > 250 && p.b() > 250),
            "icon must be a white silhouette before tinting"
        );
        assert_eq!(
            image.pixels[0].a(),
            0,
            "icon must have a transparent corner"
        );
    }

    #[test]
    fn icon_source_is_upstream_octicons_mark() {
        let svg = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/github.svg"));
        assert!(
            svg.contains("M6.766 11.328c-2.063-.25-3.516-1.734-3.516-3.656"),
            "github.svg must stay the official Primer Octicons mark-github path"
        );
    }

    #[test]
    fn repo_url_matches_the_html_badge_target() {
        assert_eq!(REPO_URL, "https://github.com/zyzy811/Silkbom");
    }
}
