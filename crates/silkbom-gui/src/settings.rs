//! GUI 设置：逐字段 RON 持久化，非法或缺失值回退到 CLI 默认值。
//!
//! 所有面向用户的提示文案集中在 [`GuiField`]，UI 代码不散写解释文字。
//! HTML 配置的可编辑字段存成用户可见的值（枚举/列表），由
//! [`Settings::html_config`] 纯函数翻译成 `HtmlConfig`；UI 永远不拼 JSON。

use std::path::PathBuf;

use eframe::Storage;

/// GUI 里直接显示角度；生成的 HTML 配置按 5° 一档存储。
pub const BOARD_ROTATION_STEP_DEG: i32 = 5;
/// `ibom.html` 的 `#boardRotation` 为 -36..36 档，乘 5 即 -180..180 度。
pub const BOARD_ROTATION_MAX_DEG: i32 = 180;
use serde::{Deserialize, Serialize};
use silkbom::format::OutputUnit;
use silkbom::html::config::HtmlConfig;

use crate::i18n::{tr, EN, ZH_CN};
use crate::theme::AccentChoice;

/// 界面语言。核心没有 locale 状态，这个值只属于 GUI 设置。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocaleChoice {
    /// 按系统语言标签解析；zh* → 简体中文，其余 → English。
    System,
    #[default]
    ZhCn,
    En,
}

impl LocaleChoice {
    pub const ALL: [Self; 3] = [Self::System, Self::En, Self::ZhCn];

    /// 字典 key；枚举只表达身份，文案在 `label()` 里查表。
    pub fn label_key(self) -> &'static str {
        match self {
            Self::System => "settings.locale.system",
            Self::ZhCn => "settings.locale.zh_cn",
            Self::En => "settings.locale.en",
        }
    }

    pub fn label(self) -> String {
        tr(self.label_key())
    }

    /// 传给 `rust_i18n::set_locale` 的标识；System 档在运行时解析。
    pub fn locale(self) -> String {
        match self {
            Self::System => system_locale(),
            Self::ZhCn => ZH_CN.to_owned(),
            Self::En => EN.to_owned(),
        }
    }
}

/// 把 OS 语言标签收敛到已内置的两份字典；未知标签走 fallback 英文。
pub fn locale_from_tag(tag: &str) -> &'static str {
    let normalized = tag.trim().to_lowercase().replace('_', "-");
    if normalized.starts_with("zh") {
        ZH_CN
    } else {
        EN
    }
}

/// 当前系统的界面语言；拿不到标签时回退英文，与字典 fallback 一致。
pub fn system_locale() -> String {
    locale_from_tag(&sys_locale::get_locale().unwrap_or_default()).to_owned()
}

/// GUI 主题偏好，与 egui 的主题枚举一一对应。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    pub const ALL: [ThemeChoice; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::System => "settings.theme.system",
            Self::Light => "settings.theme.light",
            Self::Dark => "settings.theme.dark",
        }
    }

    /// 下拉框中的显示文案。
    pub fn label(self) -> String {
        tr(self.label_key())
    }
}

impl From<ThemeChoice> for egui::ThemePreference {
    fn from(value: ThemeChoice) -> Self {
        match value {
            ThemeChoice::System => Self::System,
            ThemeChoice::Light => Self::Light,
            ThemeChoice::Dark => Self::Dark,
        }
    }
}

/// 第一引脚高亮的可编辑值；文案 → `config.highlight_pin1`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pin1Highlight {
    #[default]
    None,
    All,
    Selected,
}

impl Pin1Highlight {
    pub const ALL: [Self; 3] = [Self::None, Self::All, Self::Selected];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::None => "settings.pin1.none",
            Self::All => "settings.pin1.all",
            Self::Selected => "settings.pin1.selected",
        }
    }

    pub fn label(self) -> String {
        tr(self.label_key())
    }

    pub fn as_config(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::All => "all",
            Self::Selected => "selected",
        }
    }
}

/// BOM 布局的可编辑值；文案 → `config.bom_view`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BomView {
    #[default]
    LeftRight,
    TopBottom,
    BomOnly,
    CanvasOnlyLr,
    CanvasOnlyTb,
}

impl BomView {
    pub const ALL: [Self; 5] = [
        Self::LeftRight,
        Self::TopBottom,
        Self::BomOnly,
        Self::CanvasOnlyLr,
        Self::CanvasOnlyTb,
    ];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::LeftRight => "settings.bom.left_right",
            Self::TopBottom => "settings.bom.top_bottom",
            Self::BomOnly => "settings.bom.only",
            Self::CanvasOnlyLr => "settings.bom.canvas_lr",
            Self::CanvasOnlyTb => "settings.bom.canvas_tb",
        }
    }

    pub fn label(self) -> String {
        tr(self.label_key())
    }

    pub fn as_config(self) -> &'static str {
        match self {
            Self::LeftRight => "left-right",
            Self::TopBottom => "top-bottom",
            Self::BomOnly => "bom-only",
            Self::CanvasOnlyLr => "canvas-only-lr",
            Self::CanvasOnlyTb => "canvas-only-tb",
        }
    }
}

/// BOM 视图组成；对齐 HTML 顶栏「仅 BOM / BOM+PCB / 仅 PCB」。
/// 与方向组合后写入 `config.bomlayout` 的五态值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BomViewMode {
    BomOnly,
    #[default]
    BomCanvas,
    CanvasOnly,
}

impl BomViewMode {
    pub const ALL: [Self; 3] = [Self::BomOnly, Self::BomCanvas, Self::CanvasOnly];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::BomOnly => "settings.bom.view_bom_only",
            Self::BomCanvas => "settings.bom.view_bom_canvas",
            Self::CanvasOnly => "settings.bom.view_canvas_only",
        }
    }

    pub fn label(self) -> String {
        tr(self.label_key())
    }
}

/// BOM 布局方向；对齐 HTML 顶栏「左右排布 / 上下排布」。
/// BOM+PCB 时控制 BOM 与 PCB 的相对方向；仅 PCB 时控制顶层与底层的相对方向。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CanvasDir {
    #[default]
    LeftRight,
    TopBottom,
}

impl CanvasDir {
    pub const ALL: [Self; 2] = [Self::LeftRight, Self::TopBottom];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::LeftRight => "settings.bom.left_right",
            Self::TopBottom => "settings.bom.top_bottom",
        }
    }

    pub fn label(self) -> String {
        tr(self.label_key())
    }
}

impl BomView {
    /// 五态 `bomlayout` 拆出的视图组成。
    pub fn view_mode(self) -> BomViewMode {
        match self {
            Self::BomOnly => BomViewMode::BomOnly,
            Self::LeftRight | Self::TopBottom => BomViewMode::BomCanvas,
            Self::CanvasOnlyLr | Self::CanvasOnlyTb => BomViewMode::CanvasOnly,
        }
    }

    /// 五态 `bomlayout` 拆出的方向；仅 BOM 无方向（HTML 也会禁用方向组）。
    pub fn dir(self) -> Option<CanvasDir> {
        match self {
            Self::LeftRight | Self::CanvasOnlyLr => Some(CanvasDir::LeftRight),
            Self::TopBottom | Self::CanvasOnlyTb => Some(CanvasDir::TopBottom),
            Self::BomOnly => None,
        }
    }

