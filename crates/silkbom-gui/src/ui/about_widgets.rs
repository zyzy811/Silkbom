//! 设置页「关于」里的仓库图标与胶囊控件。
//!
//! GitHub 图标源 `assets/github.svg` = Primer Octicons `mark-github-16.svg`
//! (<https://github.com/primer/octicons>)，MIT，Copyright (c) 2026 GitHub Inc。
//! Gitee 图标源 `assets/gitee.svg` = Simple Icons Gitee，CC0。
//! 构建前预渲染为 64×64 RGBA PNG 内置；运行时按需上色，不跟随主题色随意染色。

use std::sync::OnceLock;

use egui::{
    pos2, vec2, Color32, ColorImage, CornerRadius, CursorIcon, FontId, FontSelection, Rect,
    Response, TextWrapMode, TextureHandle, TextureOptions, Ui, Vec2, WidgetText,
};

use crate::theme::{
    current, gitee_mark_tint, github_mark_tint, pressed_fill, AccentChoice, FONT_BODY,
    ICON_REGULAR, RADIUS_FULL, SPACE_1, SPACE_2,
};

/// GitHub 仓库地址，保留旧名供既有调用方使用。
pub const REPO_URL: &str = "https://github.com/zyzy811/Silkbom";
/// Gitee 镜像仓库地址。
pub const GITEE_REPO_URL: &str = "https://gitee.com/zy811/Silkbom";

const GITHUB_ICON_PNG: &[u8] =
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/github.png"));
const GITEE_ICON_PNG: &[u8] =
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/gitee.png"));

/// 关于页可点击的仓库图标。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repo {
    Gitee,
    GitHub,
}

impl Repo {
    fn png(self) -> &'static [u8] {
        match self {
            Self::Gitee => GITEE_ICON_PNG,
            Self::GitHub => GITHUB_ICON_PNG,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Gitee => "gitee",
            Self::GitHub => "github",
        }
    }

    pub fn url(self) -> &'static str {
        match self {
            Self::Gitee => GITEE_REPO_URL,
            Self::GitHub => REPO_URL,
        }
    }

    fn tint(self, ctx: &egui::Context) -> Color32 {
        match self {
            Self::Gitee => gitee_mark_tint(ctx),
            Self::GitHub => github_mark_tint(ctx),
        }
    }
}

fn icon_image(repo: Repo) -> &'static ColorImage {
    static GITHUB: OnceLock<ColorImage> = OnceLock::new();
    static GITEE: OnceLock<ColorImage> = OnceLock::new();
    let slot = match repo {
        Repo::GitHub => &GITHUB,
        Repo::Gitee => &GITEE,
    };
    slot.get_or_init(|| {
        let decoded = image::load_from_memory_with_format(repo.png(), image::ImageFormat::Png)
            .expect("decode embedded repository icon")
            .to_rgba8();
        let (width, height) = decoded.dimensions();
        ColorImage::from_rgba_unmultiplied([width as usize, height as usize], decoded.as_raw())
    })
}

fn icon_texture(ui: &Ui, repo: Repo) -> TextureHandle {
    ui.ctx().load_texture_cached(
        format!("silkbom-{}-icon", repo.key()),
        ui.scope_id().with(format!("{}-icon", repo.key())),
        icon_image(repo).clone(),
        TextureOptions::LINEAR,
    )
}

fn paint_mark(ui: &Ui, repo: Repo, rect: Rect) {
    ui.painter().image(
        icon_texture(ui, repo).id(),
        rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        repo.tint(ui.ctx()),
    );
}

fn body_line_height(ui: &Ui) -> f32 {
    WidgetText::from(" ")
        .into_galley(
            ui,
            Some(TextWrapMode::Extend),
            f32::INFINITY,
            FontSelection::FontId(FontId::proportional(FONT_BODY)),
        )
        .size()
        .y
}

