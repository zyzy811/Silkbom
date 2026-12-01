mod common;

use std::time::Duration;

use log::{Level, Log, Record};
use silkbom::pipeline::Event;
use silkbom_gui::core::{ConvertOptions, GuiLogger, JobState, Runner, UiMessage};

use common::TempDir;

#[test]
fn failure_is_a_state_message_and_an_error_log_record() {
    let tmp = TempDir::new("failure");
    let missing = tmp.path().join("missing-board.brd");
    let options = ConvertOptions {
        output_dir: Some(tmp.path().to_path_buf()),
        ..ConvertOptions::default()
    };
    let runner = Runner::new(options).expect("runner");
    let state_rx = runner.state_rx();
    let log_rx = runner.log_rx();

    // 入队前置校验由 GUI 层负责；Runner 直接让 worker 在读文件时报错。
    let id = runner.enqueue([missing])[0];

    let mut states = Vec::new();
    while let Ok(msg) = state_rx.recv_timeout(Duration::from_secs(30)) {
        let done = matches!(msg, UiMessage::FinishedAll);
        states.push(msg);
        if done {
            break;
        }
    }
    let message = states
        .iter()
        .find_map(|m| match m {
            UiMessage::State(j, JobState::Failed { message }) if *j == id => Some(message.clone()),
            _ => None,
        })
        .expect("Failed state");
    assert!(message.contains("missing-board.brd"), "{message}");

    let logs: Vec<_> = std::iter::from_fn(|| log_rx.try_recv().ok()).collect();
    assert!(
        logs.iter()
            .any(|r| r.job == Some(id) && r.level == Level::Error),
        "expected ERROR LogRecord bound to job: {logs:#?}"
    );
    assert!(!logs.iter().any(|r| r.level == Level::Warn));
    assert!(
        !states
            .iter()
            .any(|m| matches!(m, UiMessage::Progress(_, Event::Warning(_)))),
        "no warning may enter the state stream"
    );
    assert!(!tmp.path().join("missing-board.html").exists());
}

#[test]
fn gui_logger_forwards_the_log_trait_record() {
    let (tx, rx) = crossbeam_channel::bounded(8);
    let logger = GuiLogger::new(tx.clone());
    Log::log(
        &logger,
        &Record::builder()
            .args(format_args!("plain log"))
            .level(Level::Warn)
            .target("silkbom::test_plain")
            .build(),
    );
    let record = rx.try_recv().expect("forwarded record");
    assert_eq!(record.job, None);
    assert_eq!(record.level, Level::Warn);
    assert_eq!(record.target, "silkbom::test_plain");
    assert_eq!(record.message, "plain log");

    let logger = GuiLogger::with_job(tx.clone(), 42, "board.brd".to_owned());
    Log::log(
        &logger,
        &Record::builder()
            .args(format_args!("job log"))
            .level(Level::Error)
            .target("silkbom_gui::test_job")
            .build(),
    );
    let record = rx.try_recv().expect("forwarded job record");
    assert_eq!(record.job, Some(42));
    assert_eq!(record.label.as_deref(), Some("board.brd"));
    assert_eq!(record.message, "job log");
    assert!(
        record
            .line
            .contains("[ERR] [silkbom_gui::test_job] [board.brd] : "),
        "{}",
        record.line
    );
}

#[test]
fn gui_logger_drops_framework_trace_and_external_targets() {
    let (tx, rx) = crossbeam_channel::bounded(8);
    let logger = GuiLogger::new(tx);
    for (target, level) in [
        ("eframe::native::run", Level::Trace),
        ("egui", Level::Trace),
        ("silkbom::scanner", Level::Trace),
    ] {
        Log::log(
            &logger,
            &Record::builder()
                .args(format_args!("mouse movement noise"))
                .level(level)
                .target(target)
                .build(),
        );
    }
    assert!(
        rx.try_recv().is_err(),
        "no framework/trace log may reach the UI"
    );

    Log::log(
        &logger,
        &Record::builder()
            .args(format_args!("stage timing"))
            .level(Level::Debug)
            .target("silkbom::field_reader")
            .build(),
    );
    let record = rx.try_recv().expect("project debug log is kept");
    assert_eq!(record.target, "silkbom::field_reader");
    assert_eq!(record.message, "stage timing");
}