    /// 按 HTML `setViewMode()` / `setCanvasDir()` 的规则合成五态值。
    /// 仅 BOM 时忽略方向；其余两态按最近方向落到对应的 `bomlayout`。
    pub fn from_mode_dir(mode: BomViewMode, dir: CanvasDir) -> Self {
        match (mode, dir) {
            (BomViewMode::BomOnly, _) => Self::BomOnly,
            (BomViewMode::BomCanvas, CanvasDir::LeftRight) => Self::LeftRight,
            (BomViewMode::BomCanvas, CanvasDir::TopBottom) => Self::TopBottom,
            (BomViewMode::CanvasOnly, CanvasDir::LeftRight) => Self::CanvasOnlyLr,
            (BomViewMode::CanvasOnly, CanvasDir::TopBottom) => Self::CanvasOnlyTb,
        }
    }
}

/// 画布层视图的可编辑值；文案 → `config.layer_view`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerView {
    #[default]
    Both,
    Front,
    Back,
}

impl LayerView {
    pub const ALL: [Self; 3] = [Self::Both, Self::Front, Self::Back];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Both => "settings.layer.both",
            Self::Front => "settings.layer.front",
            Self::Back => "settings.layer.back",
        }
    }

    pub fn label(self) -> String {
        tr(self.label_key())
    }

    pub fn as_config(self) -> &'static str {
        match self {
            Self::Both => "FB",
            Self::Front => "F",
            Self::Back => "B",
        }
    }
}

/// 生成 HTML 的主题三态；文案 → `config.theme`。
/// 与 GUI 自身的 `ThemeChoice` 完全独立。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HtmlTheme {
    #[default]
    System,
    Light,
    Dark,
}

impl HtmlTheme {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::System => "settings.html_theme.system",
            Self::Light => "settings.html_theme.light",
            Self::Dark => "settings.html_theme.dark",
        }
    }

    pub fn label(self) -> String {
        tr(self.label_key())
    }

    pub fn as_config(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

/// 生成 HTML 的界面语言；文案 → `config.language`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HtmlLanguage {
    #[default]
    System,
    ZhCn,
    En,
}

impl HtmlLanguage {
    pub const ALL: [Self; 3] = [Self::System, Self::ZhCn, Self::En];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::System => "settings.html_language.system",
            Self::ZhCn => "settings.html_language.zh_cn",
            Self::En => "settings.html_language.en",
        }
    }

    pub fn label(self) -> String {
        tr(self.label_key())
    }

    pub fn as_config(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::ZhCn => "zh-CN",
            Self::En => "en",
        }
    }
}

/// BOM 行的分组方式；文案 → `config.bom_mode`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BomMode {
    #[default]
    Ungrouped,
    Grouped,
    Netlist,
}

impl BomMode {
    pub const ALL: [Self; 3] = [Self::Ungrouped, Self::Grouped, Self::Netlist];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Ungrouped => "settings.bom_mode.ungrouped",
            Self::Grouped => "settings.bom_mode.grouped",
            Self::Netlist => "settings.bom_mode.netlist",
        }
    }

    pub fn label(self) -> String {
        tr(self.label_key())
    }

    pub fn as_config(self) -> &'static str {
        match self {
            Self::Ungrouped => "ungrouped",
            Self::Grouped => "grouped",
            Self::Netlist => "netlist",
        }
    }
}

/// 可持久化设置集合。默认值对齐 CLI 默认行为。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub theme: ThemeChoice,
    /// 界面语言。只影响 UI 文案，不进入 `HtmlConfig`，也不改日志正文。
    pub locale: LocaleChoice,
    /// GUI 强调色。只影响界面，不进入 `HtmlConfig`。
    pub accent: AccentChoice,
    /// IBOM output unit. Auto follows the BRD header's declared unit.
    pub unit: OutputUnit,
    pub template_dir: Option<PathBuf>,
    pub output_dir: Option<PathBuf>,
    pub max_workers: usize,
    // 以下字段对应暴露给 GUI 的 HtmlConfig 子集（36 项）。
    pub html_theme: HtmlTheme,
    pub html_language: HtmlLanguage,
    pub show_pads: bool,
    pub show_fabrication: bool,
    pub fabrication_text_visible: bool,
    pub fabrication_edge_visible: bool,
    pub fabrication_graphics_visible: bool,
    pub show_silkscreen: bool,
    pub silk_text_visible: bool,
    pub silk_graphics_visible: bool,
    pub references_visible: bool,
    pub values_visible: bool,
    pub pad_numbers_visible: bool,
    pub text_stroke: bool,
    /// 百分比整数存储，避免 f64 破坏 `Eq`；写 HTML 时 /100.0。
    pub label_ratio_ref_pct: i32,
    pub label_ratio_value_pct: i32,
    pub label_ratio_pad_pct: i32,
    pub tracks_visible: bool,
    pub zones_visible: bool,
    pub dnp_outline: bool,
    pub highlight_pin1: Pin1Highlight,
    pub redraw_on_drag: bool,
    pub highlight_row_on_click: bool,
    pub auto_locate_on_row_click: bool,
    /// 用户可见的角度（度），按 5° 步进；写 HTML 时换算成档位。
    pub board_rotation: i32,
    pub offset_back_rotation: bool,
    pub bom_view: BomView,
    /// 最近一次排布方向；仅 BOM 时仍保留，供切回 BOM+PCB / 仅 PCB 时恢复。
    pub canvas_dir: CanvasDir,
    pub layer_view: LayerView,
    pub bom_mode: BomMode,
    /// 百分比整数存储，避免 f64 破坏 `Eq`；写 HTML 时 /100.0。
    pub bom_split_ratio_pct: i32,
    pub canvas_split_ratio_pct: i32,
    pub group_selects_filtered: bool,
    pub exact_ref_mode: bool,
    pub checkboxes: Vec<String>,
    pub mark_when_checked: String,
    pub fields: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::System,
            locale: LocaleChoice::ZhCn,
            accent: AccentChoice::default(),
            unit: OutputUnit::Auto,
            template_dir: None,
            output_dir: None,
            max_workers: 1,
            html_theme: HtmlTheme::System,
            html_language: HtmlLanguage::System,
            show_pads: true,
            show_fabrication: false,
            fabrication_text_visible: false,
            fabrication_edge_visible: true,
            fabrication_graphics_visible: true,
            show_silkscreen: true,
            silk_text_visible: true,
            silk_graphics_visible: true,
            references_visible: true,
            values_visible: false,
            pad_numbers_visible: true,
            text_stroke: false,
            label_ratio_ref_pct: 40,
            label_ratio_value_pct: 40,
            label_ratio_pad_pct: 40,
            tracks_visible: true,
            zones_visible: true,
            dnp_outline: false,
            highlight_pin1: Pin1Highlight::None,
            redraw_on_drag: true,
            highlight_row_on_click: true,
            auto_locate_on_row_click: true,
            board_rotation: 0,
            offset_back_rotation: false,
            bom_view: BomView::LeftRight,
            canvas_dir: CanvasDir::LeftRight,
            layer_view: LayerView::Both,
            bom_mode: BomMode::Ungrouped,
            bom_split_ratio_pct: 50,
            canvas_split_ratio_pct: 50,
            group_selects_filtered: false,
            exact_ref_mode: false,
            checkboxes: vec!["已焊接".to_owned(), "空贴".to_owned()],
            mark_when_checked: "已焊接".to_owned(),
            fields: vec!["Value".to_owned(), "Footprint".to_owned()],
        }
    }
}

