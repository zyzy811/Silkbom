//! 界面骨架：可折叠左导航 / 底栏 / 右侧内容区。
//!
//! 本模块是 `app` 的子模块，可直接访问 `SilkbomApp` 的私有状态；
//! 所有颜色、圆角、字号、图标来自 `crate::theme::tokens`。

mod about_widgets;
mod nav;
mod pages;
mod status_bar;

use super::SilkbomApp;
use crate::i18n::tr;
use egui::Ui;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Home,
    Html,
    Settings,
}

impl Page {
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Home => "nav.home",
            Self::Html => "nav.html",
            Self::Settings => "nav.settings",
        }
    }

    pub fn label(self) -> String {
        tr(self.label_key())
    }

    pub fn icon(self) -> char {
        match self {
            Self::Home => crate::theme::icon::NAV_HOME,
            Self::Html => crate::theme::icon::NAV_HTML,
            Self::Settings => crate::theme::icon::NAV_SETTINGS,
        }
    }

    fn show(self, app: &mut SilkbomApp, ui: &mut Ui) {
        pages::show(self, app, ui);
    }
}

/// 面板顺序：底栏先占位，左导航展开/收起切换，CentralPanel 占据剩余空间。
///
/// 导航的展开态存在 app 上（随设置持久化），两个面板 id 必须不同，
/// 否则 eframe 会把收起宽度写回展开宽度。
pub fn show(app: &mut SilkbomApp, ui: &mut Ui) {
    egui::Panel::bottom("silkbom-status")
        .exact_size(28.0)
        .show(ui, |ui| status_bar::show(app, ui));

    let collapsed = egui::Panel::left("silkbom-nav-collapsed")
        .exact_size(nav::COLLAPSED_WIDTH)
        .resizable(false);
    let expanded = egui::Panel::left("silkbom-nav-expanded")
        .default_size(nav::EXPANDED_WIDTH)
        .size_range(egui::Rangef::new(
            nav::EXPANDED_WIDTH,
            nav::EXPANDED_WIDTH_MAX,
        ))
        .resizable(true);
    let mut expanded_now = app.nav_expanded;
    let mut toggle = false;
    egui::Panel::show_switched(
        ui,
        &mut expanded_now,
        collapsed,
        expanded,
        |ui, expanded| {
            toggle |= nav::show(app, ui, expanded);
        },
    );
    if toggle {
        expanded_now = !expanded_now;
    }
    app.nav_expanded = expanded_now;

    let page = app.page;
    egui::CentralPanel::default().show(ui, |ui| page.show(app, ui));
}
