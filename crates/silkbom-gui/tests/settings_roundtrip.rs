use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::Storage;
use silkbom::format::OutputUnit;
use silkbom::html::config::HtmlConfig;
use silkbom_gui::settings::{
    format_list, parse_list, BomMode, BomView, BomViewMode, CanvasDir, GuiField, HtmlLanguage,
    HtmlSection, HtmlTheme, LayerView, LocaleChoice, Pin1Highlight, Settings, SettingsGroup,
    ThemeChoice,
};
use silkbom_gui::theme::AccentChoice;

#[derive(Default)]
struct MemStorage(HashMap<String, String>);

impl Storage for MemStorage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }

    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.to_owned(), value);
    }

    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }

    fn flush(&mut self) {}
}

fn all_nondefault() -> Settings {
    Settings {
        theme: ThemeChoice::Dark,
        locale: LocaleChoice::En,
        accent: AccentChoice::Purple,
        unit: OutputUnit::Mil,
        template_dir: Some(PathBuf::from("templates")),
        output_dir: Some(PathBuf::from("out")),
        max_workers: 2,
        html_theme: HtmlTheme::Dark,
        html_language: HtmlLanguage::En,
        show_pads: false,
        show_fabrication: true,
        fabrication_text_visible: true,
        fabrication_edge_visible: false,
        fabrication_graphics_visible: false,
        show_silkscreen: false,
        silk_text_visible: false,
        silk_graphics_visible: false,
        references_visible: false,
        values_visible: true,
        pad_numbers_visible: false,
        text_stroke: true,
        label_ratio_ref_pct: 65,
        label_ratio_value_pct: 70,
        label_ratio_pad_pct: 75,
        tracks_visible: false,
        zones_visible: false,
        dnp_outline: true,
        highlight_pin1: Pin1Highlight::Selected,
        redraw_on_drag: false,
        highlight_row_on_click: false,
        auto_locate_on_row_click: false,
        board_rotation: 180,
        offset_back_rotation: true,
        bom_view: BomView::TopBottom,
        canvas_dir: CanvasDir::TopBottom,
        layer_view: LayerView::Front,
        bom_mode: BomMode::Grouped,
        bom_split_ratio_pct: 70,
        canvas_split_ratio_pct: 30,
        group_selects_filtered: true,
        exact_ref_mode: true,
        checkboxes: vec!["已焊接".into(), "a,b".into()],
        mark_when_checked: "a,b".into(),
        fields: vec!["Value".into()],
    }
}

#[test]
fn defaults_match_cli() {
    let settings = Settings::default();
    assert_eq!(settings.theme, ThemeChoice::System);
    assert_eq!(settings.accent, AccentChoice::Blue);
    assert_eq!(settings.template_dir, None);
    assert_eq!(settings.output_dir, None);
    assert_eq!(settings.max_workers, 1);
    assert_eq!(settings.html_config(), HtmlConfig::default());
}

#[test]
fn every_field_has_label_and_unique_key() {
    let mut keys = std::collections::HashSet::new();
    for field in GuiField::ALL {
        assert!(!field.label().is_empty(), "{field:?} label is empty");
        assert!(keys.insert(field.key()), "duplicate key: {}", field.key());
    }
    assert_eq!(GuiField::ALL.len(), 43);
    for group in SettingsGroup::ALL {
        assert!(
            GuiField::ALL.iter().any(|field| field.group() == group),
            "{group:?} has no fields"
        );
    }
}

#[test]
fn page_groups_are_disjoint_and_complete() {
    let html_fields: Vec<GuiField> = GuiField::ALL
        .into_iter()
        .filter(|field| field.group() == SettingsGroup::Html)
        .collect();
    assert_eq!(html_fields.len(), 36);
    assert_eq!(GuiField::Theme.group(), SettingsGroup::Appearance);
    assert_eq!(GuiField::OutputDir.group(), SettingsGroup::Conversion);
    assert_eq!(GuiField::HtmlTheme.group(), SettingsGroup::Html);

    let mut seen = std::collections::HashSet::new();
    for section in HtmlSection::ALL {
        let fields: Vec<GuiField> = GuiField::ALL
            .into_iter()
            .filter(|field| field.group() == SettingsGroup::Html && section.contains(*field))
            .collect();
        assert!(!fields.is_empty(), "{section:?} has no fields");
        let expected = match section {
            HtmlSection::Appearance => 2,
            HtmlSection::LayersColors => 11,
            HtmlSection::ComponentText => 7,
            HtmlSection::Layout => 7,
            HtmlSection::Interaction => 9,
        };
        assert_eq!(fields.len(), expected, "section field count: {section:?}");
        for field in fields {
            assert!(seen.insert(field), "field in two HTML sections: {field:?}");
        }
    }
    assert_eq!(seen.len(), html_fields.len());
}