/// 列表文本 → 字符串列表。`,` 分隔，`\,` 表示字面逗号，`\\` 表示字面反斜杠。
/// 空文本是空列表；非法转义按字面处理，永不 panic。
pub fn parse_list(text: &str) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut items = Vec::new();
    let mut current = String::new();
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => {
                if let Some(next) = chars.next() {
                    current.push(next);
                } else {
                    // 结尾的反斜杠没有可转义对象，保留为字面字符。
                    current.push('\\');
                }
            }
            ',' => items.push(std::mem::take(&mut current)),
            _ => current.push(ch),
        }
    }
    items.push(current);
    items
}

/// 字符串列表 → 列表文本；与 [`parse_list`] 互逆。
pub fn format_list(items: &[String]) -> String {
    let mut out = String::new();
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        for ch in item.chars() {
            match ch {
                '\\' => out.push_str("\\\\"),
                ',' => out.push_str("\\,"),
                _ => out.push(ch),
            }
        }
    }
    out
}

/// 方向是纯 GUI 状态，不进入 `HtmlConfig`；沿用独立键持久化。
const CANVAS_DIR_STORAGE_KEY: &str = "silkbom.gui.bom_canvas_dir";

impl Settings {
    /// 从 storage 逐字段读取；反序列化失败或键缺失时回退默认值。
    pub fn load(storage: &dyn Storage) -> Self {
        let defaults = Self::default();
        let bom_view =
            eframe::get_value(storage, GuiField::HtmlBomView.key()).unwrap_or(defaults.bom_view);
        Self {
            theme: eframe::get_value(storage, GuiField::Theme.key()).unwrap_or(defaults.theme),
            locale: eframe::get_value(storage, GuiField::Locale.key()).unwrap_or(defaults.locale),
            accent: eframe::get_value(storage, GuiField::Accent.key()).unwrap_or(defaults.accent),
            unit: eframe::get_value(storage, GuiField::Unit.key()).unwrap_or(defaults.unit),
            template_dir: eframe::get_value(storage, GuiField::TemplateDir.key())
                .unwrap_or(defaults.template_dir),
            output_dir: eframe::get_value(storage, GuiField::OutputDir.key())
                .unwrap_or(defaults.output_dir),
            max_workers: eframe::get_value(storage, GuiField::MaxWorkers.key())
                .filter(|n| (1..=2).contains(n))
                .unwrap_or(defaults.max_workers),
            html_theme: eframe::get_value(storage, GuiField::HtmlTheme.key())
                .unwrap_or(defaults.html_theme),
            html_language: eframe::get_value(storage, GuiField::HtmlLanguage.key())
                .unwrap_or(defaults.html_language),
            show_pads: eframe::get_value(storage, GuiField::HtmlShowPads.key())
                .unwrap_or(defaults.show_pads),
            show_fabrication: eframe::get_value(storage, GuiField::HtmlShowFabrication.key())
                .unwrap_or(defaults.show_fabrication),
            fabrication_text_visible: eframe::get_value(
                storage,
                GuiField::HtmlFabricationTextVisible.key(),
            )
            .unwrap_or(defaults.fabrication_text_visible),
            fabrication_edge_visible: eframe::get_value(
                storage,
                GuiField::HtmlFabricationEdgeVisible.key(),
            )
            .unwrap_or(defaults.fabrication_edge_visible),
            fabrication_graphics_visible: eframe::get_value(
                storage,
                GuiField::HtmlFabricationGraphicsVisible.key(),
            )
            .unwrap_or(defaults.fabrication_graphics_visible),
            show_silkscreen: eframe::get_value(storage, GuiField::HtmlShowSilkscreen.key())
                .unwrap_or(defaults.show_silkscreen),
            silk_text_visible: eframe::get_value(storage, GuiField::HtmlSilkTextVisible.key())
                .unwrap_or(defaults.silk_text_visible),
            silk_graphics_visible: eframe::get_value(
                storage,
                GuiField::HtmlSilkGraphicsVisible.key(),
            )
            .unwrap_or(defaults.silk_graphics_visible),
            references_visible: eframe::get_value(storage, GuiField::HtmlReferencesVisible.key())
                .unwrap_or(defaults.references_visible),
            values_visible: eframe::get_value(storage, GuiField::HtmlValuesVisible.key())
                .unwrap_or(defaults.values_visible),
            pad_numbers_visible: eframe::get_value(storage, GuiField::HtmlPadNumbersVisible.key())
                .unwrap_or(defaults.pad_numbers_visible),
            text_stroke: eframe::get_value(storage, GuiField::HtmlTextStroke.key())
                .unwrap_or(defaults.text_stroke),
            label_ratio_ref_pct: eframe::get_value(storage, GuiField::HtmlLabelRatioRef.key())
                .unwrap_or(defaults.label_ratio_ref_pct),
            label_ratio_value_pct: eframe::get_value(storage, GuiField::HtmlLabelRatioValue.key())
                .unwrap_or(defaults.label_ratio_value_pct),
            label_ratio_pad_pct: eframe::get_value(storage, GuiField::HtmlLabelRatioPad.key())
                .unwrap_or(defaults.label_ratio_pad_pct),
            tracks_visible: eframe::get_value(storage, GuiField::HtmlTracksVisible.key())
                .unwrap_or(defaults.tracks_visible),
            zones_visible: eframe::get_value(storage, GuiField::HtmlZonesVisible.key())
                .unwrap_or(defaults.zones_visible),
            dnp_outline: eframe::get_value(storage, GuiField::HtmlDnpOutline.key())
                .unwrap_or(defaults.dnp_outline),
            highlight_pin1: eframe::get_value(storage, GuiField::HtmlHighlightPin1.key())
                .unwrap_or(defaults.highlight_pin1),
            redraw_on_drag: eframe::get_value(storage, GuiField::HtmlRedrawOnDrag.key())
                .unwrap_or(defaults.redraw_on_drag),
            highlight_row_on_click: eframe::get_value(
                storage,
                GuiField::HtmlHighlightRowOnClick.key(),
            )
            .unwrap_or(defaults.highlight_row_on_click),
            auto_locate_on_row_click: eframe::get_value(
                storage,
                GuiField::HtmlAutoLocateOnRowClick.key(),
            )
            .unwrap_or(defaults.auto_locate_on_row_click),
            board_rotation: eframe::get_value(storage, GuiField::HtmlBoardRotation.key())
                .unwrap_or(defaults.board_rotation),
            offset_back_rotation: eframe::get_value(
                storage,
                GuiField::HtmlOffsetBackRotation.key(),
            )
            .unwrap_or(defaults.offset_back_rotation),
            bom_view,
            canvas_dir: eframe::get_value(storage, CANVAS_DIR_STORAGE_KEY)
                .or_else(|| bom_view.dir())
                .unwrap_or(defaults.canvas_dir),
            layer_view: eframe::get_value(storage, GuiField::HtmlLayerView.key())
                .unwrap_or(defaults.layer_view),
            bom_mode: eframe::get_value(storage, GuiField::HtmlBomMode.key())
                .unwrap_or(defaults.bom_mode),
            bom_split_ratio_pct: eframe::get_value(storage, GuiField::HtmlBomSplitRatio.key())
                .unwrap_or(defaults.bom_split_ratio_pct),
            canvas_split_ratio_pct: eframe::get_value(
                storage,
                GuiField::HtmlCanvasSplitRatio.key(),
            )
            .unwrap_or(defaults.canvas_split_ratio_pct),
            group_selects_filtered: eframe::get_value(
                storage,
                GuiField::HtmlGroupSelectsFiltered.key(),
            )
            .unwrap_or(defaults.group_selects_filtered),
            exact_ref_mode: eframe::get_value(storage, GuiField::HtmlExactRefMode.key())
                .unwrap_or(defaults.exact_ref_mode),
            checkboxes: eframe::get_value(storage, GuiField::HtmlCheckboxes.key())
                .unwrap_or_else(|| defaults.checkboxes.clone()),
            mark_when_checked: eframe::get_value(storage, GuiField::HtmlMarkWhenChecked.key())
                .unwrap_or_else(|| defaults.mark_when_checked.clone()),
            fields: eframe::get_value(storage, GuiField::HtmlFields.key())
                .unwrap_or_else(|| defaults.fields.clone()),
        }
    }

