//! GUI 设计令牌的唯一来源。
//!
//! 页面代码不得硬编码颜色、圆角或字号；全部从 [`Tokens`] 取。
//! 暗色不是亮色反色：三层中性表面分别定义，强调色按 HSL 派生 9 档。

use egui::{Color32, Context, CornerRadius, Margin, Stroke, Vec2};
use serde::{Deserialize, Serialize};

use crate::i18n::tr;

/// 强调色预设。Custom 的值由设置页取色器写入。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccentChoice {
    #[default]
    Blue,
    Cyan,
    Purple,
    Green,
    Orange,
    Red,
    Custom(Color32),
}

impl AccentChoice {
    pub const ALL: [Self; 6] = [
        Self::Blue,
        Self::Cyan,
        Self::Purple,
        Self::Green,
        Self::Orange,
        Self::Red,
    ];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Blue => "accent.blue",
            Self::Cyan => "accent.cyan",
            Self::Purple => "accent.purple",
            Self::Green => "accent.green",
            Self::Orange => "accent.orange",
            Self::Red => "accent.red",
            Self::Custom(_) => "accent.custom",
        }
    }

    pub fn label(self) -> String {
        tr(self.label_key())
    }

    pub fn color(self) -> Color32 {
        match self {
            Self::Blue => Color32::from_rgb(0x16, 0x77, 0xFF),
            Self::Cyan => Color32::from_rgb(0x0E, 0x7C, 0x86),
            Self::Purple => Color32::from_rgb(0x7B, 0x61, 0xFF),
            Self::Green => Color32::from_rgb(0x16, 0xA3, 0x4A),
            Self::Orange => Color32::from_rgb(0xD9, 0x77, 0x06),
            Self::Red => Color32::from_rgb(0xD1, 0x34, 0x38),
            Self::Custom(color) => color,
        }
    }
}

/// 实际生效的明暗模式（`跟随系统` 由 egui 解析后落到这里）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Light,
    Dark,
}

impl Mode {
    pub fn from_ctx(ctx: &Context) -> Self {
        if ctx.theme() == egui::Theme::Dark {
            Self::Dark
        } else {
            Self::Light
        }
    }
}

pub const RADIUS_SM: f32 = 4.0;
pub const RADIUS_MD: f32 = 8.0;
pub const RADIUS_LG: f32 = 12.0;
pub const RADIUS_FULL: f32 = 99.0;

pub const SPACE_1: f32 = 4.0;
pub const SPACE_2: f32 = 8.0;
pub const SPACE_3: f32 = 12.0;
pub const SPACE_4: f32 = 16.0;
pub const SPACE_6: f32 = 24.0;

/// 单行设置项：标签列宽、行尾恢复默认按钮预留、路径按钮区预留、列表“应用”按钮预留。
pub const FIELD_LABEL_WIDTH: f32 = 128.0;
/// 恢复默认按钮的图标宽度（Small 档 + tooltip，不需文案槽）。
/// 按钮紧贴控件右侧，故只预留自身宽度 + 一个 SPACE_2 间距。
pub const FIELD_RESET_BUTTON_WIDTH: f32 = 30.0;
/// 中间控件左对齐并设上限，右侧空白留给恢复默认按钮。
/// 主题色例外：用满剩余宽度容纳自适应触发器与 6 个预设色块。
pub const FIELD_CONTROL_MAX_WIDTH: f32 = 360.0;
/// 路径行里「选择目录」按钮的槽宽，放满后恢复默认按钮紧跟其后。
pub const FIELD_PATH_BUTTON_SLOT: f32 = FIELD_RESET_BUTTON_WIDTH + SPACE_1;
pub const FIELD_APPLY_SLOT: f32 = 56.0;
/// 所有设置/队列行的统一高度：容纳最大的控件（Select 的 Medium 档约 30px），
/// 标签与控件按行中线对齐，展开下拉不再撑高所在行。
pub const FIELD_ROW_HEIGHT: f32 = 32.0;
/// elegance Slider 的本体高度：thumb 14px、label 13px + 2px，取较大者。
/// 字段行把它按中线放置，避免控件在 32px 行里贴顶。
pub const SLIDER_ROW_HEIGHT: f32 = 15.0;
/// 首页转换动作槽：开始/停止互斥共用一个居中固定宽度，状态切换不跳动。
pub const CONVERT_ACTION_SLOT_WIDTH: f32 = 160.0;
/// 选项卡（分段控件）固定尺寸：切换选中项或过滤条件时不改变高度。
pub const SEGMENT_CONTROL_WIDTH: f32 = 160.0;
pub const SEGMENT_CONTROL_HEIGHT: f32 = FIELD_ROW_HEIGHT;

