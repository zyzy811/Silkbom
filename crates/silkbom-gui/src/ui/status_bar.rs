//! 底栏：任务统计与版本信息，只读。

use super::SilkbomApp;
use crate::core::JobState;
use egui::{Align, Layout, Ui};

pub fn show(app: &mut SilkbomApp, ui: &mut Ui) {
    let mut done = 0usize;
    let mut failed = 0usize;
    for job in app.jobs.values() {
        if matches!(
            job.state,
            JobState::Succeeded { .. } | JobState::Failed { .. } | JobState::Cancelled { .. }
        ) {
            done += 1;
        }
        if matches!(job.state, JobState::Failed { .. }) {
            failed += 1;
        }
    }
    ui.horizontal(|ui| {
        ui.label(
            rust_i18n::t!(
                "common.jobs_status",
                done = done,
                total = app.jobs.len(),
                failed = failed
            )
            .to_string(),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(format!("v{}", env!("CARGO_PKG_VERSION")));
        });
    });
}