    /// 逐字段写回 storage（底层 RON）。
    pub fn save(&self, storage: &mut dyn Storage) {
        eframe::set_value(storage, GuiField::Theme.key(), &self.theme);
        eframe::set_value(storage, GuiField::Locale.key(), &self.locale);
        eframe::set_value(storage, GuiField::Accent.key(), &self.accent);
        eframe::set_value(storage, GuiField::Unit.key(), &self.unit);
        eframe::set_value(storage, GuiField::TemplateDir.key(), &self.template_dir);
        eframe::set_value(storage, GuiField::OutputDir.key(), &self.output_dir);
        eframe::set_value(storage, GuiField::MaxWorkers.key(), &self.max_workers);
        eframe::set_value(storage, GuiField::HtmlTheme.key(), &self.html_theme);
        eframe::set_value(storage, GuiField::HtmlLanguage.key(), &self.html_language);
        eframe::set_value(storage, GuiField::HtmlShowPads.key(), &self.show_pads);
        eframe::set_value(
            storage,
            GuiField::HtmlShowFabrication.key(),
            &self.show_fabrication,
        );
        eframe::set_value(
            storage,
            GuiField::HtmlFabricationTextVisible.key(),
            &self.fabrication_text_visible,
        );
        eframe::set_value(
            storage,
            GuiField::HtmlFabricationEdgeVisible.key(),
            &self.fabrication_edge_visible,
        );
        eframe::set_value(
            storage,
            GuiField::HtmlFabricationGraphicsVisible.key(),
            &self.fabrication_graphics_visible,
        );
        eframe::set_value(
            storage,
            GuiField::HtmlShowSilkscreen.key(),
            &self.show_silkscreen,
        );
        eframe::set_value(
            storage,
            GuiField::HtmlSilkTextVisible.key(),
            &self.silk_text_visible,
        );
        eframe::set_value(
            storage,
            GuiField::HtmlSilkGraphicsVisible.key(),
            &self.silk_graphics_visible,
        );
        eframe::set_value(
            storage,
            GuiField::HtmlReferencesVisible.key(),
            &self.references_visible,
        );
        eframe::set_value(
            storage,
            GuiField::HtmlValuesVisible.key(),
            &self.values_visible,
        );
        eframe::set_value(
            storage,
            GuiField::HtmlPadNumbersVisible.key(),
            &self.pad_numbers_visible,
        );
        eframe::set_value(storage, GuiField::HtmlTextStroke.key(), &self.text_stroke);
        eframe::set_value(
            storage,
            GuiField::HtmlLabelRatioRef.key(),
            &self.label_ratio_ref_pct,
        );
        eframe::set_value(
            storage,
            GuiField::HtmlLabelRatioValue.key(),
            &self.label_ratio_value_pct,
        );
        eframe::set_value(
            storage,
            GuiField::HtmlLabelRatioPad.key(),
            &self.label_ratio_pad_pct,
        );
        eframe::set_value(
            storage,
            GuiField::HtmlTracksVisible.key(),
            &self.tracks_visible,
        );
        eframe::set_value(
            storage,
            GuiField::HtmlZonesVisible.key(),
            &self.zones_visible,
        );
        eframe::set_value(storage, GuiField::HtmlDnpOutline.key(), &self.dnp_outline);
        eframe::set_value(
            storage,
            GuiField::HtmlHighlightPin1.key(),
            &self.highlight_pin1,
        );
        eframe::set_value(
            storage,
            GuiField::HtmlRedrawOnDrag.key(),
            &self.redraw_on_drag,
        );
        eframe::set_value(
            storage,
            GuiField::HtmlHighlightRowOnClick.key(),
            &self.highlight_row_on_click,
        );
        eframe::set_value(
            storage,
            GuiField::HtmlAutoLocateOnRowClick.key(),
            &self.auto_locate_on_row_click,
        );
        eframe::set_value(
            storage,
            GuiField::HtmlBoardRotation.key(),
            &self.board_rotation,
        );
        eframe::set_value(
            storage,
            GuiField::HtmlOffsetBackRotation.key(),
            &self.offset_back_rotation,
        );
        eframe::set_value(storage, GuiField::HtmlBomView.key(), &self.bom_view);
        eframe::set_value(storage, CANVAS_DIR_STORAGE_KEY, &self.canvas_dir);
        eframe::set_value(storage, GuiField::HtmlLayerView.key(), &self.layer_view);
        eframe::set_value(storage, GuiField::HtmlBomMode.key(), &self.bom_mode);
        eframe::set_value(
            storage,
            GuiField::HtmlBomSplitRatio.key(),
            &self.bom_split_ratio_pct,
        );
        eframe::set_value(
            storage,
            GuiField::HtmlCanvasSplitRatio.key(),
            &self.canvas_split_ratio_pct,
        );
        eframe::set_value(
            storage,
            GuiField::HtmlGroupSelectsFiltered.key(),
            &self.group_selects_filtered,
        );
        eframe::set_value(
            storage,
            GuiField::HtmlExactRefMode.key(),
            &self.exact_ref_mode,
        );
        eframe::set_value(storage, GuiField::HtmlCheckboxes.key(), &self.checkboxes);
        eframe::set_value(
            storage,
            GuiField::HtmlMarkWhenChecked.key(),
            &self.mark_when_checked,
        );
        eframe::set_value(storage, GuiField::HtmlFields.key(), &self.fields);
    }