/// 队列行尾的操作区预留：成功态三个图标按钮（打开 HTML / 打开目录 / 移除）、其他态一个移除按钮。
pub const QUEUE_ACTION_SLOT: f32 = 120.0;
pub const QUEUE_REMOVE_SLOT: f32 = 36.0;
/// 文件名之后的类型/版本/单位三列；总宽约 156px，不挤压进度条。
pub const META_TYPE_WIDTH: f32 = 68.0;
pub const META_VERSION_WIDTH: f32 = 44.0;
pub const META_UNIT_WIDTH: f32 = 44.0;

/// 日志区：空列表也保留可见高度；有记录时最多长到 `LOG_MAX_HEIGHT` 再内部滚动。
pub const LOG_MIN_HEIGHT: f32 = 144.0;
pub const LOG_MAX_HEIGHT: f32 = 220.0;
/// 日志时间线导轨列宽：图标 + 贯穿竖线所在的固定列。
pub const LOG_RAIL_WIDTH: f32 = 20.0;
/// 描边按钮按下时的主题色淡底 alpha（约 24%）：只变色，不加粗边框。
pub const PRESSED_FILL_ALPHA: u8 = 60;

/// 生成按下态填充色：保留主题色 RGB，仅降低 alpha。
pub fn pressed_fill(color: Color32) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), PRESSED_FILL_ALPHA)
}

/// Segmented 统一视觉令牌：轨道 1px 边框 + 1px padding，thumb 无描边，
/// 取值口径与 HTML `.button-group` / `.seg-thumb` 一致。
pub const SEG_TRACK_PAD: f32 = 1.0;
pub const SEG_TRACK_BORDER: f32 = 1.0;
pub const SEG_THUMB_INSET: f32 = 0.5;
pub const SEG_THUMB_RADIUS: u8 = RADIUS_MD as u8 - 2;
pub const SEG_HOVER_ALPHA_LIGHT: u8 = 18;
pub const SEG_HOVER_ALPHA_DARK: u8 = 24;
pub const SEG_SHADOW_ALPHA_LIGHT: u8 = 24;
pub const SEG_SHADOW_ALPHA_DARK: u8 = 70;
pub const SEG_THUMB_ALPHA_LIGHT: u8 = 71;
pub const SEG_THUMB_ALPHA_DARK: u8 = 190;
pub const SEG_SHADOW_COLOR: Color32 = Color32::BLACK;

/// 保留任意颜色的 RGB，仅替换 alpha；用于分层叠色而不引入新色值。
pub fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

pub const FONT_BODY: f32 = 14.0;
pub const FONT_BUTTON: f32 = 13.5;
pub const FONT_LABEL: f32 = 13.0;
pub const FONT_SMALL: f32 = 12.0;
pub const FONT_HEADING: f32 = 16.0;
pub const FONT_MONO: f32 = 13.0;
pub const ICON_REGULAR: f32 = 16.0;
pub const ICON_HEADING: f32 = 20.0;
pub const ICON_ROW: f32 = 14.0;
/// 折叠导航只有图标时放大，保持与展开态一致的左对齐基线。
pub const ICON_NAV_COLLAPSED: f32 = 20.0;
/// 空状态中心的装饰性大图标：比普通行图标大，表达「此处为空」而非操作入口。
pub const EMPTY_STATE_ICON_SIZE: f32 = 32.0;

