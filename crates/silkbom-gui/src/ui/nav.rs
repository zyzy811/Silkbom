//! 左侧导航：可折叠为图标条；设置固定在底部；图标 tooltip 显示在右侧。
//!
//! 导航项自绘而不复用 elegance `Button`：后者把内容强制居中且按预设字号渲染，
//! 无法同时满足「展开左对齐铺满 / 收起左对齐 / 全部同字号」三条要求。

use super::{Page, SilkbomApp};
use crate::i18n::tr;
use crate::theme::{
    current, icon, AccentChoice, FONT_LABEL, ICON_NAV_COLLAPSED, ICON_REGULAR, RADIUS_MD, SPACE_2,
    SPACE_3,
};
use egui::{
    pos2, Align, CornerRadius, FontId, FontSelection, Layout, Rect, RectAlign, Response, RichText,
    Sense, Stroke, StrokeKind, TextWrapMode, Tooltip, Ui, Vec2, WidgetText,
};

/// 导航项统一高度；宽度取当前面板可用宽度，展开/收起都一致。
const NAV_ITEM_HEIGHT: f32 = 36.0;
/// 分隔线上下留白统一口径：一个 SPACE_2，而不是上下不同或过大。
const NAV_DIVIDER_GAP: f32 = SPACE_2;
/// 选中项左侧主题色指示条：宽度、高度占比、圆角、距左边缘。
/// 用「浅底 + 主题色竖条」代替整块主题色填充，是现代侧栏的通行做法。
const NAV_INDICATOR_WIDTH: f32 = 3.0;
const NAV_INDICATOR_HEIGHT_FRACTION: f32 = 0.5;
const NAV_INDICATOR_LEFT: f32 = 3.0;
pub const COLLAPSED_WIDTH: f32 = 52.0;
pub const EXPANDED_WIDTH: f32 = 180.0;
pub const EXPANDED_WIDTH_MAX: f32 = 260.0;

/// 返回是否请求切换折叠态；状态由 `ui::show` 统一写回 app。
pub fn show(app: &mut SilkbomApp, ui: &mut Ui, expanded: bool) -> bool {
    ui.add_space(SPACE_2);
    let toggle_label = if expanded {
        tr("common.collapse_nav")
    } else {
        tr("common.expand_nav")
    };
    let toggle = nav_item(
        ui,
        app.settings.accent,
        &toggle_label,
        icon::NAV_TOGGLE,
        false,
        expanded,
    );
    if !expanded {
        tooltip_right(&toggle, &toggle_label);
    }
    ui.add_space(NAV_DIVIDER_GAP);
    ui.separator();
    ui.add_space(NAV_DIVIDER_GAP);

    for page in [Page::Home, Page::Html] {
        nav_button(app, ui, page, expanded);
    }

    // bottom_up 第一个控件贴底：先放一段底部留白，再是设置项与统一间距
    // 的分隔线；设置不再紧贴视口边缘。
    ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
        ui.add_space(SPACE_3);
        nav_button(app, ui, Page::Settings, expanded);
        ui.add_space(NAV_DIVIDER_GAP);
        ui.separator();
        ui.add_space(NAV_DIVIDER_GAP);
    });
    toggle.clicked()
}

fn nav_button(app: &mut SilkbomApp, ui: &mut Ui, page: Page, expanded: bool) {
    let response = nav_item(
        ui,
        app.settings.accent,
        &page.label(),
        page.icon(),
        app.page == page,
        expanded,
    );
    if response.clicked() {
        app.page = page;
    }
    // 展开态已有文字；tooltip 只在图标态出现，避免重复。
    if !expanded {
        tooltip_right(&response, &page.label());
    }
}

