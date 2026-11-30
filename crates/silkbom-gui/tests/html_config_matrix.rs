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

/// 每个暴露/不暴露字段各取一个非默认值；其余字段保持 Default。
fn variants() -> Vec<(&'static str, HtmlConfig)> {
    vec![
        ("dark_mode", changed(|c| c.dark_mode = true)),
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
            "custom_metadata",
            changed(|c| c.custom_metadata = "matrix".into()),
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