    /// 把单个字段恢复为默认值；由 `App::save` 在退出时持久化。
    pub fn reset_field(&mut self, field: GuiField) {
        let defaults = Self::default();
        match field {
            GuiField::Theme => self.theme = defaults.theme,
            GuiField::Locale => self.locale = defaults.locale,
            GuiField::Accent => self.accent = defaults.accent,
            GuiField::Unit => self.unit = defaults.unit,
            GuiField::TemplateDir => self.template_dir = defaults.template_dir,
            GuiField::OutputDir => self.output_dir = defaults.output_dir,
            GuiField::MaxWorkers => self.max_workers = defaults.max_workers,
            GuiField::HtmlTheme => self.html_theme = defaults.html_theme,
            GuiField::HtmlLanguage => self.html_language = defaults.html_language,
            GuiField::HtmlShowPads => self.show_pads = defaults.show_pads,
            GuiField::HtmlShowFabrication => {
                self.show_fabrication = defaults.show_fabrication;
            }
            GuiField::HtmlFabricationTextVisible => {
                self.fabrication_text_visible = defaults.fabrication_text_visible;
            }
            GuiField::HtmlFabricationEdgeVisible => {
                self.fabrication_edge_visible = defaults.fabrication_edge_visible;
            }
            GuiField::HtmlFabricationGraphicsVisible => {
                self.fabrication_graphics_visible = defaults.fabrication_graphics_visible;
            }
            GuiField::HtmlShowSilkscreen => self.show_silkscreen = defaults.show_silkscreen,
            GuiField::HtmlSilkTextVisible => {
                self.silk_text_visible = defaults.silk_text_visible;
            }
            GuiField::HtmlSilkGraphicsVisible => {
                self.silk_graphics_visible = defaults.silk_graphics_visible;
            }
            GuiField::HtmlReferencesVisible => {
                self.references_visible = defaults.references_visible;
            }
            GuiField::HtmlValuesVisible => self.values_visible = defaults.values_visible,
            GuiField::HtmlPadNumbersVisible => {
                self.pad_numbers_visible = defaults.pad_numbers_visible;
            }
            GuiField::HtmlTextStroke => self.text_stroke = defaults.text_stroke,
            GuiField::HtmlLabelRatioRef => {
                self.label_ratio_ref_pct = defaults.label_ratio_ref_pct;
            }
            GuiField::HtmlLabelRatioValue => {
                self.label_ratio_value_pct = defaults.label_ratio_value_pct;
            }
            GuiField::HtmlLabelRatioPad => {
                self.label_ratio_pad_pct = defaults.label_ratio_pad_pct;
            }
            GuiField::HtmlTracksVisible => self.tracks_visible = defaults.tracks_visible,
            GuiField::HtmlZonesVisible => self.zones_visible = defaults.zones_visible,
            GuiField::HtmlDnpOutline => self.dnp_outline = defaults.dnp_outline,
            GuiField::HtmlHighlightPin1 => self.highlight_pin1 = defaults.highlight_pin1,
            GuiField::HtmlRedrawOnDrag => self.redraw_on_drag = defaults.redraw_on_drag,
            GuiField::HtmlHighlightRowOnClick => {
                self.highlight_row_on_click = defaults.highlight_row_on_click;
            }
            GuiField::HtmlAutoLocateOnRowClick => {
                self.auto_locate_on_row_click = defaults.auto_locate_on_row_click;
            }
            GuiField::HtmlBoardRotation => self.board_rotation = defaults.board_rotation,
            GuiField::HtmlOffsetBackRotation => {
                self.offset_back_rotation = defaults.offset_back_rotation;
            }
            GuiField::HtmlBomView => {
                self.bom_view = defaults.bom_view;
                self.canvas_dir = defaults.canvas_dir;
            }
            GuiField::HtmlLayerView => self.layer_view = defaults.layer_view,
            GuiField::HtmlBomMode => self.bom_mode = defaults.bom_mode,
            GuiField::HtmlBomSplitRatio => {
                self.bom_split_ratio_pct = defaults.bom_split_ratio_pct;
            }
            GuiField::HtmlCanvasSplitRatio => {
                self.canvas_split_ratio_pct = defaults.canvas_split_ratio_pct;
            }
            GuiField::HtmlGroupSelectsFiltered => {
                self.group_selects_filtered = defaults.group_selects_filtered;
            }
            GuiField::HtmlExactRefMode => self.exact_ref_mode = defaults.exact_ref_mode,
            GuiField::HtmlCheckboxes => self.checkboxes = defaults.checkboxes,
            GuiField::HtmlMarkWhenChecked => {
                self.mark_when_checked = defaults.mark_when_checked;
            }
            GuiField::HtmlFields => self.fields = defaults.fields,
        }
    }

    /// 纯函数：把用户可见的枚举/列表翻译成 `HtmlConfig`。
    /// 只映射 36 个暴露字段；`kicad_text_formatting`/`source_sha16`/`ibom_version`
    /// 取 CLI 默认值，GUI 主题（`ThemeChoice`）不参与。
    pub fn html_config(&self) -> HtmlConfig {
        HtmlConfig {
            theme: self.html_theme.as_config().to_owned(),
            language: self.html_language.as_config().to_owned(),
            show_pads: self.show_pads,
            show_fabrication: self.show_fabrication,
            fabrication_text_visible: self.fabrication_text_visible,
            fabrication_edge_visible: self.fabrication_edge_visible,
            fabrication_graphics_visible: self.fabrication_graphics_visible,
            show_silkscreen: self.show_silkscreen,
            silk_text_visible: self.silk_text_visible,
            silk_graphics_visible: self.silk_graphics_visible,
            references_visible: self.references_visible,
            values_visible: self.values_visible,
            pad_numbers_visible: self.pad_numbers_visible,
            text_stroke: self.text_stroke,
            label_ratio_ref: self.label_ratio_ref_pct as f64 / 100.0,
            label_ratio_value: self.label_ratio_value_pct as f64 / 100.0,
            label_ratio_pad: self.label_ratio_pad_pct as f64 / 100.0,
            tracks_visible: self.tracks_visible,
            zones_visible: self.zones_visible,
            dnp_outline: self.dnp_outline,
            highlight_pin1: self.highlight_pin1.as_config().to_owned(),
            redraw_on_drag: self.redraw_on_drag,
            highlight_row_on_click: self.highlight_row_on_click,
            auto_locate_on_row_click: self.auto_locate_on_row_click,
            board_rotation: self.board_rotation / BOARD_ROTATION_STEP_DEG,
            offset_back_rotation: self.offset_back_rotation,
            bom_view: self.bom_view.as_config().to_owned(),
            layer_view: self.layer_view.as_config().to_owned(),
            bom_mode: self.bom_mode.as_config().to_owned(),
            bom_split_ratio: self.bom_split_ratio_pct as f64 / 100.0,
            canvas_split_ratio: self.canvas_split_ratio_pct as f64 / 100.0,
            group_selects_filtered: self.group_selects_filtered,
            exact_ref_mode: self.exact_ref_mode,
            checkboxes: format_list(&self.checkboxes),
            mark_when_checked: self.mark_when_checked.clone(),
            fields: self.fields.clone(),
            ..HtmlConfig::default()
        }
    }
}

/// 设置页分组。分组归属也是单一来源，页面只按组遍历。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsGroup {
    Appearance,
    Conversion,
    Html,
}

impl SettingsGroup {
    pub const ALL: [Self; 3] = [Self::Appearance, Self::Conversion, Self::Html];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Appearance => "settings.group.appearance",
            Self::Conversion => "settings.group.conversion",
            Self::Html => "settings.group.html",
        }
    }

    pub fn label(self) -> String {
        tr(self.label_key())
    }
}

/// HTML 参数页的次级分组。字段归属在这里单一声明，页面只按组遍历。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HtmlSection {
    Appearance,
    LayersColors,
    ComponentText,
    Layout,
    Interaction,
}