/// 等宽等高的导航项：展开时图标+文字左对齐铺满，收起时只有图标且同样左对齐。
fn nav_item(
    ui: &mut Ui,
    accent: AccentChoice,
    label: &str,
    glyph: char,
    selected: bool,
    expanded: bool,
) -> Response {
    let width = ui.available_width().max(NAV_ITEM_HEIGHT);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, NAV_ITEM_HEIGHT), Sense::click());
    let palette = current(ui.ctx(), accent).palette;

    // 选中态改为浅色底 + 左侧主题色指示条：整块 primary 填充上再画同色条
    // 是看不见的；浅底 + 竖条既保留主题色强调，也更接近现代侧栏的观感。
    let fill = if selected || response.hovered() {
        palette.primary_soft
    } else {
        palette.rail
    };
    let stroke = if selected {
        Stroke::NONE
    } else {
        Stroke::new(1.0, palette.divider)
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(RADIUS_MD as u8),
        fill,
        stroke,
        StrokeKind::Inside,
    );
    if selected {
        ui.painter().rect_filled(
            selection_indicator(rect),
            CornerRadius::same((NAV_INDICATOR_WIDTH / 2.0) as u8),
            palette.primary,
        );
    }

    let text_color = if selected {
        palette.primary
    } else {
        palette.text
    };
    let galley = |text: &str, font_size: f32| {
        let rich = RichText::new(text).size(font_size).color(text_color);
        WidgetText::from(rich).into_galley(
            ui,
            Some(TextWrapMode::Extend),
            f32::INFINITY,
            FontSelection::FontId(FontId::proportional(font_size)),
        )
    };
    let glyph_size = if expanded {
        ICON_REGULAR
    } else {
        ICON_NAV_COLLAPSED
    };
    let glyph = galley(&glyph.to_string(), glyph_size);
    let label = expanded.then(|| galley(label, FONT_LABEL));
    let glyph_width = glyph.size().x;
    let gap = SPACE_2;
    let left = rect.left() + SPACE_3;
    ui.painter().galley(
        pos2(left, rect.center().y - glyph.size().y * 0.5),
        glyph,
        text_color,
    );
    if let Some(label) = label {
        ui.painter().galley(
            pos2(
                left + glyph_width + gap,
                rect.center().y - label.size().y * 0.5,
            ),
            label,
            text_color,
        );
    }
    response
}

/// 选中项左侧主题色竖条：垂直居中、内缩一个固定左边距，高度是项高的一半。
fn selection_indicator(item: Rect) -> Rect {
    Rect::from_center_size(
        pos2(
            item.left() + NAV_INDICATOR_LEFT + NAV_INDICATOR_WIDTH * 0.5,
            item.center().y,
        ),
        Vec2::new(
            NAV_INDICATOR_WIDTH,
            item.height() * NAV_INDICATOR_HEIGHT_FRACTION,
        ),
    )
}

/// tooltip 锚在控件右侧：左边缘贴控件右边缘，垂直居中。
fn tooltip_right(response: &Response, text: &str) {
    let mut tooltip = Tooltip::for_enabled(response);
    tooltip.popup = tooltip
        .popup
        .align(RectAlign::RIGHT)
        .align_alternatives(&[])
        .gap(SPACE_2);
    tooltip.show(|ui| {
        ui.label(RichText::new(text));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn divider_gap_is_the_shared_space_token() {
        // 分隔线上下统一一个间距，而不是上下不同或随意放大。
        assert_eq!(NAV_DIVIDER_GAP, SPACE_2);
        assert_eq!(NAV_DIVIDER_GAP, 8.0);
    }

    #[test]
    fn settings_tail_keeps_bottom_inset() {
        // 底部留白必须为正且小于一个导航项高度，保证设置靠近底部但不贴边。
        const { assert!(SPACE_3 > 0.0 && SPACE_3 < NAV_ITEM_HEIGHT) };
    }

    #[test]
    fn selected_indicator_stays_inside_item_and_is_vertically_centered() {
        for width in [COLLAPSED_WIDTH, EXPANDED_WIDTH] {
            let item = Rect::from_min_size(pos2(20.0, 10.0), Vec2::new(width, NAV_ITEM_HEIGHT));
            let bar = selection_indicator(item);
            assert!(item.contains_rect(bar), "indicator escapes nav item");
            assert_eq!(bar.left(), item.left() + NAV_INDICATOR_LEFT);
            assert_eq!(bar.width(), NAV_INDICATOR_WIDTH);
            assert!((bar.center().y - item.center().y).abs() < f32::EPSILON);
            assert!(
                (bar.height() - NAV_ITEM_HEIGHT * NAV_INDICATOR_HEIGHT_FRACTION).abs()
                    < f32::EPSILON
            );
            // 竖条必须窄而高，不能退化成小方块。
            assert!(bar.height() > bar.width() * 3.0);
        }
    }

    #[test]
    fn nav_items_keep_exact_height_across_expand_and_selection() {
        // 点击导航切换展开态或选中态时，图标/标签尺寸会变；外框高度必须不变。
        let mut heights = Vec::new();
        egui::__run_test_ui(|ui| {
            for (expanded, selected) in [(false, false), (true, false), (true, true)] {
                let response = nav_item(
                    ui,
                    AccentChoice::default(),
                    "设置",
                    icon::NAV_SETTINGS,
                    selected,
                    expanded,
                );
                heights.push(response.rect.height());
            }
        });
        for height in heights {
            assert!(
                (height - NAV_ITEM_HEIGHT).abs() < f32::EPSILON,
                "nav item changed height: {height}px"
            );
        }
    }
}
