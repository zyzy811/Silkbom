//! 选项框高度回归：展开/收起不改变控件或所在行高度；字号与全站统一。

use egui::Response;
use silkbom::format::OutputUnit;
use silkbom_gui::settings::{LocaleChoice, ThemeChoice};
use silkbom_gui::theme::FIELD_ROW_HEIGHT;
use silkbom_gui::widgets::{inline_select, SELECT_MIN_WIDTH};

/// 与设置页所有行内 `Select` 的渲染路径一致：统一自适应宽度 + 固定行高。
fn unit_select<'a>(ui: &mut egui::Ui, value: &'a mut OutputUnit) -> Response {
    inline_select(
        ui,
        "unit-height-regression",
        value,
        OutputUnit::ALL.map(|u| {
            let label = match u {
                OutputUnit::Auto => "自动",
                OutputUnit::Mm => "mm",
                OutputUnit::Mil => "mil",
            };
            (u, label)
        }),
    )
}

#[test]
fn unit_select_keeps_a_fixed_interaction_height() {
    let mut heights = Vec::new();
    egui::__run_test_ui(|ui| {
        let mut unit = OutputUnit::Auto;
        for _ in 0..3 {
            // 三帧复用同一控件：真实窗口里 popup 展开/收起走的也是这条路径。
            let response = unit_select(ui, &mut unit);
            heights.push(response.rect.height());
        }
    });
    // 契约是「高度稳定」：popup 状态切换不能让控件或所在行跳动。
    // 绝对高度由 elegance 的主题排版决定，不在此测试里锁死。
    for height in &heights {
        assert!(
            (height - heights[0]).abs() < f32::EPSILON,
            "unit select height drifted across frames: {heights:?}"
        );
    }
    assert!(heights[0] > 0.0, "unit select has no height");
    assert!(
        heights[0] <= FIELD_ROW_HEIGHT,
        "select {}px overflows the {FIELD_ROW_HEIGHT}px row",
        heights[0]
    );
}

#[test]
fn theme_and_locale_use_row_height_selects() {
    let mut heights = Vec::new();
    egui::__run_test_ui(|ui| {
        let mut theme = ThemeChoice::System;
        let mut locale = LocaleChoice::ZhCn;
        for _ in 0..3 {
            for response in [
                inline_select(
                    ui,
                    "theme-height-regression",
                    &mut theme,
                    ThemeChoice::ALL.map(|c| (c, c.label())),
                ),
                inline_select(
                    ui,
                    "locale-height-regression",
                    &mut locale,
                    LocaleChoice::ALL.map(|c| (c, c.label())),
                ),
            ] {
                heights.push(response.rect.height());
            }
        }
    });
    assert_eq!(heights.len(), 6);
    assert!(heights.iter().all(|h| *h > 0.0 && *h <= FIELD_ROW_HEIGHT));
    assert!(heights
        .iter()
        .all(|h| (*h - heights[0]).abs() < f32::EPSILON));
}

#[test]
fn accent_picker_panel_is_taller_than_wide() {
    use egui::Color32;
    use silkbom_gui::color_picker::{
        panel_height, portrait_color_picker, trigger_width, ColorFormat, PLANE_SIZE, POPUP_WIDTH,
        TRIGGER_MAX_WIDTH,
    };

    assert!(panel_height() > POPUP_WIDTH);
    assert!(PLANE_SIZE <= POPUP_WIDTH - 24.0);

    let mut heights = Vec::new();
    let mut widths = Vec::new();
    let mut hex_opaque = 0.0;
    let mut hex_translucent = 0.0;
    let mut rgb_opaque = 0.0;
    let mut rgb_translucent = 0.0;
    egui::__run_test_ui(|ui| {
        let opaque = Color32::from_rgb(0x16, 0x77, 0xFF);
        let translucent = Color32::from_rgba_unmultiplied(0x16, 0x77, 0xFF, 128);
        hex_opaque = trigger_width(ui, opaque, ColorFormat::Hex);
        hex_translucent = trigger_width(ui, translucent, ColorFormat::Hex);
        rgb_opaque = trigger_width(ui, opaque, ColorFormat::Rgb);
        rgb_translucent = trigger_width(ui, translucent, ColorFormat::Rgb);
        for color in [opaque, translucent, opaque] {
            let response = portrait_color_picker(ui, "accent-picker-test", &mut color.clone());
            heights.push(response.rect.height());
            widths.push(response.rect.width());
        }
    });
    assert!(
        heights
            .iter()
            .all(|h| *h > 0.0 && *h <= FIELD_ROW_HEIGHT + 2.0),
        "accent trigger overflows row: {heights:?}"
    );
    // 宽度必须跟随当前文本：同格式内 HEX 不透明/半透明不同，RGB 明显更宽。
    assert!(
        hex_opaque < hex_translucent && hex_translucent < rgb_opaque && rgb_opaque < rgb_translucent,
        "trigger width did not follow text content: {hex_opaque} / {hex_translucent} / {rgb_opaque} / {rgb_translucent}"
    );
    assert!(
        rgb_translucent <= TRIGGER_MAX_WIDTH,
        "trigger too wide: {rgb_translucent}"
    );
    // 最长文本也必须落在触发器的文本区内（不画到边框外）。
    assert!(
        TRIGGER_MAX_WIDTH >= 20.0 + 18.0 + 200.0,
        "cap cannot hold the longest RGBA text"
    );
}

#[test]
fn concurrency_select_uses_the_common_minimum_width() {
    let mut heights = Vec::new();
    let mut widths = Vec::new();
    egui::__run_test_ui(|ui| {
        let mut workers = 1usize;
        for _ in 0..3 {
            let response = inline_select(
                ui,
                "workers-height-regression",
                &mut workers,
                [(1usize, "1"), (2usize, "2")],
            );
            heights.push(response.rect.height());
            widths.push(response.rect.width());
        }
    });
    for width in &widths {
        assert!(
            (width - SELECT_MIN_WIDTH).abs() < f32::EPSILON,
            "short worker labels should not occupy a fixed wide slot: {widths:?}"
        );
    }
    for height in &heights {
        assert!(
            (height - heights[0]).abs() < f32::EPSILON,
            "workers select height drifted across frames: {heights:?}"
        );
    }
}
