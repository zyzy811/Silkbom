//! 单一令牌源：所有自定义容器/间距/圆角/强调色从这里取。
//! 组件本身仍由 GPUI Kit 与 Ely 提供，这里只同步两套库的主题与强调色。

use ely_gpui_component::theme::{Mode, Theme as ElyTheme};
use gpui_kit::{
    App, Hsla, Pixels, Window,
    component::theme::{Theme as KitTheme, ThemeMode},
    px, rgb,
};

pub const ACCENT: u32 = 0x2F7D6B;

pub const SPACE_LG: Pixels = px(16.0);
pub const SPACE_XL: Pixels = px(24.0);

pub const RADIUS_SM: Pixels = px(8.0);
pub const RADIUS_MD: Pixels = px(12.0);
pub const RADIUS_LG: Pixels = px(16.0);

pub const SIDEBAR_W: Pixels = px(248.0);
pub const STATUS_H: Pixels = px(32.0);
pub const CARD_H: Pixels = px(168.0);

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Hsla,
    pub panel: Hsla,
    pub border: Hsla,
    pub fg: Hsla,
    pub muted: Hsla,
    pub accent: Hsla,
}

fn color(hex: u32) -> Hsla {
    rgb(hex).into()
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            bg: color(0x0E1317),
            panel: color(0x161D23),
            border: color(0x27333B),
            fg: color(0xE7EDEF),
            muted: color(0x93A1AA),
            accent: color(ACCENT),
        }
    } else {
        Palette {
            bg: color(0xF4F7F6),
            panel: color(0xFFFFFF),
            border: color(0xE1E8E5),
            fg: color(0x18211F),
            muted: color(0x61716B),
            accent: color(ACCENT),
        }
    }
}

/// 同时切换 Ely / GPUI Kit 主题，并把强调色写回 Kit，避免库组件与自定义容器配色分叉。
pub fn sync(window: &mut Window, cx: &mut App, dark: bool) {
    let mode = if dark { Mode::Dark } else { Mode::Light };
    ElyTheme::set_mode(mode, cx);
    KitTheme::change(
        if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        Some(window),
        cx,
    );
    KitTheme::update(cx, |theme| {
        theme.colors.accent = color(ACCENT);
        theme.colors.background = color(if dark { 0x0E1317 } else { 0xF4F7F6 });
        theme.radius = RADIUS_MD;
    });
}