/// 图标统一从 elegance 内置 Lucide 字形映射，避免各处散写字符码。
pub mod icon {
    pub const NAV_TOGGLE: char = elegance::glyphs::MENU;
    pub const NAV_HOME: char = elegance::glyphs::HOME;
    pub const NAV_HTML: char = elegance::glyphs::FILE_TEXT;
    pub const NAV_SETTINGS: char = elegance::glyphs::SETTINGS;
    pub const PICK_FILES: char = elegance::glyphs::FOLDER_OPEN;
    pub const START: char = elegance::glyphs::PLAY;
    pub const CANCEL: char = elegance::glyphs::STOP;
    pub const CLEAR: char = elegance::glyphs::TRASH;
    pub const OPEN_HTML: char = elegance::glyphs::EXTERNAL_LINK;
    pub const COPY_PATH: char = elegance::glyphs::COPY;
    pub const REFRESH: char = elegance::glyphs::REFRESH;
    pub const SUCCESS: char = elegance::glyphs::CIRCLE_CHECK;
    pub const WARNING: char = elegance::glyphs::TRIANGLE_ALERT;
    pub const DANGER: char = elegance::glyphs::CIRCLE_X;
    pub const INFO: char = elegance::glyphs::INFO;
}

/// 一套完整色板。按钮底 `primary_hover` 已按白字 4.5:1 校准。
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub card: Color32,
    pub rail: Color32,
    pub input: Color32,
    pub divider: Color32,
    pub control_border: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub text_faint: Color32,
    pub primary: Color32,
    pub primary_hover: Color32,
    pub primary_pressed: Color32,
    pub primary_soft: Color32,
    pub on_primary: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
    pub info: Color32,
}

#[derive(Debug, Clone, Copy)]
pub struct Tokens {
    pub mode: Mode,
    pub palette: Palette,
}

/// 主题安装缓存键。令牌只由明暗模式 + 强调色决定；相同输入不需要每帧
/// 重建色板、重设全局 style 或重复调用 elegance 的字体安装。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeKey {
    pub mode: Mode,
    pub accent: AccentChoice,
}

impl ThemeKey {
    pub const fn new(mode: Mode, accent: AccentChoice) -> Self {
        Self { mode, accent }
    }

    /// 仅当主题令牌变化时才重设 egui/elegance 样式。每帧鼠标移动都会
    /// 触发重绘；无条件 `global_style_mut` 全量写入是空闲 CPU 的隐形开销。
    /// 缓存放在 Context 的 temp data，与窗口生命周期一致。
    pub fn install_if_changed(self, ctx: &Context) {
        let id = egui::Id::unique("silkbom-theme-key");
        let unchanged = ctx.data(|d| d.get_temp::<ThemeKey>(id) == Some(self));
        if unchanged {
            return;
        }
        Tokens::new(self.mode, self.accent).install(ctx);
        ctx.data_mut(|d| d.insert_temp(id, self));
    }
}

#[cfg(test)]
mod theme_key_tests {
    use super::*;

    #[test]
    fn theme_key_changes_only_with_mode_or_accent() {
        let a = ThemeKey::new(Mode::Dark, AccentChoice::Blue);
        assert_eq!(a, ThemeKey::new(Mode::Dark, AccentChoice::Blue));
        assert_ne!(a, ThemeKey::new(Mode::Light, AccentChoice::Blue));
        assert_ne!(a, ThemeKey::new(Mode::Dark, AccentChoice::Red));
    }