/// 胶囊控件共用绘制：徽标、仓库图标按钮与「检查更新」按钮同高、同圆角、同反馈。
fn capsule(
    ui: &mut Ui,
    accent: AccentChoice,
    text: Option<WidgetText>,
    mark: Option<Repo>,
    enabled: bool,
) -> Response {
    let palette = current(ui.ctx(), accent).palette;
    let galley = text.map(|t| {
        t.into_galley(
            ui,
            Some(TextWrapMode::Extend),
            f32::INFINITY,
            FontSelection::FontId(FontId::proportional(FONT_BODY)),
        )
    });
    let height = galley
        .as_ref()
        .map(|g| g.size().y)
        .unwrap_or_else(|| body_line_height(ui))
        + SPACE_2;
    let icon_width = if mark.is_some() {
        ICON_REGULAR + SPACE_2
    } else {
        0.0
    };
    let width = galley
        .as_ref()
        .map(|g| g.size().x + icon_width + SPACE_1 * 2.0)
        .unwrap_or(height);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if !enabled {
            palette.card
        } else if response.hovered() {
            palette.primary_soft
        } else {
            palette.card
        };
        let border = if enabled {
            palette.primary
        } else {
            palette.divider
        };
        ui.painter().rect(
            rect,
            CornerRadius::same(RADIUS_FULL as u8),
            fill,
            egui::Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
        if enabled && response.is_pointer_button_down_on() {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(RADIUS_FULL as u8),
                pressed_fill(palette.primary),
            );
        }
        let text_x = if let Some(repo) = mark {
            let icon_rect = Rect::from_min_size(
                pos2(rect.min.x + SPACE_1, rect.center().y - ICON_REGULAR / 2.0),
                vec2(ICON_REGULAR, ICON_REGULAR),
            );
            paint_mark(ui, repo, icon_rect);
            icon_rect.max.x + SPACE_1
        } else {
            rect.min.x + SPACE_1
        };
        if let Some(galley) = galley {
            let color = if enabled {
                palette.text
            } else {
                palette.text_muted
            };
            ui.painter().galley(
                pos2(text_x, rect.center().y - galley.size().y / 2.0),
                galley,
                color,
            );
        }
    }
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// 仅图标的仓库按钮；调用方负责在 clicked 时打开 [`Repo::url`]。
pub fn icon_button(ui: &mut Ui, accent: AccentChoice, repo: Repo) -> Response {
    capsule(ui, accent, None, Some(repo), true)
}

/// 与仓库图标按钮同款同高的胶囊按钮；禁用时仍有 Response，但调用方应忽略点击。
pub fn pill_button_with(
    ui: &mut Ui,
    accent: AccentChoice,
    text: impl Into<WidgetText>,
    enabled: bool,
) -> Response {
    capsule(ui, accent, Some(text.into()), None, enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_white_silhouette(image: &ColorImage) {
        assert_eq!(image.width(), 64);
        assert_eq!(image.height(), 64);
        // ColorImage 按预乘 alpha 存像素：实心部分才是纯白，
        // 半透明边缘 RGB 随 alpha 降低是正常的抗锯齿。
        let solid: Vec<_> = image.pixels.iter().filter(|p| p.a() == 255).collect();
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
        assert!(
            image
                .pixels
                .iter()
                .all(|p| p.r() == p.g() && p.g() == p.b() && p.r() <= p.a()),
            "icon must stay neutral and premultiplied"
        );
        assert_eq!(
            image.pixels[0].a(),
            0,
            "icon must have a transparent corner"
        );
    }

    #[test]
    fn embedded_github_icon_is_a_transparent_white_silhouette() {
        assert_white_silhouette(icon_image(Repo::GitHub));
    }

    #[test]
    fn embedded_gitee_icon_is_a_transparent_white_silhouette() {
        assert_white_silhouette(icon_image(Repo::Gitee));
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
    fn gitee_icon_source_is_simple_icons_gitee() {
        let svg = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/gitee.svg"));
        assert!(
            svg.contains("M11.984 0A12 12 0 0 0 0 12"),
            "gitee.svg must stay the Simple Icons Gitee path"
        );
    }

    #[test]
    fn repo_urls_match_the_badge_targets() {
        assert_eq!(Repo::GitHub.url(), "https://github.com/zyzy811/Silkbom");
        assert_eq!(Repo::Gitee.url(), "https://gitee.com/zy811/Silkbom");
    }
}