#[test]
fn reset_field_restores_each_default() {
    let mut settings = all_nondefault();
    assert_ne!(settings, Settings::default());
    for field in GuiField::ALL {
        settings.reset_field(field);
    }
    assert_eq!(settings, Settings::default());
    assert_eq!(settings.html_config(), HtmlConfig::default());
}

#[test]
fn html_config_maps_ui_values_to_internal_fields() {
    let config = all_nondefault().html_config();
    assert_eq!(config.theme, "dark");
    assert_eq!(config.language, "en");
    assert!(!config.show_pads);
    assert!(config.show_fabrication);
    assert!(config.fabrication_text_visible);
    assert!(!config.fabrication_edge_visible);
    assert!(!config.fabrication_graphics_visible);
    assert!(!config.show_silkscreen);
    assert!(!config.silk_text_visible);
    assert!(!config.silk_graphics_visible);
    assert!(!config.references_visible);
    assert!(config.values_visible);
    assert!(!config.pad_numbers_visible);
    assert!(config.text_stroke);
    assert!((config.label_ratio_ref - 0.65).abs() < 1e-9);
    assert!((config.label_ratio_value - 0.70).abs() < 1e-9);
    assert!((config.label_ratio_pad - 0.75).abs() < 1e-9);
    assert!(!config.tracks_visible);
    assert!(!config.zones_visible);
    assert!(config.dnp_outline);
    assert_eq!(config.highlight_pin1, "selected");
    assert!(!config.redraw_on_drag);
    assert!(!config.highlight_row_on_click);
    assert!(!config.auto_locate_on_row_click);
    assert_eq!(config.board_rotation, 36);
    assert!(config.offset_back_rotation);
    assert_eq!(config.bom_view, "top-bottom");
    assert_eq!(config.layer_view, "F");
    assert_eq!(config.bom_mode, "grouped");
    assert!((config.bom_split_ratio - 0.70).abs() < 1e-9);
    assert!((config.canvas_split_ratio - 0.30).abs() < 1e-9);
    assert!(config.group_selects_filtered);
    assert!(config.exact_ref_mode);
    assert_eq!(config.checkboxes, "已焊接,a\\,b");
    assert_eq!(config.mark_when_checked, "a,b");
    assert_eq!(config.fields, vec!["Value"]);
    // 不暴露的字段保持 CLI 默认值。
    let defaults = HtmlConfig::default();
    assert_eq!(config.source_sha16, defaults.source_sha16);
    assert_eq!(config.ibom_version, defaults.ibom_version);
    assert_eq!(config.kicad_text_formatting, defaults.kicad_text_formatting);
}

#[test]
fn theme_choice_never_changes_html_config() {
    let mut settings = Settings::default();
    for theme in ThemeChoice::ALL {
        settings.theme = theme;
        assert_eq!(settings.html_config(), HtmlConfig::default());
    }
}

#[test]
fn accent_choice_never_changes_html_config() {
    let mut settings = Settings::default();
    for accent in AccentChoice::ALL {
        settings.accent = accent;
        assert_eq!(settings.html_config(), HtmlConfig::default());
    }
}

#[test]
fn accent_choice_roundtrips_including_custom_color() {
    use egui::Color32;
    let mut settings = Settings::default();
    for accent in AccentChoice::ALL {
        settings.accent = accent;
        let mut storage = MemStorage::default();
        settings.save(&mut storage);
        assert_eq!(Settings::load(&storage).accent, accent);
    }
    // Custom(Color32) 经 RON 序列化往返，验证取色器结果可持久化。
    settings.accent = AccentChoice::Custom(Color32::from_rgb(0x12, 0x34, 0x56));
    let mut storage = MemStorage::default();
    settings.save(&mut storage);
    assert_eq!(
        Settings::load(&storage).accent,
        AccentChoice::Custom(Color32::from_rgb(0x12, 0x34, 0x56))
    );
}