    #[test]
    fn install_if_changed_skips_repeated_installs() {
        let ctx = Context::default();
        let key = ThemeKey::new(Mode::Dark, AccentChoice::Blue);
        key.install_if_changed(&ctx);
        let id = egui::Id::unique("silkbom-theme-key");
        assert_eq!(ctx.data(|d| d.get_temp::<ThemeKey>(id)), Some(key));
        // 重复安装不改变缓存键；主题切换则更新。
        key.install_if_changed(&ctx);
        ThemeKey::new(Mode::Light, AccentChoice::Blue).install_if_changed(&ctx);
        assert_eq!(
            ctx.data(|d| d.get_temp::<ThemeKey>(id)),
            Some(ThemeKey::new(Mode::Light, AccentChoice::Blue))
        );
    }
}

// 中性色带轻微蓝相（H ≈ 主色、极低饱和），比纯灰高级且与主色同源。
// 亮暗各自一层，暗色靠「抬升」表达层级而非反色。每项对比度见下方测试。
const LIGHT_BG: Color32 = Color32::from_rgb(0xF5, 0xF7, 0xFA);
const LIGHT_CARD: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
const LIGHT_RAIL: Color32 = Color32::from_rgb(0xEC, 0xEF, 0xF5);
const LIGHT_INPUT: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
const LIGHT_DIVIDER: Color32 = Color32::from_rgb(0xDD, 0xE2, 0xEA);
const LIGHT_CONTROL_BORDER: Color32 = Color32::from_rgb(0x7E, 0x88, 0x98);
const LIGHT_TEXT: Color32 = Color32::from_rgb(0x16, 0x20, 0x2E);
const LIGHT_MUTED: Color32 = Color32::from_rgb(0x53, 0x60, 0x74);
const LIGHT_FAINT: Color32 = Color32::from_rgb(0x62, 0x6D, 0x7F);

const DARK_BG: Color32 = Color32::from_rgb(0x1C, 0x20, 0x27);
const DARK_CARD: Color32 = Color32::from_rgb(0x28, 0x2D, 0x36);
const DARK_RAIL: Color32 = Color32::from_rgb(0x15, 0x19, 0x20);
const DARK_INPUT: Color32 = Color32::from_rgb(0x23, 0x28, 0x30);
const DARK_DIVIDER: Color32 = Color32::from_rgb(0x3A, 0x42, 0x4E);
const DARK_CONTROL_BORDER: Color32 = Color32::from_rgb(0x72, 0x7C, 0x8C);
const DARK_TEXT: Color32 = Color32::from_rgb(0xED, 0xF1, 0xF7);
const DARK_MUTED: Color32 = Color32::from_rgb(0xB4, 0xBC, 0xC9);
const DARK_FAINT: Color32 = Color32::from_rgb(0x98, 0xA2, 0xB2);

impl Tokens {
    pub fn new(mode: Mode, accent: AccentChoice) -> Self {
        let primary = accent.color();
        let primary_hover = button_fill(primary);
        let primary_pressed = shade(primary_hover, -0.08);
        let (bg, card, rail, input, divider, border, text, muted, faint) = match mode {
            Mode::Light => (
                LIGHT_BG,
                LIGHT_CARD,
                LIGHT_RAIL,
                LIGHT_INPUT,
                LIGHT_DIVIDER,
                LIGHT_CONTROL_BORDER,
                LIGHT_TEXT,
                LIGHT_MUTED,
                LIGHT_FAINT,
            ),
            Mode::Dark => (
                DARK_BG,
                DARK_CARD,
                DARK_RAIL,
                DARK_INPUT,
                DARK_DIVIDER,
                DARK_CONTROL_BORDER,
                DARK_TEXT,
                DARK_MUTED,
                DARK_FAINT,
            ),
        };
        let (success, warning, danger, info) = match mode {
            Mode::Light => (
                Color32::from_rgb(0x16, 0xA3, 0x4A),
                Color32::from_rgb(0xF5, 0x9E, 0x0B),
                Color32::from_rgb(0xD1, 0x34, 0x38),
                Color32::from_rgb(0x0E, 0x7C, 0x86),
            ),
            Mode::Dark => (
                Color32::from_rgb(0x4A, 0xDE, 0x80),
                Color32::from_rgb(0xFB, 0xBF, 0x24),
                Color32::from_rgb(0xFF, 0x6B, 0x6B),
                Color32::from_rgb(0x38, 0xBD, 0xF8),
            ),
        };
        let palette = Palette {
            bg,
            card,
            rail,
            input,
            divider,
            control_border: border,
            text,
            text_muted: muted,
            text_faint: faint,
            primary,
            primary_hover,
            primary_pressed,
            primary_soft: mix(bg, primary, 0.14),
            on_primary: readable_on(primary_hover),
            success,
            warning,
            danger,
            info,
        };
        Self { mode, palette }
    }

