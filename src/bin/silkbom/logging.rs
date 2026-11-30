//! Errors, progress events and the JSONL log sink.
//!
//! The CLI maps library errors to exit codes and optional `--log-file`
//! records; stage events go to stderr as text or JSONL. The JSON schemas
//! here are a port contract: GUI/daemon consumers read the same shapes.

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::process;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use log::kv::{Key, Source, Value, VisitSource};
use log::{Level, LevelFilter, Log, Record};
use serde_json::{json, Value as JsonValue};

use silkbom::error::Error as LibError;
use silkbom::pipeline::{Event, Pipeline};

use super::args::{GlobalArgs, ProgressMode, USAGE_HINT};

pub(crate) type JsonMap = serde_json::Map<String, JsonValue>;

/// 文本模式的统一来源字段。JSONL 有自己的 `target`，此处只服务人类可读行。
const CLI_SOURCE: &str = "silkbom_cli";

fn cli_line(level: Level, message: &str) -> String {
    silkbom::log_level::human_line(level, CLI_SOURCE, message)
}

pub(crate) enum CliError {
    Usage(String),
    Runtime(String),
}

impl CliError {
    pub(crate) fn message(&self) -> &str {
        match self {
            Self::Usage(msg) | Self::Runtime(msg) => msg,
        }
    }
}

impl From<LibError> for CliError {
    fn from(err: LibError) -> Self {
        if err.is_usage() {
            Self::Usage(err.to_string())
        } else {
            Self::Runtime(err.to_string())
        }
    }
}

impl From<silkbom::html::Error> for CliError {
    fn from(err: silkbom::html::Error) -> Self {
        Self::from(LibError::from(err))
    }
}

/// Human-readable stage events. JSON mode keeps the same `Event` values but
/// serialises them; GUI/daemon ports consume the identical schema.
fn cli_event_line(event: Event) -> String {
    let (level, message) = match event {
        Event::Started(stage) => (Level::Info, format!("[{}] start", stage.as_str())),
        Event::Finished(stage, elapsed) => (
            Level::Info,
            format!("[{}] done ({}ms)", stage.as_str(), elapsed.as_millis()),
        ),
        Event::Warning(message) => (Level::Warn, message),
    };
    cli_line(level, &message)
}

fn cli_event(event: Event) {
    eprintln!("{}", cli_event_line(event));
}

pub(crate) fn emit_event(event: Event, progress: ProgressMode) {
    match progress {
        ProgressMode::Json => eprintln!("{}", event.to_json_line()),
        ProgressMode::Text => cli_event(event),
    }
}

pub(crate) fn with_pipeline<R>(progress: ProgressMode, run: impl FnOnce(&Pipeline<'_>) -> R) -> R {
    static NEVER_CANCEL: fn() -> bool = || false;
    let sink = |event: Event| emit_event(event, progress);
    let pipeline = Pipeline::new(&sink, &NEVER_CANCEL);
    run(&pipeline)
}

fn kv_value_json(value: &Value<'_>) -> JsonValue {
    if let Some(v) = value.to_bool() {
        JsonValue::Bool(v)
    } else if let Some(v) = value.to_i64() {
        json!(v)
    } else if let Some(v) = value.to_u64() {
        json!(v)
    } else if let Some(v) = value.to_f64() {
        json!(v)
    } else if let Some(v) = value.to_char() {
        json!(v.to_string())
    } else if let Some(v) = value.to_borrowed_str() {
        json!(v)
    } else {
        // Display-only / error values still survive as a string instead of
        // being dropped: level/target/message are always present regardless.
        json!(value.to_string())
    }
}

fn collect_kv(source: &dyn Source) -> JsonMap {
    struct Collect<'k> {
        pairs: BTreeMap<Key<'k>, Value<'k>>,
    }

    impl<'k> VisitSource<'k> for Collect<'k> {
        fn visit_pair(&mut self, key: Key<'k>, value: Value<'k>) -> Result<(), log::kv::Error> {
            self.pairs.insert(key, value);
            Ok(())
        }
    }

    let mut visitor = Collect {
        pairs: BTreeMap::new(),
    };
    let _ = source.visit(&mut visitor);
    let mut out = JsonMap::new();
    for (key, value) in visitor.pairs {
        out.insert(key.as_str().to_owned(), kv_value_json(&value));
    }
    out
}

/// One `{"stream":"log", ...}` JSONL record. KV fields are appended when the
/// producer supplied them; unreadable KV never removes level/target/message.
pub(crate) fn log_json_line(level: Level, target: &str, message: &str, kvs: &dyn Source) -> String {
    let mut obj = JsonMap::new();
    obj.insert("stream".to_owned(), json!("log"));
    obj.insert("level".to_owned(), json!(level.as_str()));
    obj.insert("target".to_owned(), json!(target));
    obj.insert("message".to_owned(), json!(message));
    for (key, value) in collect_kv(kvs) {
        obj.insert(key, value);
    }
    JsonValue::Object(obj).to_string()
}

