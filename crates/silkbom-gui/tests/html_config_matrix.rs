//! HtmlConfig 正交 parity 矩阵：默认值 + 每字段一个非默认值。
//!
//! 每个用例用同一个 `HtmlConfig` 分别喂给 GUI Runner 与真实 CLI
//! `silkbom preview --html-config <json>`，断言 HTML 字节一致。CLI 不可用时
//! 由公共 helper skip 并打印提示。

mod common;

use std::path::Path;

use silkbom::html::config::HtmlConfig;

use common::assert_cli_parity;

fn changed(mutate: impl FnOnce(&mut HtmlConfig)) -> HtmlConfig {
    let mut config = HtmlConfig::default();
    mutate(&mut config);
    config
}

/// 39 个字段各取一个非默认值；其余字段保持 Default。
fn variants() -> Vec<(&'static str, HtmlConfig)> {
    vec![
        ("show_pads", changed(|c| c.show_pads = false)),
        ("show_fabrication", changed(|c| c.show_fabrication = true)),
        ("show_silkscreen", changed(|c| c.show_silkscreen = false)),
        (
            "highlight_pin1",
            changed(|c| c.highlight_pin1 = "all".into()),
        ),
        ("redraw_on_drag", changed(|c| c.redraw_on_drag = false)),
        ("board_rotation", changed(|c| c.board_rotation = 90)),
        ("checkboxes", changed(|c| c.checkboxes = "返修,空贴".into())),
        ("bom_view", changed(|c| c.bom_view = "top-bottom".into())),
        ("layer_view", changed(|c| c.layer_view = "F".into())),
        (
            "offset_back_rotation",
            changed(|c| c.offset_back_rotation = true),
        ),
        (
            "kicad_text_formatting",
            changed(|c| c.kicad_text_formatting = false),
        ),
        (
            "mark_when_checked",
            changed(|c| c.mark_when_checked = "空贴".into()),
        ),
        (
            "source_sha16",
            changed(|c| c.source_sha16 = "deadbeef".into()),
        ),
        ("fields", changed(|c| c.fields = vec!["Value".into()])),
        (
            "ibom_version",
            changed(|c| c.ibom_version = "(matrix)".into()),
        ),
        ("theme", changed(|c| c.theme = "dark".into())),
        ("language", changed(|c| c.language = "en".into())),
        ("bom_mode", changed(|c| c.bom_mode = "netlist".into())),
        ("bom_split_ratio", changed(|c| c.bom_split_ratio = 0.7)),
        (
            "canvas_split_ratio",
            changed(|c| c.canvas_split_ratio = 0.6),
        ),
        (
            "group_selects_filtered",
            changed(|c| c.group_selects_filtered = true),
        ),
        ("exact_ref_mode", changed(|c| c.exact_ref_mode = true)),
        (
            "fabrication_text_visible",
            changed(|c| c.fabrication_text_visible = true),
        ),
        (
            "fabrication_edge_visible",
            changed(|c| c.fabrication_edge_visible = false),
        ),
        (
            "fabrication_graphics_visible",
            changed(|c| c.fabrication_graphics_visible = false),
        ),
        (
            "silk_text_visible",
            changed(|c| c.silk_text_visible = false),
        ),
        (
            "silk_graphics_visible",
            changed(|c| c.silk_graphics_visible = false),
        ),
        (
            "references_visible",
            changed(|c| c.references_visible = false),
        ),
        ("values_visible", changed(|c| c.values_visible = true)),
        (
            "pad_numbers_visible",
            changed(|c| c.pad_numbers_visible = false),
        ),
        ("text_stroke", changed(|c| c.text_stroke = true)),
        ("label_ratio_ref", changed(|c| c.label_ratio_ref = 0.7)),
        ("label_ratio_value", changed(|c| c.label_ratio_value = 0.6)),
        ("label_ratio_pad", changed(|c| c.label_ratio_pad = 0.55)),
        ("tracks_visible", changed(|c| c.tracks_visible = false)),
        ("zones_visible", changed(|c| c.zones_visible = false)),
        ("dnp_outline", changed(|c| c.dnp_outline = true)),
        (
            "highlight_row_on_click",
            changed(|c| c.highlight_row_on_click = false),
        ),
        (
            "auto_locate_on_row_click",
            changed(|c| c.auto_locate_on_row_click = false),
        ),
    ]
}

#[test]
fn nixie_html_config_matrix_matches_cli() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let input = root.join("data/samples/Allegro/17.2/nixie/nixie.brd");
    assert!(input.exists(), "sample missing: {}", input.display());

    assert_cli_parity(
        &root,
        &input,
        &HtmlConfig::default(),
        "html_config_matrix/default",
    );
    for (name, config) in variants() {
        assert_cli_parity(
            &root,
            &input,
            &config,
            &format!("html_config_matrix/{name}"),
        );
    }
}