impl HtmlSection {
    pub const ALL: [Self; 5] = [
        Self::Appearance,
        Self::LayersColors,
        Self::ComponentText,
        Self::Layout,
        Self::Interaction,
    ];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Appearance => "settings.section.appearance",
            Self::LayersColors => "settings.section.layers_colors",
            Self::ComponentText => "settings.section.component_text",
            Self::Layout => "settings.section.layout",
            Self::Interaction => "settings.section.interaction",
        }
    }

    pub fn label(self) -> String {
        tr(self.label_key())
    }

    pub fn contains(self, field: GuiField) -> bool {
        match self {
            Self::Appearance => {
                matches!(field, GuiField::HtmlTheme | GuiField::HtmlLanguage)
            }
            Self::LayersColors => matches!(
                field,
                GuiField::HtmlShowPads
                    | GuiField::HtmlTracksVisible
                    | GuiField::HtmlZonesVisible
                    | GuiField::HtmlDnpOutline
                    | GuiField::HtmlShowFabrication
                    | GuiField::HtmlFabricationTextVisible
                    | GuiField::HtmlFabricationEdgeVisible
                    | GuiField::HtmlFabricationGraphicsVisible
                    | GuiField::HtmlShowSilkscreen
                    | GuiField::HtmlSilkTextVisible
                    | GuiField::HtmlSilkGraphicsVisible
            ),
            Self::ComponentText => matches!(
                field,
                GuiField::HtmlReferencesVisible
                    | GuiField::HtmlValuesVisible
                    | GuiField::HtmlPadNumbersVisible
                    | GuiField::HtmlTextStroke
                    | GuiField::HtmlLabelRatioRef
                    | GuiField::HtmlLabelRatioValue
                    | GuiField::HtmlLabelRatioPad
            ),
            Self::Layout => matches!(
                field,
                GuiField::HtmlBoardRotation
                    | GuiField::HtmlOffsetBackRotation
                    | GuiField::HtmlBomView
                    | GuiField::HtmlLayerView
                    | GuiField::HtmlBomMode
                    | GuiField::HtmlBomSplitRatio
                    | GuiField::HtmlCanvasSplitRatio
            ),
            Self::Interaction => matches!(
                field,
                GuiField::HtmlHighlightPin1
                    | GuiField::HtmlHighlightRowOnClick
                    | GuiField::HtmlRedrawOnDrag
                    | GuiField::HtmlAutoLocateOnRowClick
                    | GuiField::HtmlGroupSelectsFiltered
                    | GuiField::HtmlExactRefMode
                    | GuiField::HtmlCheckboxes
                    | GuiField::HtmlMarkWhenChecked
                    | GuiField::HtmlFields
            ),
        }
    }
}

/// 设置字段标识。`key`/`label` 是 UI 文案的唯一来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GuiField {
    Theme,
    Locale,
    Accent,
    Unit,
    TemplateDir,
    OutputDir,
    MaxWorkers,
    HtmlTheme,
    HtmlLanguage,
    HtmlShowPads,
    HtmlShowFabrication,
    HtmlFabricationTextVisible,
    HtmlFabricationEdgeVisible,
    HtmlFabricationGraphicsVisible,
    HtmlShowSilkscreen,
    HtmlSilkTextVisible,
    HtmlSilkGraphicsVisible,
    HtmlReferencesVisible,
    HtmlValuesVisible,
    HtmlPadNumbersVisible,
    HtmlTextStroke,
    HtmlLabelRatioRef,
    HtmlLabelRatioValue,
    HtmlLabelRatioPad,
    HtmlTracksVisible,
    HtmlZonesVisible,
    HtmlDnpOutline,
    HtmlHighlightPin1,
    HtmlRedrawOnDrag,
    HtmlHighlightRowOnClick,
    HtmlAutoLocateOnRowClick,
    HtmlBoardRotation,
    HtmlOffsetBackRotation,
    HtmlBomView,
    HtmlLayerView,
    HtmlBomMode,
    HtmlBomSplitRatio,
    HtmlCanvasSplitRatio,
    HtmlGroupSelectsFiltered,
    HtmlExactRefMode,
    HtmlCheckboxes,
    HtmlMarkWhenChecked,
    HtmlFields,
}

impl GuiField {
    pub const ALL: [GuiField; 43] = [
        Self::Theme,
        Self::Locale,
        Self::Accent,
        Self::Unit,
        Self::TemplateDir,
        Self::OutputDir,
        Self::MaxWorkers,
        Self::HtmlTheme,
        Self::HtmlLanguage,
        Self::HtmlShowPads,
        Self::HtmlShowFabrication,
        Self::HtmlFabricationTextVisible,
        Self::HtmlFabricationEdgeVisible,
        Self::HtmlFabricationGraphicsVisible,
        Self::HtmlShowSilkscreen,
        Self::HtmlSilkTextVisible,
        Self::HtmlSilkGraphicsVisible,
        Self::HtmlReferencesVisible,
        Self::HtmlValuesVisible,
        Self::HtmlPadNumbersVisible,
        Self::HtmlTextStroke,
        Self::HtmlLabelRatioRef,
        Self::HtmlLabelRatioValue,
        Self::HtmlLabelRatioPad,
        Self::HtmlTracksVisible,
        Self::HtmlZonesVisible,
        Self::HtmlDnpOutline,
        Self::HtmlHighlightPin1,
        Self::HtmlRedrawOnDrag,
        Self::HtmlHighlightRowOnClick,
        Self::HtmlAutoLocateOnRowClick,
        Self::HtmlBoardRotation,
        Self::HtmlOffsetBackRotation,
        Self::HtmlBomView,
        Self::HtmlLayerView,
        Self::HtmlBomMode,
        Self::HtmlBomSplitRatio,
        Self::HtmlCanvasSplitRatio,
        Self::HtmlGroupSelectsFiltered,
        Self::HtmlExactRefMode,
        Self::HtmlCheckboxes,
        Self::HtmlMarkWhenChecked,
        Self::HtmlFields,
    ];

    /// 页面归属。`Theme`/`Accent` 在设置页，工作参数在首页，HTML 参数在独立页。
    pub fn group(self) -> SettingsGroup {
        match self {
            Self::Theme | Self::Locale | Self::Accent => SettingsGroup::Appearance,
            Self::Unit | Self::TemplateDir | Self::OutputDir | Self::MaxWorkers => {
                SettingsGroup::Conversion
            }
            Self::HtmlTheme
            | Self::HtmlLanguage
            | Self::HtmlShowPads
            | Self::HtmlShowFabrication
            | Self::HtmlFabricationTextVisible
            | Self::HtmlFabricationEdgeVisible
            | Self::HtmlFabricationGraphicsVisible
            | Self::HtmlShowSilkscreen
            | Self::HtmlSilkTextVisible
            | Self::HtmlSilkGraphicsVisible
            | Self::HtmlReferencesVisible
            | Self::HtmlValuesVisible
            | Self::HtmlPadNumbersVisible
            | Self::HtmlTextStroke
            | Self::HtmlLabelRatioRef
            | Self::HtmlLabelRatioValue
            | Self::HtmlLabelRatioPad
            | Self::HtmlTracksVisible
            | Self::HtmlZonesVisible
            | Self::HtmlDnpOutline
            | Self::HtmlHighlightPin1
            | Self::HtmlRedrawOnDrag
            | Self::HtmlHighlightRowOnClick
            | Self::HtmlAutoLocateOnRowClick
            | Self::HtmlBoardRotation
            | Self::HtmlOffsetBackRotation
            | Self::HtmlBomView
            | Self::HtmlLayerView
            | Self::HtmlBomMode
            | Self::HtmlBomSplitRatio
            | Self::HtmlCanvasSplitRatio
            | Self::HtmlGroupSelectsFiltered
            | Self::HtmlExactRefMode
            | Self::HtmlCheckboxes
            | Self::HtmlMarkWhenChecked
            | Self::HtmlFields => SettingsGroup::Html,
        }
    }