    /// 把令牌装进 elegance 与 egui style。每帧调用开销很低（主题未变时 elegance 会跳过工作）。
    pub fn install(&self, ctx: &Context) {
        let p = &self.palette;
        let mut theme = match self.mode {
            Mode::Dark => elegance::Theme::charcoal(),
            Mode::Light => elegance::Theme::frost(),
        };
        theme.palette.is_dark = self.mode == Mode::Dark;
        theme.palette.bg = p.bg;
        theme.palette.card = p.card;
        theme.palette.input_bg = p.input;
        theme.palette.border = p.control_border;
        theme.palette.text = p.text;
        theme.palette.text_muted = p.text_muted;
        theme.palette.text_faint = p.text_faint;
        // 结构强调色与按钮语义色分开：focus 只管选中/焦点，blue 管默认主按钮。
        theme.palette.focus = p.primary;
        theme.palette.blue = p.primary_hover;
        theme.palette.blue_hover = p.primary_pressed;
        theme.palette.green = p.success;
        theme.palette.green_hover = shade(p.success, -0.08);
        theme.palette.red = p.danger;
        theme.palette.red_hover = shade(p.danger, -0.08);
        theme.palette.amber = p.warning;
        theme.palette.amber_hover = shade(p.warning, -0.08);
        theme.palette.purple = p.info;
        theme.palette.purple_hover = shade(p.info, -0.08);
        theme.palette.success = p.success;
        theme.palette.danger = p.danger;
        theme.palette.warning = p.warning;
        theme.control_radius = RADIUS_MD;
        theme.card_radius = RADIUS_LG;
        theme.card_padding = SPACE_4;
        theme.control_padding_y = 7.0;
        theme.control_padding_x = SPACE_3 + 2.0;
        theme.typography.body = FONT_BODY;
        theme.typography.button = FONT_BUTTON;
        theme.typography.label = FONT_LABEL;
        theme.typography.small = FONT_SMALL;
        theme.typography.heading = FONT_HEADING;
        theme.typography.monospace = FONT_MONO;
        theme.install(ctx);

        ctx.global_style_mut(|style| {
            style.visuals.panel_fill = p.rail;
            style.visuals.window_fill = p.card;
            style.visuals.selection.bg_fill = p.primary_soft;
            style.visuals.selection.stroke.color = p.primary;
            style.visuals.hyperlink_color = p.primary;
            style.visuals.widgets.noninteractive.corner_radius =
                CornerRadius::same(RADIUS_MD as u8);
            style.visuals.widgets.inactive.corner_radius = CornerRadius::same(RADIUS_MD as u8);
            style.visuals.widgets.hovered.corner_radius = CornerRadius::same(RADIUS_MD as u8);
            style.visuals.widgets.active.corner_radius = CornerRadius::same(RADIUS_MD as u8);
            // 焦点可见：egui 0.37 把 has_focus() 映射到 active 态，故给 active
            // 加 2px 主题色描边，键盘聚焦与按下都得到清晰反馈（WCAG 焦点指示）。
            // 控件边框色保持 3:1（组件边界硬指标），不再降低明度。
            style.visuals.widgets.active.bg_stroke = Stroke::new(2.0, p.primary);
            style.visuals.window_corner_radius = CornerRadius::same(RADIUS_LG as u8);
            style.spacing.item_spacing = Vec2::splat(SPACE_2);
            style.spacing.button_padding = Vec2::new(SPACE_3 + 2.0, 7.0);
            style.spacing.window_margin = Margin::same(SPACE_3 as i8);
        });
    }
}

