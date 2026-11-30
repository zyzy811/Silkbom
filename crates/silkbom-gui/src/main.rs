#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use std::path::PathBuf;

use crossbeam_channel::bounded;
use silkbom_gui::app::SilkbomApp;
use silkbom_gui::core::GuiLogger;

fn native_options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_icon(silkbom_gui::app_icon()),
        ..Default::default()
    }
}

fn main() -> eframe::Result {
    // 全局 logger 与 worker 共用同一通道，UI 侧统一 drain。
    let (log_tx, log_rx) = bounded(5000);
    log::set_boxed_logger(Box::new(GuiLogger::new(log_tx.clone()))).expect("install GUI logger");
    // GUI 日志面板只展示项目自身的 Debug+ 记录（GuiLogger 再按 target 过滤）。
    // Trace 会让 eframe/egui 的 repaint/pointer 事件在鼠标移动时刷屏。
    log::set_max_level(log::LevelFilter::Debug);

    let argv_paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();

    eframe::run_native(
        "Silkbom",
        native_options(),
        Box::new(move |cc| Ok(Box::new(SilkbomApp::new(cc, log_rx, log_tx, argv_paths)))),
    )
}
