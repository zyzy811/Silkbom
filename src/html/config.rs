//! HTML generation configuration — settings injected into `///CONFIG///`.
//!
//! The field set follows the bundled fork template (`assets/ibom/`), not
//! upstream Python `core/config.py`. Two groups:
//!   - upstream-inherited fields still consumed by the fork template;
//!   - fork-native defaults for every user setting that has a static default
//!     in the template (`util.js` `initDefaults` / `namespace.js` state).
//!
//! Fields are injected as `var config = {...}`. Omitted fields keep defaults.
//! Runtime state (checkbox marks, column order, hidden columns, net colours,
//! custom colours) stays in browser storage and is deliberately NOT here.

use serde::{Deserialize, Serialize};

/// Settings injected into the `///CONFIG///` JavaScript `var config = {...}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HtmlConfig {
    // ---- upstream-inherited, still consumed by the fork template ----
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
    pub source_sha16: String,
    pub fields: Vec<String>,
    /// BOM `ibom_version` string (separate from `///CONFIG///`; injected into
    /// `pcbdata.ibom_version`).
    pub ibom_version: String,

    // ---- fork-native defaults: theme / language ----
    /// `system` | `light` | `dark`. Replaces upstream `dark_mode` boolean.
    pub theme: String,
    /// UI language: `system` | `zh-CN` | `en`. `system` follows the browser.
    pub language: String,

    // ---- fork-native defaults: BOM layout ----
    /// `ungrouped` | `grouped` | `netlist`.
    pub bom_mode: String,
    pub bom_split_ratio: f64,
    pub canvas_split_ratio: f64,
    pub group_selects_filtered: bool,
    pub exact_ref_mode: bool,

    // ---- fork-native defaults: fabrication layer details ----
    pub fabrication_text_visible: bool,
    pub fabrication_edge_visible: bool,
    pub fabrication_graphics_visible: bool,

    // ---- fork-native defaults: silkscreen layer details ----
    pub silk_text_visible: bool,
    pub silk_graphics_visible: bool,

    // ---- fork-native defaults: component text ----
    pub references_visible: bool,
    pub values_visible: bool,
    pub pad_numbers_visible: bool,
    pub text_stroke: bool,
    pub label_ratio_ref: f64,
    pub label_ratio_value: f64,
    pub label_ratio_pad: f64,

    // ---- fork-native defaults: board layers ----
    pub tracks_visible: bool,
    pub zones_visible: bool,
    pub dnp_outline: bool,

    // ---- fork-native defaults: interaction ----
    pub highlight_row_on_click: bool,
    pub auto_locate_on_row_click: bool,
}

impl Default for HtmlConfig {
    fn default() -> Self {
        Self {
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
            source_sha16: String::new(),
            // References is the built-in first column; adding it here renders
            // a duplicate "位号" column between Footprint and Quantity.
            fields: vec!["Value".to_string(), "Footprint".to_string()],
            // Bundled template is a fork of upstream InteractiveHtmlBom v2.12.
            ibom_version: "(fork v2.12)".to_string(),

            theme: "system".to_string(),
            language: "system".to_string(),
            bom_mode: "ungrouped".to_string(),
            bom_split_ratio: 0.5,
            canvas_split_ratio: 0.5,
            group_selects_filtered: false,
            exact_ref_mode: false,
            fabrication_text_visible: false,
            fabrication_edge_visible: true,
            fabrication_graphics_visible: true,
            silk_text_visible: true,
            silk_graphics_visible: true,
            references_visible: true,
            values_visible: false,
            pad_numbers_visible: true,
            text_stroke: false,
            label_ratio_ref: 0.4,
            label_ratio_value: 0.4,
            label_ratio_pad: 0.4,
            tracks_visible: true,
            zones_visible: true,
            dnp_outline: false,
            highlight_row_on_click: true,
            auto_locate_on_row_click: true,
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
    /// generated HTML: reordering/renaming fields changes generated HTML.
    #[allow(clippy::too_many_lines)]
    const DEFAULT_JSON: &str = concat!(
        r#"{"show_pads":true,"show_fabrication":false,"show_silkscreen":true,"#,
        r#""highlight_pin1":"none","redraw_on_drag":true,"board_rotation":0,"#,
        r#""checkboxes":"已焊接,空贴","bom_view":"left-right","layer_view":"FB","#,
        r#""offset_back_rotation":false,"kicad_text_formatting":true,"#,
        r#""mark_when_checked":"已焊接","source_sha16":"","#,
        r#""fields":["Value","Footprint"],"ibom_version":"(fork v2.12)","#,
        r#""theme":"system","language":"system","#,
        r#""bom_mode":"ungrouped","bom_split_ratio":0.5,"canvas_split_ratio":0.5,"#,
        r#""group_selects_filtered":false,"exact_ref_mode":false,"#,
        r#""fabrication_text_visible":false,"fabrication_edge_visible":true,"#,
        r#""fabrication_graphics_visible":true,"silk_text_visible":true,"#,
        r#""silk_graphics_visible":true,"references_visible":true,"#,
        r#""values_visible":false,"pad_numbers_visible":true,"text_stroke":false,"#,
        r#""label_ratio_ref":0.4,"label_ratio_value":0.4,"label_ratio_pad":0.4,"#,
        r#""tracks_visible":true,"zones_visible":true,"dnp_outline":false,"#,
        r#""highlight_row_on_click":true,"auto_locate_on_row_click":true}"#
    );

    #[test]
    fn empty_json_deserializes_to_default() {
        let from_empty: HtmlConfig = serde_json::from_str("{}").expect("empty config");
        assert_eq!(from_empty, HtmlConfig::default());

        // A partial config keeps every omitted field at its default value.
        let partial: HtmlConfig =
            serde_json::from_str(r#"{"theme":"dark","fields":["Value"]}"#).expect("partial config");
        assert_eq!(partial.theme, "dark");
        assert_eq!(partial.fields, vec!["Value"]);
        assert_eq!(partial.layer_view, HtmlConfig::default().layer_view);
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let err = serde_json::from_str::<HtmlConfig>(r#"{"dark_mode":true}"#)
            .expect_err("removed upstream field must fail");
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
        assert_eq!(value.as_object().expect("object").len(), 39);

        assert_eq!(
            HtmlConfig::default().to_config_js(),
            format!("var config = {DEFAULT_JSON};")
        );
    }
}
