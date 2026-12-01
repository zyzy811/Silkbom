//! 右侧内容页。首页聚焦转换，HTML 参数独立成页，设置只放应用配置。
//! 所有页面单列纵向铺满，不按窗口宽度拆成多列。

use std::path::Path;

use super::{github, Page, SilkbomApp};
use crate::i18n::tr;
use crate::settings::{HtmlSection, SettingsGroup};
use crate::theme::{current, icon, CONVERT_ACTION_SLOT_WIDTH, SPACE_1, SPACE_2, SPACE_4};
use crate::updater::{self, CheckResult, InstallState, UpdateState};
use crate::widgets::outline_press_feedback;
use egui::{RichText, ScrollArea, Ui};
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
        let link = github::badge(
            ui,
            app.settings.accent,
            format!("Silkbom v{}", silkbom::version::VERSION),
        )
        .on_hover_text(tr("app.github_repo"));
        if link.clicked() {
            app.open_path(Path::new(github::REPO_URL));
        }

        ui.add_space(SPACE_2);
        ui.horizontal(|ui| {
            let state = updater::state();
            let button = ui.add(
                Button::new(tr("app.check_update"))
                    .size(ButtonSize::Small)
                    .outline(),
            );
            outline_press_feedback(ui, &button, app.settings.accent);
            if button.clicked() {
                updater::spawn_check();
            }

            ui.add_space(SPACE_1);
            match state {
                UpdateState::Idle => {}
                UpdateState::Checking => {
                    ui.label(RichText::new(tr("app.checking_update")).weak());
                }
                UpdateState::Done(CheckResult::UpToDate) => {
                    ui.label(tr("app.update_uptodate"));
                }
                UpdateState::Done(CheckResult::Failed(error)) => {
                    ui.label(
                        RichText::new(tr("app.update_failed").replace("%{error}", &error)).weak(),
                    );
                }
                UpdateState::Done(CheckResult::Available {
                    current,
                    latest,
                    url,
                }) => {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(tr("app.update_available").replace("%{latest}", &latest))
                                .strong(),
                        );
                        ui.label(
                            RichText::new(tr("app.update_current").replace("%{current}", &current))
                                .weak(),
                        );
                        ui.horizontal(|ui| {
                            let install = updater::install_state();
                            let busy = matches!(
                                install,
                                InstallState::Downloading
                                    | InstallState::Verifying
                                    | InstallState::Launching
                                    | InstallState::Launched
                            );
                            let install_button = ui.add(
                                Button::new(tr("app.update_install"))
                                    .size(ButtonSize::Small)
                                    .outline(),
                            );
                            outline_press_feedback(ui, &install_button, app.settings.accent);
                            if install_button.clicked() && !busy {
                                if let Ok(manifest) = updater::fetch_manifest(updater::MANIFEST_URL)
                                {
                                    if let Some(asset) = manifest.asset("setup") {
                                        updater::spawn_install(asset);
                                    }
                                }
                            }
                            match install {
                                InstallState::Idle => {}
                                InstallState::Downloading => {
                                    ui.label(RichText::new(tr("app.update_downloading")).weak());
                                }
                                InstallState::Verifying => {
                                    ui.label(RichText::new(tr("app.update_verifying")).weak());
                                }
                                InstallState::Launching | InstallState::Launched => {
                                    ui.label(tr("app.update_launched"));
                                    // 安装器已接管：请求主窗口关闭，让出 exe 文件锁。
                                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                                InstallState::Failed(error) => {
                                    ui.label(
                                        RichText::new(
                                            tr("app.update_failed").replace("%{error}", &error),
                                        )
                                        .weak(),
                                    );
                                }
                            }
                        });
                        if ui
                            .add(Button::new(tr("app.update_link")).size(ButtonSize::Small))
                            .clicked()
                        {
                            app.open_path(Path::new(&url));
                        }
                    });
                }
            }
        });
    });
}