#[test]
fn list_text_roundtrips_with_comma_and_backslash_escaping() {
    let cases: Vec<Vec<String>> = vec![
        vec![],
        vec!["Value".into(), "Footprint".into()],
        vec!["a,b".into(), "c\\d".into()],
        vec!["a".into(), "".into()],
        vec!["a\\,b".into()],
    ];
    for items in cases {
        let text = format_list(&items);
        assert_eq!(parse_list(&text), items, "text={text}");
    }
    assert_eq!(parse_list(""), Vec::<String>::new());
    assert_eq!(format_list(&parse_list("")), "");
    assert_eq!(parse_list("a\\"), vec!["a\\"]);
    assert_eq!(parse_list("a,,b"), vec!["a", "", "b"]);
}

#[test]
fn save_and_load_roundtrip() {
    let expected = all_nondefault();
    let mut storage = MemStorage::default();
    expected.save(&mut storage);
    assert_eq!(Settings::load(&storage), expected);
    assert_eq!(
        Settings::load(&storage).html_config(),
        expected.html_config()
    );
}

#[test]
fn invalid_or_missing_storage_values_fall_back_to_defaults() {
    let mut storage = MemStorage::default();
    storage
        .0
        .insert(GuiField::Theme.key().into(), "NotATheme".into());
    storage
        .0
        .insert(GuiField::TemplateDir.key().into(), "{ broken ron".into());
    storage
        .0
        .insert(GuiField::OutputDir.key().into(), "123".into());
    storage
        .0
        .insert(GuiField::MaxWorkers.key().into(), "99".into());
    storage
        .0
        .insert(GuiField::HtmlTheme.key().into(), "12".into());
    storage.0.insert(
        GuiField::HtmlBomSplitRatio.key().into(),
        "not-a-number".into(),
    );
    storage
        .0
        .insert(GuiField::HtmlBomView.key().into(), "\"sideways\"".into());
    storage
        .0
        .insert(GuiField::HtmlFields.key().into(), "[broken".into());

    assert_eq!(Settings::load(&storage), Settings::default());

    storage.0.clear();
    assert_eq!(Settings::load(&storage), Settings::default());
}

#[test]
fn locale_choice_roundtrips_and_stays_out_of_html_config() {
    assert_eq!(LocaleChoice::default().locale(), silkbom_gui::i18n::ZH_CN);
    let mut settings = Settings::default();
    for locale in LocaleChoice::ALL {
        settings.locale = locale;
        assert!(!locale.label().is_empty());
        assert_eq!(settings.html_config(), HtmlConfig::default());
        let mut storage = MemStorage::default();
        settings.save(&mut storage);
        assert_eq!(Settings::load(&storage).locale, locale);
    }
}

/// 角度范围必须与 HTML 模板实际滑块一致，避免 GUI 侧凭空设定范围。
#[test]
fn rotation_range_matches_html_slider() {
    use silkbom_gui::settings::{BOARD_ROTATION_MAX_DEG, BOARD_ROTATION_STEP_DEG};
    use std::fs;

    let html = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/ibom/ibom.html"),
    )
    .expect("ibom.html");
    assert!(
        html.contains("id=\"boardRotation\" type=\"range\" min=\"-36\" max=\"36\""),
        "HTML slider range changed; re-check GUI rotation range"
    );
    assert_eq!(
        BOARD_ROTATION_MAX_DEG / BOARD_ROTATION_STEP_DEG,
        36,
        "GUI range must match HTML -36..36 steps"
    );
}

/// 视图组成 + 方向必须组合出 HTML 的五态 `bomlayout`，且仅 BOM 忽略方向。
#[test]
fn bom_view_mode_and_dir_compose_html_layout() {
    assert_eq!(
        BomView::from_mode_dir(BomViewMode::BomOnly, CanvasDir::TopBottom),
        BomView::BomOnly
    );
    assert_eq!(
        BomView::from_mode_dir(BomViewMode::BomCanvas, CanvasDir::LeftRight),
        BomView::LeftRight
    );
    assert_eq!(
        BomView::from_mode_dir(BomViewMode::BomCanvas, CanvasDir::TopBottom),
        BomView::TopBottom
    );
    assert_eq!(
        BomView::from_mode_dir(BomViewMode::CanvasOnly, CanvasDir::LeftRight),
        BomView::CanvasOnlyLr
    );
    assert_eq!(
        BomView::from_mode_dir(BomViewMode::CanvasOnly, CanvasDir::TopBottom),
        BomView::CanvasOnlyTb
    );
    for view in BomView::ALL {
        assert_eq!(
            BomView::from_mode_dir(view.view_mode(), view.dir().unwrap_or_default()),
            view
        );
    }
}
