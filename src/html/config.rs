//! HTML generation configuration — the Rust equivalent of the Python
//! `Config.get_html_config()` fields that end up in `///CONFIG///`.
//!
//! Every field mirrors the Python `html_config_fields` + `fields` (defaults
//! copied verbatim from `core/config.py`), so the injected `var config = {...}`
//! is shape-compatible with what `ibom.js`/`util.js` expect.

use serde::{Deserialize, Serialize};

/// Settings injected into the `///CONFIG///` JavaScript `var config = {...}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HtmlConfig {
    pub dark_mode: bool,
    pub show_pads: bool,
    pub show_fabrication: bool,
    pub show_silkscreen: bool,
    pub highlight_pin1: String,
    pub redraw_on_drag: bool,
    pub board_rotation: i32,
    pub checkboxes: String,
    pub bom_view: String,
    pub layer_view: String,
    pub offset_back_rotation: bool,
    pub kicad_text_formatting: bool,
    pub mark_when_checked: String,
    pub custom_metadata: String,
    pub source_sha16: String,
    pub fields: Vec<String>,
    /// BOM `ibom_version` string (separate from `///CONFIG///`; injected into
    /// `pcbdata.ibom_version`).
    pub ibom_version: String,
}

impl Default for HtmlConfig {
    fn default() -> Self {
        Self {
            dark_mode: false,
            show_pads: true,
            show_fabrication: false,
            show_silkscreen: true,
            highlight_pin1: "none".to_string(),
            redraw_on_drag: true,
            board_rotation: 0,
            checkboxes: "已焊接,空贴".to_string(),
            bom_view: "left-right".to_string(),
            layer_view: "FB".to_string(),
            offset_back_rotation: false,
            kicad_text_formatting: true,
            mark_when_checked: "已焊接".to_string(),
            custom_metadata: String::new(),
            source_sha16: String::new(),
            // Python default_show_group_fields = ["Value", "Footprint"].
            // References is the built-in first column; adding it here renders
            // a duplicate "位号" column between Footprint and Quantity.
            fields: vec!["Value".to_string(), "Footprint".to_string()],
            // Bundled template is a fork of upstream InteractiveHtmlBom v2.12.
            // The old "v2.14.0" was copied from a newer checkout and falsely
            // claimed an upstream version this template is not based on.
            ibom_version: "(fork v2.12)".to_string(),
        }
    }
}

impl HtmlConfig {
    /// Stable, human-editable starting point for `--html-config @file`.
    pub fn default_json_pretty() -> String {
        serde_json::to_string_pretty(&Self::default()).expect("config serialization cannot fail")
    }

    /// The `var config = ...` JSON (escaped for `<script>` context).
    pub(crate) fn to_config_js(&self) -> String {
        let json = serde_json::to_string(self).expect("config serialization cannot fail");
        format!(
            "var config = {};",
            crate::html::serialize::escape_script_json(&json)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Exact bytes of the default `///CONFIG///` payload. Keep in sync with
    /// the golden HTML: reordering/renaming fields changes generated HTML.
    const DEFAULT_JSON: &str = r#"{"dark_mode":false,"show_pads":true,"show_fabrication":false,"show_silkscreen":true,"highlight_pin1":"none","redraw_on_drag":true,"board_rotation":0,"checkboxes":"已焊接,空贴","bom_view":"left-right","layer_view":"FB","offset_back_rotation":false,"kicad_text_formatting":true,"mark_when_checked":"已焊接","custom_metadata":"","source_sha16":"","fields":["Value","Footprint"],"ibom_version":"(fork v2.12)"}"#;

    #[test]
    fn empty_json_deserializes_to_default() {
        let from_empty: HtmlConfig = serde_json::from_str("{}").expect("empty config");
        assert_eq!(from_empty, HtmlConfig::default());

        // A partial config keeps every omitted field at its default value.
        let partial: HtmlConfig = serde_json::from_str(r#"{"dark_mode":true,"fields":["Value"]}"#)
            .expect("partial config");
        assert!(partial.dark_mode);
        assert_eq!(partial.fields, vec!["Value"]);
        assert_eq!(partial.layer_view, HtmlConfig::default().layer_view);
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let err = serde_json::from_str::<HtmlConfig>(r#"{"dark_mode":true,"typo":1}"#)
            .expect_err("unknown field must fail");
        assert!(
            err.to_string().contains("unknown field"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn pretty_default_json_roundtrips() {
        let pretty = HtmlConfig::default_json_pretty();
        assert!(pretty.contains("\n"));
        let parsed: HtmlConfig = serde_json::from_str(&pretty).expect("pretty default");
        assert_eq!(parsed, HtmlConfig::default());
    }

    #[test]
    fn default_serialization_keeps_golden_bytes() {
        let json = serde_json::to_string(&HtmlConfig::default()).expect("serialize default");
        assert_eq!(json, DEFAULT_JSON);

        let value: serde_json::Value = serde_json::from_str(&json).expect("parse default JSON");
        assert_eq!(value.as_object().expect("object").len(), 17);

        assert_eq!(
            HtmlConfig::default().to_config_js(),
            format!("var config = {DEFAULT_JSON};")
        );
    }
}
