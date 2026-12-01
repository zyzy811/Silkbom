//! 右侧内容页。首页聚焦转换，HTML 参数独立成页，设置只放应用配置。
//! 所有页面单列纵向铺满，不按窗口宽度拆成多列。

use std::path::Path;

use super::{about_widgets, Page, SilkbomApp};
use crate::i18n::tr;
use crate::settings::{HtmlSection, SettingsGroup};
use crate::theme::{
    current, icon, CONVERT_ACTION_SLOT_WIDTH, FIELD_ROW_HEIGHT, SPACE_1, SPACE_2, SPACE_4,
};
use crate::updater::{self, CheckResult, InstallState, UpdateSource, UpdateState};
use crate::widgets::{inline_select, outline_press_feedback};
use egui::{Align, Layout, RichText, ScrollArea, Ui, Vec2};
use elegance::{Accent, Button, ButtonSize, Card};

pub fn show(page: Page, app: &mut SilkbomApp, ui: &mut Ui) {
    ScrollArea::vertical()
        .auto_shrink([false, true])
        .show(ui, |ui| match page {
            Page::Home => home(app, ui),
            Page::Html => html(app, ui),
            Page::Settings => settings(app, ui),
        });
}

fn home(app: &mut SilkbomApp, ui: &mut Ui) {
    Card::new().heading(tr("page.convert")).show(ui, |ui| {
        ui.take_available_width();
        ui.horizontal(|ui| {
            ui.strong(tr("page.add"));
            ui.add_space(SPACE_2);
            let pick_button = ui.add(
                Button::icon(icon::PICK_FILES, tr("page.select_brd"))
                    .size(ButtonSize::Small)
                    .outline(),
            );
            outline_press_feedback(ui, &pick_button, app.settings.accent);
            if pick_button.clicked() {
                let picked = app
                    .file_dialog()
                    .add_filter(tr("page.allegro_board"), &["brd"])
                    .pick_files()
                    .unwrap_or_default();
                let (valid, invalid) = super::super::filter_brd(picked);
                app.add_paths(valid);
                app.note_invalid(&invalid);
            }
            let clear_button = ui.add_enabled(
                !app.is_running(),
                Button::icon(icon::CLEAR, tr("page.clear"))
                    .size(ButtonSize::Small)
                    .outline(),
            );
            outline_press_feedback(ui, &clear_button, app.settings.accent);
            if clear_button.clicked() {
                app.clear_queue();
            }
        });

        ui.add_space(SPACE_2);
        app.queue_ui(ui);

        ui.add_space(SPACE_2);
        ui.horizontal(|ui| {
            let running = app.is_running();
            let slot = CONVERT_ACTION_SLOT_WIDTH;
            ui.add_space(((ui.available_width() - slot) / 2.0).max(0.0));
            if running {
                let stop_button = ui.add(
                    Button::icon(icon::CANCEL, tr("page.stop"))
                        .size(ButtonSize::Large)
                        .min_width(slot)
                        .outline(),
                );
                outline_press_feedback(ui, &stop_button, app.settings.accent);
                if stop_button.clicked() {
                    app.request_cancel();
                }
            } else {
                let start_button = ui.add_enabled(
                    !app.inputs.is_empty(),
                    Button::icon(icon::START, tr("page.start"))
                        .size(ButtonSize::Large)
                        .min_width(slot)
                        .accent(Accent::Blue),
                );
                if start_button.clicked() {
                    app.start_conversion();
                }
            }
        });

        let mut dismiss_cancel = false;
        if let Some(message) = &app.cancel_message {
            ui.horizontal(|ui| {
                ui.colored_label(
                    current(ui.ctx(), app.settings.accent).palette.warning,
                    format!("{} {message}", icon::WARNING),
                );
                let close_button = ui.add(
                    Button::new(tr("common.close"))
                        .size(ButtonSize::Small)
                        .outline(),
                );
                outline_press_feedback(ui, &close_button, app.settings.accent);
                dismiss_cancel = close_button.clicked();
            });
        }
        if dismiss_cancel {
            app.cancel_message = None;
        }

        let mut dismiss_error = false;
        if let Some(error) = &app.last_error {
            ui.horizontal(|ui| {
                ui.colored_label(
                    current(ui.ctx(), app.settings.accent).palette.danger,
                    format!("{} {error}", icon::DANGER),
                );
                let close_button = ui.add(
                    Button::new(tr("common.close"))
                        .size(ButtonSize::Small)
                        .outline(),
                );
                outline_press_feedback(ui, &close_button, app.settings.accent);
                dismiss_error = close_button.clicked();
            });
        }
        if dismiss_error {
            app.last_error = None;
        }
    });

    ui.add_space(SPACE_2);
    app.fields_ui(SettingsGroup::Conversion, ui);

    ui.add_space(SPACE_2);
    Card::new().heading(tr("page.logs")).show(ui, |ui| {
        ui.take_available_width();
        app.logs_ui(ui);
    });
    ui.add_space(SPACE_4);
}