    /// 存储键，加前缀避免与 eframe 自身的窗口状态键冲突。
    pub fn key(self) -> &'static str {
        match self {
            Self::Theme => "silkbom.gui.theme",
            Self::Locale => "silkbom.gui.locale",
            Self::Accent => "silkbom.gui.accent",
            Self::Unit => "silkbom.gui.unit",
            Self::TemplateDir => "silkbom.gui.template_dir",
            Self::OutputDir => "silkbom.gui.output_dir",
            Self::MaxWorkers => "silkbom.gui.max_workers",
            Self::HtmlTheme => "silkbom.gui.html.theme",
            Self::HtmlLanguage => "silkbom.gui.html.language",
            Self::HtmlShowPads => "silkbom.gui.html.show_pads",
            Self::HtmlShowFabrication => "silkbom.gui.html.show_fabrication",
            Self::HtmlFabricationTextVisible => "silkbom.gui.html.fabrication_text_visible",
            Self::HtmlFabricationEdgeVisible => "silkbom.gui.html.fabrication_edge_visible",
            Self::HtmlFabricationGraphicsVisible => "silkbom.gui.html.fabrication_graphics_visible",
            Self::HtmlShowSilkscreen => "silkbom.gui.html.show_silkscreen",
            Self::HtmlSilkTextVisible => "silkbom.gui.html.silk_text_visible",
            Self::HtmlSilkGraphicsVisible => "silkbom.gui.html.silk_graphics_visible",
            Self::HtmlReferencesVisible => "silkbom.gui.html.references_visible",
            Self::HtmlValuesVisible => "silkbom.gui.html.values_visible",
            Self::HtmlPadNumbersVisible => "silkbom.gui.html.pad_numbers_visible",
            Self::HtmlTextStroke => "silkbom.gui.html.text_stroke",
            Self::HtmlLabelRatioRef => "silkbom.gui.html.label_ratio_ref_pct",
            Self::HtmlLabelRatioValue => "silkbom.gui.html.label_ratio_value_pct",
            Self::HtmlLabelRatioPad => "silkbom.gui.html.label_ratio_pad_pct",
            Self::HtmlTracksVisible => "silkbom.gui.html.tracks_visible",
            Self::HtmlZonesVisible => "silkbom.gui.html.zones_visible",
            Self::HtmlDnpOutline => "silkbom.gui.html.dnp_outline",
            Self::HtmlHighlightPin1 => "silkbom.gui.html.highlight_pin1",
            Self::HtmlRedrawOnDrag => "silkbom.gui.html.redraw_on_drag",
            Self::HtmlHighlightRowOnClick => "silkbom.gui.html.highlight_row_on_click",
            Self::HtmlAutoLocateOnRowClick => "silkbom.gui.html.auto_locate_on_row_click",
            Self::HtmlBoardRotation => "silkbom.gui.html.board_rotation_degrees",
            Self::HtmlOffsetBackRotation => "silkbom.gui.html.offset_back_rotation",
            Self::HtmlBomView => "silkbom.gui.html.bom_view",
            Self::HtmlLayerView => "silkbom.gui.html.layer_view",
            Self::HtmlBomMode => "silkbom.gui.html.bom_mode",
            Self::HtmlBomSplitRatio => "silkbom.gui.html.bom_split_ratio_pct",
            Self::HtmlCanvasSplitRatio => "silkbom.gui.html.canvas_split_ratio_pct",
            Self::HtmlGroupSelectsFiltered => "silkbom.gui.html.group_selects_filtered",
            Self::HtmlExactRefMode => "silkbom.gui.html.exact_ref_mode",
            Self::HtmlCheckboxes => "silkbom.gui.html.checkboxes",
            Self::HtmlMarkWhenChecked => "silkbom.gui.html.mark_when_checked",
            Self::HtmlFields => "silkbom.gui.html.fields",
        }
    }

    /// 标题的字典 key；`key()` 留给持久化，两者不混用。
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Theme => "settings.field.theme",
            Self::Locale => "settings.field.locale",
            Self::Accent => "settings.field.accent",
            Self::Unit => "settings.field.unit",
            Self::TemplateDir => "settings.field.template_dir",
            Self::OutputDir => "settings.field.output_dir",
            Self::MaxWorkers => "settings.field.max_workers",
            Self::HtmlTheme => "settings.field.html_theme",
            Self::HtmlLanguage => "settings.field.html_language",
            Self::HtmlShowPads => "settings.field.html_show_pads",
            Self::HtmlShowFabrication => "settings.field.html_show_fabrication",
            Self::HtmlFabricationTextVisible => "settings.field.html_fabrication_text_visible",
            Self::HtmlFabricationEdgeVisible => "settings.field.html_fabrication_edge_visible",
            Self::HtmlFabricationGraphicsVisible => {
                "settings.field.html_fabrication_graphics_visible"
            }
            Self::HtmlShowSilkscreen => "settings.field.html_show_silkscreen",
            Self::HtmlSilkTextVisible => "settings.field.html_silk_text_visible",
            Self::HtmlSilkGraphicsVisible => "settings.field.html_silk_graphics_visible",
            Self::HtmlReferencesVisible => "settings.field.html_references_visible",
            Self::HtmlValuesVisible => "settings.field.html_values_visible",
            Self::HtmlPadNumbersVisible => "settings.field.html_pad_numbers_visible",
            Self::HtmlTextStroke => "settings.field.html_text_stroke",
            Self::HtmlLabelRatioRef => "settings.field.html_label_ratio_ref",
            Self::HtmlLabelRatioValue => "settings.field.html_label_ratio_value",
            Self::HtmlLabelRatioPad => "settings.field.html_label_ratio_pad",
            Self::HtmlTracksVisible => "settings.field.html_tracks_visible",
            Self::HtmlZonesVisible => "settings.field.html_zones_visible",
            Self::HtmlDnpOutline => "settings.field.html_dnp_outline",
            Self::HtmlHighlightPin1 => "settings.field.html_highlight_pin1",
            Self::HtmlRedrawOnDrag => "settings.field.html_redraw_on_drag",
            Self::HtmlHighlightRowOnClick => "settings.field.html_highlight_row_on_click",
            Self::HtmlAutoLocateOnRowClick => "settings.field.html_auto_locate_on_row_click",
            Self::HtmlBoardRotation => "settings.field.html_board_rotation",
            Self::HtmlOffsetBackRotation => "settings.field.html_offset_back_rotation",
            Self::HtmlBomView => "settings.field.html_bom_view",
            Self::HtmlLayerView => "settings.field.html_layer_view",
            Self::HtmlBomMode => "settings.field.html_bom_mode",
            Self::HtmlBomSplitRatio => "settings.field.html_bom_split_ratio",
            Self::HtmlCanvasSplitRatio => "settings.field.html_canvas_split_ratio",
            Self::HtmlGroupSelectsFiltered => "settings.field.html_group_selects_filtered",
            Self::HtmlExactRefMode => "settings.field.html_exact_ref_mode",
            Self::HtmlCheckboxes => "settings.field.html_checkboxes",
            Self::HtmlMarkWhenChecked => "settings.field.html_mark_when_checked",
            Self::HtmlFields => "settings.field.html_fields",
        }
    }

    /// 字段标题。
    pub fn label(self) -> String {
        tr(self.label_key())
    }

    /// 是否显示「恢复默认」按钮。
    ///
    /// 判据：默认值能否从控件一键到达。枚举下拉/取色器的默认档（跟随系统 /
    /// 自动 / 内置蓝）、Switch 的另一档都是可见选项，用户能直接选回，按钮冗余；
    /// 只有「选了新值就回不去」的路径、自由文本、列表与滑块才需要恢复入口。
    /// 此方法是恢复按钮显示的单一来源，归类和布局都走它。
    pub fn shows_reset(self) -> bool {
        matches!(
            self,
            Self::TemplateDir
                | Self::OutputDir
                | Self::HtmlBoardRotation
                | Self::HtmlBomSplitRatio
                | Self::HtmlCanvasSplitRatio
                | Self::HtmlLabelRatioRef
                | Self::HtmlLabelRatioValue
                | Self::HtmlLabelRatioPad
                | Self::HtmlCheckboxes
                | Self::HtmlMarkWhenChecked
                | Self::HtmlFields
        )
    }

    /// 「图层与颜色」分组中进三棵树的字段：基础层 / 装配层 / 丝印层。
    /// 点击高亮元件与第一引脚高亮属于交互行为，不进图层树。
    pub fn is_layer_tree_field(self) -> bool {
        matches!(
            self,
            Self::HtmlShowPads
                | Self::HtmlTracksVisible
                | Self::HtmlZonesVisible
                | Self::HtmlDnpOutline
                | Self::HtmlShowFabrication
                | Self::HtmlFabricationTextVisible
                | Self::HtmlFabricationEdgeVisible
                | Self::HtmlFabricationGraphicsVisible
                | Self::HtmlShowSilkscreen
                | Self::HtmlSilkTextVisible
                | Self::HtmlSilkGraphicsVisible
        )
    }

    /// 「元件文字」分组中的字段：位号 / 规格 / 引脚 / 文字描边，
    /// 以及三个标签比例（与各自的显隐开关同行）。
    pub fn is_component_text_field(self) -> bool {
        matches!(
            self,
            Self::HtmlReferencesVisible
                | Self::HtmlValuesVisible
                | Self::HtmlPadNumbersVisible
                | Self::HtmlTextStroke
                | Self::HtmlLabelRatioRef
                | Self::HtmlLabelRatioValue
                | Self::HtmlLabelRatioPad
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_tag_maps_to_builtin_dictionaries() {
        for tag in ["zh-CN", "zh_CN", "zh-Hans-CN", "ZH-cn"] {
            assert_eq!(locale_from_tag(tag), ZH_CN, "tag={tag}");
        }
        for tag in ["en-US", "ja-JP", "", "unknown"] {
            assert_eq!(locale_from_tag(tag), EN, "tag={tag}");
        }
    }

    #[test]
    fn locale_choice_keeps_three_options_and_existing_default() {
        assert_eq!(LocaleChoice::ALL.len(), 3);
        assert_eq!(LocaleChoice::default(), LocaleChoice::ZhCn);
        assert_eq!(LocaleChoice::System.locale(), system_locale());
    }

    #[test]
    fn reset_button_only_on_fields_with_unreachable_defaults() {
        // 恢复按钮只出现在「选了新值就回不去默认」的字段：
        // 路径、自由文本、列表与滑块显示；枚举下拉、取色器、Switch 不显示。
        let with_reset = [
            GuiField::TemplateDir,
            GuiField::OutputDir,
            GuiField::HtmlLabelRatioRef,
            GuiField::HtmlLabelRatioValue,
            GuiField::HtmlLabelRatioPad,
            GuiField::HtmlBoardRotation,
            GuiField::HtmlBomSplitRatio,
            GuiField::HtmlCanvasSplitRatio,
            GuiField::HtmlCheckboxes,
            GuiField::HtmlMarkWhenChecked,
            GuiField::HtmlFields,
        ];
        let shown: Vec<_> = GuiField::ALL
            .into_iter()
            .filter(|f| f.shows_reset())
            .collect();
        assert_eq!(shown, with_reset, "reset-button classification changed");
        assert_eq!(shown.len(), 11);
        assert_eq!(GuiField::ALL.len() - shown.len(), 32);
        // 新增字段若漏归类，这里会立刻失败。
        for field in GuiField::ALL {
            assert_eq!(
                field.shows_reset(),
                with_reset.contains(&field),
                "{field:?} classification mismatch"
            );
        }
    }

    #[test]
    fn layer_tree_fields_are_all_visible_switches() {
        let tree: Vec<_> = GuiField::ALL
            .into_iter()
            .filter(|field| field.is_layer_tree_field())
            .collect();
        assert_eq!(tree.len(), 11, "layer tree field set changed");
        assert!(
            tree.iter().all(|field| !field.shows_reset()),
            "layer switches must not show a redundant reset button"
        );
        assert!(
            tree.iter().all(|field| !matches!(
                field,
                GuiField::HtmlHighlightPin1 | GuiField::HtmlHighlightRowOnClick
            )),
            "highlight interactions must live in the interaction section"
        );
        assert!(
            tree.iter().all(|field| !field.is_component_text_field()),
            "layer and component text groups must be disjoint"
        );
        assert!(
            tree.iter()
                .all(|field| HtmlSection::LayersColors.contains(*field)),
            "layer tree fields must stay in the layers card"
        );
    }

    #[test]
    fn highlight_interactions_belong_to_interaction_section() {
        for field in [
            GuiField::HtmlHighlightPin1,
            GuiField::HtmlHighlightRowOnClick,
        ] {
            assert!(
                HtmlSection::Interaction.contains(field),
                "{field:?} must be rendered in the interaction card"
            );
            assert!(
                !HtmlSection::LayersColors.contains(field),
                "{field:?} must not reappear in layers and colors"
            );
            assert!(
                !field.is_layer_tree_field(),
                "{field:?} must not enter a tree"
            );
        }
    }

    #[test]
    fn component_text_pairs_each_ratio_with_its_switch() {
        let tree: Vec<_> = GuiField::ALL
            .into_iter()
            .filter(|field| field.is_component_text_field())
            .collect();
        assert_eq!(tree.len(), 7, "component text field set changed");
        assert!(
            tree.iter().all(|field| !field.is_layer_tree_field()),
            "layer and text trees must be disjoint"
        );
        assert!(
            tree.iter()
                .all(|field| HtmlSection::ComponentText.contains(*field)),
            "component text fields must stay in their own card"
        );
        let with_reset: Vec<_> = tree
            .iter()
            .copied()
            .filter(|field| field.shows_reset())
            .collect();
        assert_eq!(
            with_reset,
            vec![
                GuiField::HtmlLabelRatioRef,
                GuiField::HtmlLabelRatioValue,
                GuiField::HtmlLabelRatioPad,
            ],
            "only the three ratios need a reset button"
        );
    }
}
