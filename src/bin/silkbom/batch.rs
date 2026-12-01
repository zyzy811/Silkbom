//! Drag-and-drop batch conversion: input detection, ordered parallel workers,
//! stable-suffix HTML output, and the one-shot Windows console pause.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use silkbom::format::LengthUnit;
use silkbom::html::config::HtmlConfig;
use silkbom::html::template::Template;
use silkbom::pipeline::{BoardSource, Event, LoadedBoard, Pipeline};

use super::args::{GlobalArgs, ProgressMode};
use super::commands::{drop_output_path, with_source_sha};
use super::logging::{emit_event, error_json_line, CliError, LogSink};

type BatchSlot = (Vec<Event>, silkbom::error::Result<String>);

/// A drag-and-drop invocation is one or more existing `.brd` files passed as
/// bare positional arguments (Explorer's shell association). Explicit
/// subcommands are script-facing and must never block on input.
fn is_existing_brd(arg: &str) -> bool {
    Path::new(arg)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("brd") && Path::new(arg).is_file())
        .unwrap_or(false)
}

fn is_drop_invocation(raw: &[String]) -> bool {
    let mut boards = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        let token = raw[i].as_str();
        match token {
            "-h" | "--help" | "-V" | "--version" | "help" => return false,
            "--log-file" | "--progress" | "--jobs" => {
                if i + 1 >= raw.len() {
                    return false;
                }
                i += 2;
                continue;
            }
            _ if token.starts_with("--log-file=")
                || token.starts_with("--progress=")
                || token.starts_with("--jobs=") =>
            {
                i += 1;
                continue;
            }
            _ if token.starts_with('-') => return false,
            _ => {
                boards.push(token);
                i += 1;
            }
        }
    }
    !boards.is_empty() && boards.iter().all(|board| is_existing_brd(board))
}

pub(crate) fn detect_drop(raw: &[String]) -> bool {
    is_drop_invocation(raw)
}

/// Convert up to `--jobs` boards in parallel, but return events and results in
/// the original input order: stage lines stay stable for downstream parsers.
fn convert_batch(
    sources: Vec<BoardSource>,
    template: &Template,
    configs: &[HtmlConfig],
    jobs: usize,
) -> Vec<BatchSlot> {
    let len = sources.len();
    debug_assert_eq!(configs.len(), len, "one config per board (source_sha16)");
    let slots: Mutex<Vec<Option<BatchSlot>>> = Mutex::new((0..len).map(|_| None).collect());
    let chunk_size = len.div_ceil(jobs);
    std::thread::scope(|scope| {
        for (chunk_index, chunk) in sources.chunks(chunk_size).enumerate() {
            let slots = &slots;
            let base = chunk_index * chunk_size;
            let configs = &configs[base..base + chunk.len()];
            scope.spawn(move || {
                for (offset, (source, config)) in chunk.iter().zip(configs).enumerate() {
                    let events = std::cell::RefCell::new(Vec::new());
                    let result = {
                        let sink = |event: Event| events.borrow_mut().push(event);
                        let never_cancel: fn() -> bool = || false;
                        let pipeline = Pipeline::new(&sink, &never_cancel);
                        pipeline.board_to_html(source.clone(), template, config)
                    };
                    let mut guard = slots.lock().unwrap_or_else(|e| e.into_inner());
                    guard[base + offset] = Some((events.into_inner(), result));
                }
            });
        }
    });
    slots
        .into_inner()
        .unwrap_or_else(|e| e.into_inner())
        .into_iter()
        .map(|slot| slot.expect("every board has a conversion result"))
        .collect()
}

/// Explorer-launched console apps close their window on exit, hiding both
/// progress and errors. Pause once at the end of a drag-and-drop run so the
/// user can read the result. No-op off Windows.
#[cfg(windows)]
pub(crate) fn pause_on_drag_and_drop() {
    use std::io::BufRead;
    eprintln!("\nPress Enter to close this window...");
    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);
}

#[cfg(not(windows))]
pub(crate) fn pause_on_drag_and_drop() {}

fn report_drop_failure(message: &str, global: &GlobalArgs, logs: Option<&LogSink>) {
    if global.progress == ProgressMode::Text {
        eprintln!("error: {message}");
    }
    if let Some(logs) = logs {
        logs.write_line(&error_json_line(message));
    }
}

pub(crate) fn cmd_drop(
    global: &GlobalArgs,
    logs: Option<&LogSink>,
    boards: Vec<PathBuf>,
) -> Result<(), CliError> {
    if boards.is_empty() {
        return Err(CliError::Usage(String::new()));
    }
    for board in &boards {
        if !is_existing_brd(&board.to_string_lossy()) {
            return Err(CliError::Usage(format!(
                "drag-and-drop expects existing .brd file(s), got '{}'",
                board.display()
            )));
        }
    }
    let template = Template::load(None)?;
    // 每块板只读一次：摘要与解析来自同一份字节快照，避免预读摘要与实际解析
    // 之间被重存导致身份漂移。
    let loaded = boards
        .iter()
        .map(|b| {
            LoadedBoard::read(b, LengthUnit::Nm)
                .map(|item| (item.source.with_output_unit(global.unit), item.digest))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let digests: Vec<[u8; 32]> = loaded.iter().map(|(_, d)| *d).collect();
    let sources: Vec<BoardSource> = loaded.into_iter().map(|(s, _)| s).collect();
    // 每个任务的 config 都带自己的 source_sha16；convert_batch 用 per-slot config。
    let configs = digests
        .iter()
        .map(|d| with_source_sha(HtmlConfig::default(), d))
        .collect::<Vec<_>>();
    let results = convert_batch(sources, &template, &configs, global.jobs as usize);
    let mut failures = 0usize;
    for ((board, digest), (events, result)) in boards.iter().zip(&digests).zip(results) {
        for event in events {
            emit_event(event, global.progress);
        }
        match result {
            Ok(html_text) => {
                let out = drop_output_path(board, digest);
                if let Err(e) = fs::write(&out, html_text) {
                    report_drop_failure(
                        &format!("{}: write {}: {}", board.display(), out.display(), e),
                        global,
                        logs,
                    );
                    failures += 1;
                }
            }
            Err(e) => {
                report_drop_failure(&format!("{}: {}", board.display(), e), global, logs);
                failures += 1;
            }
        }
    }
    if failures > 0 {
        Err(CliError::Runtime(format!(
            "{} of {} board(s) failed",
            failures,
            boards.len()
        )))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_and_drop_only_matches_existing_brd_files() {
        let board = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/data/samples/Allegro/17.2/beaglebone_ai/beaglebone_ai.brd"
        );
        assert!(is_existing_brd(board));
        assert!(!is_existing_brd("missing.brd"));
        assert!(!is_existing_brd("some.txt"));
        assert!(!is_existing_brd("parse"));

        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(is_drop_invocation(&args(&[board])));
        assert!(is_drop_invocation(&args(&[board, board])));
        assert!(is_drop_invocation(&args(&["--jobs", "2", board])));
        assert!(!is_drop_invocation(&args(&[])));
        assert!(!is_drop_invocation(&args(&["parse", board])));
        assert!(!is_drop_invocation(&args(&[board, "missing.brd"])));
    }
}