fn html(app: &mut SilkbomApp, ui: &mut Ui) {
    for section in HtmlSection::ALL {
        app.html_fields_ui(section, ui);
        ui.add_space(SPACE_2);
    }
}

fn settings(app: &mut SilkbomApp, ui: &mut Ui) {
    app.fields_ui(SettingsGroup::Appearance, ui);
    ui.add_space(SPACE_2);
    config_and_about(app, ui);
}

fn config_and_about(app: &mut SilkbomApp, ui: &mut Ui) {
    Card::new().heading(tr("page.config_dir")).show(ui, |ui| {
        ui.take_available_width();
        match eframe::storage_dir("Silkbom") {
            Some(dir) => {
                ui.horizontal(|ui| {
                    ui.take_available_width();
                    ui.add(egui::Label::new(dir.to_string_lossy()).truncate());
                    let open_dir_button = ui.add(
                        Button::icon(icon::PICK_FILES, tr("common.open_dir"))
                            .size(ButtonSize::Small)
                            .outline(),
                    );
                    outline_press_feedback(ui, &open_dir_button, app.settings.accent);
                    if open_dir_button.clicked() {
                        app.open_path(&dir);
                    }
                });
            }
            None => {
                ui.label(RichText::new(tr("common.no_storage_dir")).weak());
            }
        }
    });
    ui.add_space(SPACE_2);

    Card::new().heading(tr("page.about")).show(ui, |ui| {
        ui.take_available_width();

        // 每行显式固定行高：left_to_right + Align::Center 会把内容放到父级整块
        // 可用区域的垂直中央；不限高时会被视口剩余空间撑出巨大行间距。
        // 第 1 行：版本号。
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), FIELD_ROW_HEIGHT),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.strong(format!("Silkbom v{}", silkbom::version::VERSION));
            },
        );

        ui.add_space(SPACE_1);

        // 第 2 行：统一风格的下拉框 + 通用检查按钮 + 短状态。
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), FIELD_ROW_HEIGHT),
            Layout::left_to_right(Align::Center),
            |ui| {
                let mut selected = updater::source();
                inline_select(
                    ui,
                    "silkbom-update-source",
                    &mut selected,
                    UpdateSource::ALL.map(|source| (source, tr(source.label_key()))),
                );
                if selected != updater::source() {
                    updater::set_source(selected);
                }

                let state = updater::state();
                let checking = matches!(state, UpdateState::Checking);
                let button_label = match &state {
                    UpdateState::Idle => tr("app.check_update"),
                    UpdateState::Checking => tr("app.checking_update"),
                    UpdateState::Done(CheckResult::Failed(_)) => tr("app.retry_check"),
                    UpdateState::Done(_) => tr("app.check_again"),
                };
                // 与 inline_select 同为 FIELD_ROW_HEIGHT，避免两者视觉中线错位。
                let button = ui.add_sized([0.0, FIELD_ROW_HEIGHT], egui::Button::new(button_label));
                if button.clicked() && !checking {
                    updater::spawn_check();
                }

                let status = match &state {
                    UpdateState::Idle | UpdateState::Checking => String::new(),
                    UpdateState::Done(CheckResult::UpToDate) => tr("app.update_uptodate"),
                    UpdateState::Done(CheckResult::Failed(_)) => tr("app.update_failed_short"),
                    UpdateState::Done(CheckResult::Available { latest, .. }) => {
                        tr("app.update_available").replace("%{latest}", latest)
                    }
                };
                ui.add_space(SPACE_1);
                ui.label(RichText::new(status).weak());
            },
        );

        // 第 3 行：只在失败或有更新时出现详情。
        update_detail_row(app, ui);

        // 最后一行：Gitee / GitHub 仓库按钮，图标与文字同按钮。
        ui.add_space(SPACE_1);
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), FIELD_ROW_HEIGHT),
            Layout::left_to_right(Align::Center),
            |ui| {
                for repo in [about_widgets::Repo::Gitee, about_widgets::Repo::GitHub] {
                    let tooltip = match repo {
                        about_widgets::Repo::Gitee => tr("app.gitee_repo"),
                        about_widgets::Repo::GitHub => tr("app.github_repo"),
                    };
                    let icon = repo.icon(ui);
                    let button = ui
                        .add(egui::Button::image_and_text(icon, tr(repo.label_key())))
                        .on_hover_text(tooltip);
                    if button.clicked() {
                        app.open_path(Path::new(repo.url()));
                    }
                }
            },
        );
    });
}

