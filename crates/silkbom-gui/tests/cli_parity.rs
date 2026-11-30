//! GUI 转换产物必须与 CLI `silkbom preview` 逐字节一致。
//!
//! 两条路径最终都调用 `Pipeline::board_to_html(source, template, &config)`；
//! 默认单位 Mm、内置模板。默认值与非默认值都通过公共 helper 用同一份
//! `HtmlConfig` 比对，CLI 侧一律走真实的 `--html-config <json>` 进程。

mod common;

use std::path::Path;

use silkbom::html::config::HtmlConfig;

use common::assert_cli_parity;

#[test]
fn gui_output_matches_cli_preview_byte_for_byte() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let input = root.join("data/samples/Allegro/17.2/beaglebone_ai/beaglebone_ai.brd");
    assert!(input.exists(), "sample missing: {}", input.display());

    assert_cli_parity(&root, &input, &HtmlConfig::default(), "cli_parity/default");
}

#[test]
fn gui_output_matches_cli_with_nondefault_html_config() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let input = root.join("data/samples/Allegro/17.2/beaglebone_ai/beaglebone_ai.brd");
    assert!(input.exists(), "sample missing: {}", input.display());

    let config = HtmlConfig {
        theme: "dark".into(),
        show_pads: false,
        layer_view: "F".to_owned(),
        fields: vec!["Value".to_owned()],
        ..HtmlConfig::default()
    };
    assert_cli_parity(&root, &input, &config, "cli_parity/nondefault");
}
