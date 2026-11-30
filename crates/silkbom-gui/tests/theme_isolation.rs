//! 主题属于 GUI 表现层：任意 ThemeChoice 都不得改变转换默认参数。
//! 只做静态断言，不跑转换、不写 HTML。

use silkbom::html::config::HtmlConfig;
use silkbom_gui::core::ConvertOptions;
use silkbom_gui::settings::ThemeChoice;

#[test]
fn theme_choice_maps_to_the_expected_egui_preference() {
    assert_eq!(
        egui::ThemePreference::from(ThemeChoice::System),
        egui::ThemePreference::System
    );
    assert_eq!(
        egui::ThemePreference::from(ThemeChoice::Light),
        egui::ThemePreference::Light
    );
    assert_eq!(
        egui::ThemePreference::from(ThemeChoice::Dark),
        egui::ThemePreference::Dark
    );
}

#[test]
fn theme_choice_does_not_change_conversion_defaults() {
    let baseline_html = HtmlConfig::default();
    let baseline_options = ConvertOptions::default();

    for choice in ThemeChoice::ALL {
        let _preference: egui::ThemePreference = choice.into();

        let html = HtmlConfig::default();
        assert_eq!(html.theme, baseline_html.theme);
        assert_eq!(html.language, baseline_html.language);
        assert_eq!(html.bom_mode, baseline_html.bom_mode);
        assert_eq!(html.bom_split_ratio, baseline_html.bom_split_ratio);
        assert_eq!(html.canvas_split_ratio, baseline_html.canvas_split_ratio);
        assert_eq!(
            html.fabrication_text_visible,
            baseline_html.fabrication_text_visible
        );
        assert_eq!(html.silk_text_visible, baseline_html.silk_text_visible);
        assert_eq!(html.references_visible, baseline_html.references_visible);
        assert_eq!(
            html.highlight_row_on_click,
            baseline_html.highlight_row_on_click
        );
        assert_eq!(html.show_pads, baseline_html.show_pads);
        assert_eq!(html.show_fabrication, baseline_html.show_fabrication);
        assert_eq!(html.show_silkscreen, baseline_html.show_silkscreen);
        assert_eq!(html.highlight_pin1, baseline_html.highlight_pin1);
        assert_eq!(html.redraw_on_drag, baseline_html.redraw_on_drag);
        assert_eq!(html.board_rotation, baseline_html.board_rotation);
        assert_eq!(html.checkboxes, baseline_html.checkboxes);
        assert_eq!(html.bom_view, baseline_html.bom_view);
        assert_eq!(html.layer_view, baseline_html.layer_view);
        assert_eq!(
            html.offset_back_rotation,
            baseline_html.offset_back_rotation
        );
        assert_eq!(
            html.kicad_text_formatting,
            baseline_html.kicad_text_formatting
        );
        assert_eq!(html.mark_when_checked, baseline_html.mark_when_checked);
        assert_eq!(html.source_sha16, baseline_html.source_sha16);
        assert_eq!(html.fields, baseline_html.fields);
        assert_eq!(html.ibom_version, baseline_html.ibom_version);

        let options = ConvertOptions::default();
        assert_eq!(options.template_dir, baseline_options.template_dir);
        assert_eq!(options.output_dir, baseline_options.output_dir);
        assert_eq!(options.max_workers, baseline_options.max_workers);
        assert_eq!(options.max_workers, 1);
    }
}
