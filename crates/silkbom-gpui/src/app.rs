//! 主窗口骨架：侧栏 + 内容区 + 状态栏。
//! 控件优先取自 GPUI Kit / Ely；自定义部分仅作布局容器，令牌统一在 theme.rs。

use crate::theme::{self, Palette};
use ely_gpui_component::{
    buttons::Button as ElyButton,
    data_display::{Badge, Tone},
    primitives::FocusScope,
    typography::{Heading, Paragraph},
};
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, IntoElement, ParentElement, Render, Styled,
    Window,
    component::{
        Icon, IconName,
        button::Button as KitButton,
        h_flex,
        input::{Input, InputState},
        progress::Progress,
        scroll::ScrollableElement as _,
        sidebar::{
            Sidebar, SidebarCollapsible, SidebarFooter, SidebarGroup, SidebarHeader, SidebarMenu,
            SidebarMenuItem, SidebarToggleButton,
        },
        switch::Switch,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Html,
    Settings,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Page::Home => "转换工作台",
            Page::Html => "HTML 配置",
            Page::Settings => "设置",
        }
    }
}

pub struct SilkbomApp {
    focus: FocusHandle,
    page: Page,
    dark: bool,
    collapsed: bool,
    brief: Entity<InputState>,
}

impl SilkbomApp {
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        theme::sync(window, cx, false);
        Self {
            focus,
            page: Page::Home,
            dark: false,
            collapsed: false,
            brief: cx.new(|cx| {
                InputState::new(window, cx).placeholder("输入 .brd 路径，或从资源管理器拖入文件")
            }),
        }
    }

    fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dark = !self.dark;
        theme::sync(window, cx, self.dark);
        cx.notify();
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity().clone();
        let page = self.page;

        let nav_item = |target: Page, label: &'static str, icon: IconName| {
            let entity = entity.clone();
            SidebarMenuItem::new(label)
                .icon(icon)
                .active(page == target)
                .on_click(move |_, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.page = target;
                        cx.notify();
                    });
                })
        };

        Sidebar::new("silkbom-sidebar")
            .collapsible(SidebarCollapsible::Icon)
            .collapsed(self.collapsed)
            .w(theme::SIDEBAR_W)
            .header(
                SidebarHeader::new().child(
                    h_flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .flex_none()
                                .size_9()
                                .rounded(theme::RADIUS_MD)
                                .bg(theme::palette(self.dark).accent)
                                .text_color(theme::palette(self.dark).panel)
                                .child(
                                    div()
                                        .flex()
                                        .size_full()
                                        .items_center()
                                        .justify_center()
                                        .child(Icon::new(IconName::GalleryVerticalEnd)),
                                ),
                        )
                        .when(!self.collapsed, |this| {
                            this.child(
                                div().flex_1().overflow_hidden().child("Silkbom").child(
                                    div()
                                        .text_xs()
                                        .text_color(theme::palette(self.dark).muted)
                                        .child("BRD → Interactive BOM"),
                                ),
                            )
                        }),
                ),
            )
            .child(
                SidebarGroup::new("工作区").child(SidebarMenu::new().children([
                    nav_item(Page::Home, "转换工作台", IconName::LayoutDashboard),
                    nav_item(Page::Html, "HTML 配置", IconName::FileText),
                    nav_item(Page::Settings, "设置", IconName::Settings2),
                ])),
            )
            .footer(
                SidebarFooter::new().child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child(Icon::new(IconName::CircleUser))
                        .when(!self.collapsed, |this| this.child("本地工作区")),
                ),
            )
    }

    fn header(&self, palette: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity().clone();
        let dark = self.dark;

        h_flex()
            .h(px(64.0))
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .p(theme::SPACE_LG)
            .border_b_1()
            .border_color(palette.border)
            .child(
                div().child(
                    Paragraph::new(self.page.title())
                        .text_size(px(14.0))
                        .text_color(palette.muted),
                ),
            )
            .child(h_flex().items_center().gap_3().child(
                ElyButton::new("theme-toggle", if dark { "浅色" } else { "深色" }).on_click(
                    move |_, window, cx| {
                        entity.update(cx, |this, cx| this.toggle_theme(window, cx));
                    },
                ),
            ))
            .child(
                SidebarToggleButton::new()
                    .collapsed(self.collapsed)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.collapsed = !this.collapsed;
                        cx.notify();
                    })),
            )
    }

    fn home(&self, palette: &Palette) -> impl IntoElement {
        v_flex().gap_6().child(
            v_flex()
                .gap_2()
                .child(Heading::h1("把 BRD 变成可交互的 BOM"))
                .child(
                    Paragraph::new("拖入 Allegro BRD 文件，生成 BoardIR 与可交互 HTML。此处为 GPUI 布局骨架。")
                        .text_color(palette.muted),
                ),
        )
        .child(
            div()
                .p(theme::SPACE_XL)
                .rounded(theme::RADIUS_LG)
                .border_1()
                .border_color(palette.border)
                .bg(palette.panel)
                .child(
                    v_flex().gap_4().child(Input::new(&self.brief)).child(
                        h_flex().gap_3().child(
                            KitButton::new("pick-file")
                                .label("选择文件")
                                .icon(IconName::FolderOpen),
                        ),
                    ),
                ),
        )
        .child(
            h_flex().gap_4().child(
                div()
                    .flex_1()
                    .min_h(theme::CARD_H)
                    .p(theme::SPACE_LG)
                    .rounded(theme::RADIUS_LG)
                    .border_1()
                    .border_color(palette.border)
                    .bg(palette.panel)
                    .child(
                        v_flex().gap_3().child("队列").child(
                            h_flex().child(
                                Badge::new("0 个任务").tone(Tone::Neutral).dot(),
                            ),
                        ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(theme::CARD_H)
                    .p(theme::SPACE_LG)
                    .rounded(theme::RADIUS_LG)
                    .border_1()
                    .border_color(palette.border)
                    .bg(palette.panel)
                    .child(
                        v_flex()
                            .gap_3()
                            .child("运行进度")
                            .child(Progress::new("idle-progress").value(0.0))
                            .child("等待任务"),
                    ),
            ),
        )
        .child(
            div()
                .p(theme::SPACE_XL)
                .rounded(theme::RADIUS_LG)
                .border_1()
                .border_color(palette.border)
                .bg(palette.panel)
                .child(
                    v_flex()
                        .gap_3()
                        .child("最近输出")
                        .child(
                            div()
                                .text_sm()
                                .text_color(palette.muted)
                                .child("尚无生成记录。转换完成后可在这里打开 HTML 或所在目录。"),
                        ),
                ),
        )
    }

    fn html_page(&self, palette: &Palette) -> impl IntoElement {
        v_flex()
            .gap_6()
            .child(
                v_flex().gap_2().child(Heading::h1("HTML 输出配置")).child(
                    Paragraph::new("外观、图层、文本、布局与交互。控件由 GPUI Kit 与 Ely 提供。")
                        .text_color(palette.muted),
                ),
            )
            .child(
                div()
                    .rounded(theme::RADIUS_LG)
                    .border_1()
                    .border_color(palette.border)
                    .bg(palette.panel)
                    .child(
                        v_flex()
                            .gap_4()
                            .p(theme::SPACE_XL)
                            .child(
                                h_flex().justify_between().child("深色 HTML").child(
                                    Switch::new("html-dark").label("跟随系统").checked(false),
                                ),
                            )
                            .child(
                                h_flex()
                                    .justify_between()
                                    .child("引脚高亮")
                                    .child(Switch::new("pin-highlight").checked(true)),
                            )
                            .child(
                                h_flex()
                                    .justify_between()
                                    .child("渲染状态")
                                    .child(Badge::new("默认主题").tone(Tone::Info)),
                            ),
                    ),
            )
    }

    fn settings(&self, palette: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity().clone();
        let dark = self.dark;

        v_flex()
            .gap_6()
            .child(
                v_flex()
                    .gap_2()
                    .child(Heading::h1("设置"))
                    .child(Paragraph::new("主题、语言与输出偏好。").text_color(palette.muted)),
            )
            .child(
                div()
                    .rounded(theme::RADIUS_LG)
                    .border_1()
                    .border_color(palette.border)
                    .bg(palette.panel)
                    .child(
                        v_flex()
                            .gap_4()
                            .p(theme::SPACE_XL)
                            .child(h_flex().justify_between().child("深色主题").child(
                                Switch::new("app-dark").checked(dark).on_click(
                                    move |_, window, cx| {
                                        entity.update(cx, |this, cx| {
                                            this.dark = !this.dark;
                                            theme::sync(window, cx, this.dark);
                                            cx.notify();
                                        });
                                    },
                                ),
                            ))
                            .child(h_flex().justify_between().child("强调色").child(
                                h_flex().gap_2().child(
                                    div().size_6().rounded(theme::RADIUS_SM).bg(palette.accent),
                                ),
                            )),
                    ),
            )
    }

    fn status(&self, palette: &Palette) -> impl IntoElement {
        h_flex()
            .h(theme::STATUS_H)
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .border_t_1()
            .border_color(palette.border)
            .px(theme::SPACE_LG)
            .child(
                h_flex()
                    .gap_3()
                    .child(Badge::new("就绪").tone(Tone::Success).dot())
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.muted)
                            .child("0 / 0 完成 · 0 失败"),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(palette.muted)
                    .child(format!("Silkbom {} · GPUI", env!("CARGO_PKG_VERSION"))),
            )
    }
}

impl Render for SilkbomApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(self.dark);
        let page = self.page;

        FocusScope::new(&self.focus)
            .root()
            .size_full()
            .bg(palette.bg)
            .text_color(palette.fg)
            .child(
                h_flex().size_full().child(self.sidebar(cx)).child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .child(self.header(&palette, cx))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_h(px(0.0))
                                .overflow_y_scrollbar()
                                .p(theme::SPACE_XL)
                                .child(match page {
                                    Page::Home => self.home(&palette).into_any_element(),
                                    Page::Html => self.html_page(&palette).into_any_element(),
                                    Page::Settings => {
                                        self.settings(&palette, cx).into_any_element()
                                    }
                                }),
                        )
                        .child(self.status(&palette)),
                ),
            )
    }
}