/// Fatal errors are `Result::Err(CliError)` in the library sense; in the log
/// file they get their own stream tag so consumers can separate them from
/// diagnostic records.
pub(crate) fn error_json_line(message: &str) -> String {
    let mut obj = JsonMap::new();
    obj.insert("stream".to_owned(), json!("error"));
    obj.insert("message".to_owned(), json!(message));
    JsonValue::Object(obj).to_string()
}

pub(crate) struct LogSink {
    pub(crate) writer: Mutex<BufWriter<File>>,
    progress: ProgressMode,
    write_failed: AtomicBool,
}

/// A lost diagnostic is never silent, but it must not corrupt the selected
/// stderr protocol: text mode gets a human warning, JSON mode gets an Event
/// line on the same stream as progress.
fn log_write_failure_line(progress: ProgressMode, message: &str) -> String {
    match progress {
        ProgressMode::Text => cli_line(Level::Warn, message),
        ProgressMode::Json => Event::Warning(message.to_owned()).to_json_line(),
    }
}

impl LogSink {
    pub(crate) fn open(path: &Path, progress: ProgressMode) -> Result<Arc<Self>, CliError> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|e| {
                CliError::Usage(format!("cannot open --log-file {}: {}", path.display(), e))
            })?;
        Ok(Arc::new(Self {
            writer: Mutex::new(BufWriter::new(file)),
            progress,
            write_failed: AtomicBool::new(false),
        }))
    }

    pub(crate) fn write_line(&self, line: &str) {
        let mut writer = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = writeln!(writer, "{line}").and_then(|_| writer.flush()) {
            self.report_write_failure(&e);
        }
    }

    fn report_write_failure(&self, err: &std::io::Error) {
        // Keep the first failure visible once; every later line is already
        // known to be unwritable, so repeated warnings would only be noise.
        if !self.write_failed.swap(true, Ordering::Relaxed) {
            let message = format!("cannot write --log-file: {err}");
            eprintln!("{}", log_write_failure_line(self.progress, &message));
        }
    }
}

struct FileLogger(Arc<LogSink>);

impl Log for FileLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= Level::Trace
    }

    fn log(&self, record: &Record<'_>) {
        let line = log_json_line(
            record.level(),
            record.target(),
            &record.args().to_string(),
            record.key_values(),
        );
        self.0.write_line(&line);
    }

    fn flush(&self) {
        let mut writer = self.0.writer.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = writer.flush() {
            self.0.report_write_failure(&e);
        }
    }
}

pub(crate) fn install_logger(global: &GlobalArgs) -> Option<Arc<LogSink>> {
    let path = global.log_file.as_ref()?;
    let sink = match LogSink::open(path, global.progress) {
        Ok(sink) => sink,
        Err(e) => usage_exit(e.message()),
    };
    // A CLI installs its logger exactly once for the process lifetime, so a
    // leaked 'static reference avoids needing the `alloc` feature on `log`.
    let logger: &'static FileLogger = Box::leak(Box::new(FileLogger(Arc::clone(&sink))));
    if log::set_logger(logger).is_err() {
        usage_exit("logger already installed");
    }
    log::set_max_level(LevelFilter::Trace);
    Some(sink)
}

pub(crate) fn validate_global(global: &GlobalArgs) -> Result<(), CliError> {
    if global.progress == ProgressMode::Json && global.log_file.is_none() {
        return Err(CliError::Usage(
            "--progress json requires --log-file <path>".to_owned(),
        ));
    }
    Ok(())
}

pub(crate) fn usage_exit(message: &str) -> ! {
    eprintln!("{}", cli_line(Level::Error, message));
    eprint!("{USAGE_HINT}");
    process::exit(2);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_text_lines_share_the_gui_prefix_order() {
        let started = cli_event_line(Event::Started(silkbom::pipeline::Stage::Parse));
        assert!(
            started.ends_with("] [INF] [silkbom_cli] : [parse] start"),
            "{started}"
        );
        let warning = cli_event_line(Event::Warning("warn text".to_owned()));
        assert!(warning.ends_with("] [WRN] [silkbom_cli] : warn text"));
    }

    #[test]
    fn log_write_failure_keeps_progress_protocol() {
        let message = "cannot write --log-file: disk full";
        let text = log_write_failure_line(ProgressMode::Text, message);
        assert!(
            text.ends_with(&format!("] [WRN] [silkbom_cli] : {message}")),
            "{text}"
        );

        let line = log_write_failure_line(ProgressMode::Json, message);
        let parsed: JsonValue = serde_json::from_str(&line).expect("warning line is JSON");
        assert_eq!(parsed["event"], "warning");
        assert_eq!(parsed["message"], message);
    }

    #[test]
    fn jsonl_log_keeps_full_level_name_not_abbreviation() {
        let empty_kv: &[(&str, u8)] = &[];
        let line = log_json_line(Level::Debug, "silkbom::scanner", "probe", &empty_kv);
        let parsed: JsonValue = serde_json::from_str(&line).expect("log line is JSON");
        assert_eq!(parsed["stream"], "log");
        assert_eq!(parsed["level"], Level::Debug.as_str());
        assert_eq!(parsed["level"], "DEBUG");
        assert_ne!(parsed["level"], silkbom::log_level::abbrev(Level::Debug));
    }
}
