#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use std::path::PathBuf;

use crossbeam_channel::bounded;
use eframe::egui::{Context, Ui, ViewportCommand};
use elegance::{Accent, Button, Modal};
use silkbom_gui::app::SilkbomApp;
use silkbom_gui::core::GuiLogger;
use silkbom_gui::i18n::tr;
use silkbom_gui::panic as gui_panic;
use silkbom_gui::theme::{icon, SPACE_2};

fn native_options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_icon(silkbom_gui::app_icon()),
        ..Default::default()
    }
}

/// 包住 eframe App 回调：任意一次 UI panic 都转成弹窗，而不是让窗口直接消失。
struct GuardedApp {
    inner: SilkbomApp,
    panic_message: Option<String>,
}

impl GuardedApp {
    fn new(inner: SilkbomApp) -> Self {
        Self {
            inner,
            panic_message: gui_panic::take(),
        }
    }

    fn poll_panic(&mut self, ctx: &Context) {
        if self.panic_message.is_none() {
            if let Some(message) = gui_panic::take() {
                self.panic_message = Some(message);
                ctx.request_repaint();
            }
        }
    }

    fn show_panic_modal(&mut self, ctx: &Context) {
        let Some(message) = self.panic_message.clone() else {
            return;
        };
        let mut open = true;
        let mut close = false;
        let mut exit = false;
        let mut details = message;
        Modal::new("runtime-panic", &mut open)
            .heading(tr("app.panic_heading"))
            .header_icon(icon::WARNING.to_string())
            .header_accent(Accent::Red)
            .alert(true)
            .close_on_backdrop(false)
            .footer(|ui| {
                if ui.add(Button::new(tr("common.close"))).clicked() {
                    close = true;
                }
                if ui
                    .add(Button::new(tr("app.exit")).accent(Accent::Red))
                    .clicked()
                {
                    exit = true;
                }
            })
            .show(ctx, |ui| {
                ui.label(tr("app.panic_body"));
                ui.add_space(SPACE_2);
                ui.add(
                    egui::TextEdit::multiline(&mut details)
                        .interactive(false)
                        .desired_rows(8)
                        .desired_width(f32::INFINITY),
                );
            });
        if close {
            open = false;
        }
        if exit {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if !open {
            self.panic_message = None;
        }
    }
}

impl eframe::App for GuardedApp {
    fn logic(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        self.poll_panic(ctx);
        if self.panic_message.is_none() {
            let _ = gui_panic::catch(|| self.inner.logic(ctx, frame));
            self.poll_panic(ctx);
        }
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_panic(&ctx);
        let _ = gui_panic::catch(|| self.inner.ui(ui, frame));
        self.poll_panic(&ctx);
        self.show_panic_modal(&ctx);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let _ = gui_panic::catch(|| self.inner.save(storage));
    }
}

fn main() -> eframe::Result {
    // Windows 子系统构建没有控制台；先把 panic 文本留到进程内，再由弹窗展示。
    gui_panic::install();

    // 全局 logger 与 worker 共用同一通道，UI 侧统一 drain。
    let (log_tx, log_rx) = bounded(5000);
    log::set_boxed_logger(Box::new(GuiLogger::new(log_tx.clone()))).expect("install GUI logger");
    // GUI 日志面板只展示项目自身的 Debug+ 记录（GuiLogger 再按 target 过滤）。
    // Trace 会让 eframe/egui 的 repaint/pointer 事件在鼠标移动时刷屏。
    log::set_max_level(log::LevelFilter::Debug);

    let argv_paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();

    let result = eframe::run_native(
        "Silkbom",
        native_options(),
        Box::new(move |cc| {
            match gui_panic::catch(|| SilkbomApp::new(cc, log_rx, log_tx, argv_paths)) {
                Some(app) => Ok(Box::new(GuardedApp::new(app)) as Box<dyn eframe::App>),
                None => {
                    let detail =
                        gui_panic::take().unwrap_or_else(|| "unknown startup panic".to_owned());
                    Err(Box::new(std::io::Error::other(format!(
                        "{}: {detail}",
                        tr("app.panic_startup")
                    ))))
                }
            }
        }),
    );
    if let Err(error) = &result {
        // 启动阶段还没有窗口可弹；用原生对话框兜底，避免 windows_subsystem 下静默退出。
        rfd::MessageDialog::new()
            .set_title("Silkbom")
            .set_description(format!("{}: {error}", tr("app.panic_startup")))
            .show();
    }
    result
}
