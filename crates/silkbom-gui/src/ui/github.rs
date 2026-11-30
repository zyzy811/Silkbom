//! 设置页「关于」里的 GitHub 徽章。
//!
//! 图标源 `assets/github.svg`（阿里巴巴矢量图标库的路径），构建前预渲染为
//! 64×64 RGBA PNG 内置。运行时只解码一张小纹理，白色像素用 tint 跟随当前
//! 主题文字色；不再在 Rust 侧手写 SVG 路径 flatten，避免轮廓失真。

use std::sync::OnceLock;

use egui::{
    pos2, vec2, Color32, ColorImage, CornerRadius, CursorIcon, FontId, FontSelection, Rect,
    Response, TextWrapMode, TextureHandle, TextureOptions, Ui, Vec2, WidgetText,
};

use crate::theme::{current, AccentChoice, FONT_BODY, ICON_REGULAR, RADIUS_FULL, SPACE_1, SPACE_2};

pub const REPO_URL: &str = "https://github.com/zyzy811/Silkbom";

/// 白色图标 + 透明背景，便于按主题 tint。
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

fn paint_mark(ui: &Ui, tint: Color32, rect: Rect) {
    ui.painter().image(
        icon_texture(ui).id(),
        rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        tint,
    );
}

/// 画一个可点击的 GitHub 徽章；调用方负责在 clicked 时打开 `REPO_URL`。
pub fn badge(ui: &mut Ui, accent: AccentChoice, text: impl Into<WidgetText>) -> Response {
    let palette = current(ui.ctx(), accent).palette;
    let galley = text.into().into_galley(
        ui,
        Some(TextWrapMode::Extend),
        f32::INFINITY,
        FontSelection::FontId(FontId::proportional(FONT_BODY)),
    );
    let icon_size = ICON_REGULAR;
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
            egui::Stroke::new(1.0, palette.primary),
            egui::StrokeKind::Inside,
        );
        let icon_rect = Rect::from_min_size(
            pos2(rect.min.x + SPACE_1, rect.center().y - icon_size / 2.0),
            vec2(icon_size, icon_size),
        );
        paint_mark(ui, palette.text, icon_rect);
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
    fn embedded_icon_is_a_transparent_rgba_silhouette() {
        let image = icon_image();
        assert_eq!(image.width(), 64);
        assert_eq!(image.height(), 64);
        let solid = image.pixels.iter().filter(|p| p.a() > 200).count();
        assert!(solid > 500, "icon looks empty: {solid} solid pixels");
        assert_eq!(
            image.pixels[0].a(),
            0,
            "icon must have a transparent corner"
        );
    }

    #[test]
    fn repo_url_matches_the_html_badge_target() {
        assert_eq!(REPO_URL, "https://github.com/zyzy811/Silkbom");
    }
}