/// 取当前上下文的令牌；`theme_preference` 已在 `App::logic` 中设置。
pub fn current(ctx: &Context, accent: AccentChoice) -> Tokens {
    Tokens::new(Mode::from_ctx(ctx), accent)
}

/// GitHub 徽章图标只用商标允许的纯黑 / 纯白，不跟随主题色染色。
pub fn github_mark_tint(ctx: &Context) -> Color32 {
    match Mode::from_ctx(ctx) {
        Mode::Light => Color32::BLACK,
        Mode::Dark => Color32::WHITE,
    }
}

/// Gitee 徽标浅色用官网品牌红；暗色按其色相提亮，保证深色背景下可辨，不跟随用户主题色。
pub fn gitee_mark_tint(ctx: &Context) -> Color32 {
    match Mode::from_ctx(ctx) {
        Mode::Light => Color32::from_rgb(0xC7, 0x1D, 0x23),
        Mode::Dark => Color32::from_rgb(0xF0, 0x51, 0x4E),
    }
}

fn rgb(h: Color32) -> (f32, f32, f32) {
    (
        h.r() as f32 / 255.0,
        h.g() as f32 / 255.0,
        h.b() as f32 / 255.0,
    )
}

fn rgb_to_hsl(color: Color32) -> (f32, f32, f32) {
    let (r, g, b) = rgb(color);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    if d <= f32::EPSILON {
        return (0.0, 0.0, l);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } * 60.0;
    (h, s, l)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> Color32 {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h.rem_euclid(360.0) / 60.0) as u8 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Color32::from_rgb(
        ((r + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

fn shade(color: Color32, delta: f32) -> Color32 {
    let (h, s, l) = rgb_to_hsl(color);
    hsl_to_rgb(h, s, (l + delta).clamp(0.0, 1.0))
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    Color32::from_rgb(
        ((a.r() as f32 * (1.0 - t) + b.r() as f32 * t).round()) as u8,
        ((a.g() as f32 * (1.0 - t) + b.g() as f32 * t).round()) as u8,
        ((a.b() as f32 * (1.0 - t) + b.b() as f32 * t).round()) as u8,
    )
}

fn luminance(color: Color32) -> f32 {
    let channel = |v: u8| {
        let c = v as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = rgb(color);
    0.2126 * channel((r * 255.0) as u8)
        + 0.7152 * channel((g * 255.0) as u8)
        + 0.0722 * channel((b * 255.0) as u8)
}

/// WCAG 对比度。用于验收「主按钮白字 ≥4.5:1」，不靠目测。
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (hi, lo) = if luminance(a) >= luminance(b) {
        (luminance(a), luminance(b))
    } else {
        (luminance(b), luminance(a))
    };
    (hi + 0.05) / (lo + 0.05)
}

fn readable_on(background: Color32) -> Color32 {
    let white = contrast(background, Color32::WHITE);
    let dark = contrast(background, LIGHT_TEXT);
    if white >= dark {
        Color32::WHITE
    } else {
        LIGHT_TEXT
    }
}

/// 主按钮底：从强调色降 10% 明度起，必要时继续降，直到白字对比度 ≥4.5:1。
fn button_fill(accent: Color32) -> Color32 {
    let (h, s, mut l) = rgb_to_hsl(accent);
    l = (l - 0.10).clamp(0.0, 1.0);
    loop {
        let candidate = hsl_to_rgb(h, s, l);
        if contrast(candidate, Color32::WHITE) >= 4.5 || l <= 0.0 {
            return candidate;
        }
        l = (l - 0.02).clamp(0.0, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_button_fill_has_readable_text() {
        for accent in AccentChoice::ALL {
            let tokens = Tokens::new(Mode::Light, accent);
            assert!(
                contrast(tokens.palette.primary_hover, tokens.palette.on_primary) >= 4.5,
                "{accent:?}: button text contrast too low"
            );
        }
    }

    #[test]
    fn default_accent_matches_known_contrast_values() {
        let tokens = Tokens::new(Mode::Light, AccentChoice::Blue);
        assert_eq!(tokens.palette.primary, Color32::from_rgb(0x16, 0x77, 0xFF));
        // 冷灰中性色：正文/卡片 16.40:1；按钮底仍是 600 档 #005EE2 = 5.68:1。
        assert!((contrast(tokens.palette.text, tokens.palette.card) - 16.40).abs() < 0.1);
        assert!((contrast(tokens.palette.primary_hover, Color32::WHITE) - 5.68).abs() < 0.3);
    }

    #[test]
    fn neutral_scale_meets_wcag_on_every_surface() {
        for mode in [Mode::Light, Mode::Dark] {
            let p = Tokens::new(mode, AccentChoice::Blue).palette;
            // 正文与三档文字在卡片底上 ≥ 4.5:1。
            assert!(contrast(p.text, p.card) >= 4.5, "{mode:?} text/card");
            assert!(contrast(p.text_muted, p.card) >= 4.5, "{mode:?} muted/card");
            assert!(contrast(p.text_faint, p.card) >= 4.5, "{mode:?} faint/card");
            // 修正项：faint 文字在页面底上也要 ≥ 4.5（纯灰方案曾只有 4.28）。
            assert!(contrast(p.text_faint, p.bg) >= 4.5, "{mode:?} faint/bg");
            // 组件边界（控件描边）在卡片与页面底上 ≥ 3:1（纯灰方案曾 2.88）。
            assert!(
                contrast(p.control_border, p.card) >= 3.0,
                "{mode:?} border/card"
            );
            assert!(
                contrast(p.control_border, p.bg) >= 3.0,
                "{mode:?} border/bg"
            );
        }
    }

    #[test]
    fn light_and_dark_share_geometry() {
        let light = Tokens::new(Mode::Light, AccentChoice::Blue);
        let dark = Tokens::new(Mode::Dark, AccentChoice::Blue);
        assert_eq!(RADIUS_MD, 8.0);
        assert_eq!(RADIUS_LG, 12.0);
        assert_eq!(FONT_BODY, 14.0);
        assert_ne!(light.palette.bg, dark.palette.bg);
        assert_ne!(light.palette.text, dark.palette.text);
    }

    #[test]
    fn focus_ring_uses_primary_and_keeps_border_contrast() {
        // egui 0.37 把 has_focus() 映射到 active 态；焦点/按下必须有 2px 主题色描边，
        // 且控件边框色仍满足组件边界 3:1（不为了「轻」牺牲可读性）。
        let ctx = Context::default();
        let tokens = Tokens::new(Mode::Light, AccentChoice::Blue);
        tokens.install(&ctx);
        let style = ctx.style_of(ctx.theme());
        let stroke = style.visuals.widgets.active.bg_stroke;
        assert!((stroke.width - 2.0).abs() < 1e-5, "focus ring width");
        assert_eq!(stroke.color, tokens.palette.primary, "focus ring color");
        for mode in [Mode::Light, Mode::Dark] {
            let p = Tokens::new(mode, AccentChoice::Blue).palette;
            assert!(contrast(p.control_border, p.card) >= 3.0, "{mode:?} border");
        }
    }

    #[test]
    fn dark_surface_layers_lift_towards_light() {
        let tokens = Tokens::new(Mode::Dark, AccentChoice::Blue);
        assert_ne!(tokens.palette.bg, tokens.palette.card);
        assert_ne!(tokens.palette.card, tokens.palette.rail);
        assert!(contrast(tokens.palette.text, tokens.palette.card) >= 4.5);
        assert!(contrast(tokens.palette.text_faint, tokens.palette.card) >= 4.5);
    }
}