fn update_detail_row(app: &mut SilkbomApp, ui: &mut Ui) {
    match updater::state() {
        UpdateState::Done(CheckResult::Failed(error)) => {
            ui.add_space(SPACE_1);
            ui.label(RichText::new(tr("app.update_failed").replace("%{error}", &error)).weak());
        }
        UpdateState::Done(CheckResult::Available {
            current,
            latest: _,
            url,
            setup,
        }) => {
            ui.add_space(SPACE_1);
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), FIELD_ROW_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    let install = updater::install_state();
                    let has_setup = setup.is_some();
                    let (label, enabled) = match &install {
                        InstallState::Idle => (tr("app.update_install"), has_setup),
                        InstallState::Downloading => (tr("app.update_downloading"), false),
                        InstallState::Verifying => (tr("app.update_verifying"), false),
                        InstallState::Launching => (tr("app.update_launching"), false),
                        InstallState::Launched => (tr("app.update_launched"), false),
                        InstallState::Failed(_) => (tr("app.retry_install"), has_setup),
                    };
                    let install_button =
                        ui.add(Button::new(label).size(ButtonSize::Small).outline());
                    outline_press_feedback(ui, &install_button, app.settings.accent);
                    if install_button.clicked() && enabled {
                        if let Some(asset) = setup.as_ref() {
                            updater::spawn_install(asset);
                        }
                    }

                    match &install {
                        InstallState::Idle => {}
                        InstallState::Failed(error) => {
                            ui.label(
                                RichText::new(tr("app.update_failed").replace("%{error}", error))
                                    .weak(),
                            );
                        }
                        InstallState::Launched => {
                            // 安装器已接管：请求主窗口关闭，让出 exe 文件锁。
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        _ => {}
                    }

                    if !has_setup {
                        ui.label(RichText::new(tr("app.update_no_installer")).weak());
                    }
                    ui.label(
                        RichText::new(tr("app.update_current").replace("%{current}", &current))
                            .weak(),
                    );
                    if ui
                        .add(Button::new(tr("app.update_link")).size(ButtonSize::Small))
                        .clicked()
                    {
                        app.open_path(Path::new(&url));
                    }
                },
            );
        }
        _ => {}
    }
}
