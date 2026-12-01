//! 框架无关的任务层：选项、任务状态、UI 消息与日志记录。
//!
//! 本模块不依赖 egui/eframe，可被任意端口（GUI、测试、daemon）使用。

pub mod cancel;
pub mod runner;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crossbeam_channel::Sender;
use log::{Level, Log, Record};
use silkbom::format::OutputUnit;
use silkbom::html::config::HtmlConfig;
use silkbom::pipeline::{Event, Stage};

pub use cancel::CancelToken;
pub use runner::Runner;

/// 任务标识，单调递增。
pub type JobId = u64;

/// 耗时展示的唯一口径：整数 ms 起步，到秒用 `s` 小数，到分钟用 `m.ss.ms`。
///
/// 状态栏与运行日志共用，避免出现 `26.54ms` / `11.0769ms` 这类无意义精度。
/// 采用截断而非四舍五入，免得 999.6ms 显示成 1.000s 造成单位跳变的观感。
/// 分段定宽 + 单位间单空格：`26ms` / `01s 023ms` / `1m 01s 234ms`；
/// 定宽让同一批任务的行尾时长对齐，空格让单位边界无需逐个数字地辨认。
pub fn format_elapsed(elapsed: Duration) -> String {
    let total_ms = elapsed.as_millis();
    if total_ms < 1_000 {
        return format!("{total_ms}ms");
    }
    let seconds = (total_ms / 1_000) % 60;
    let millis = total_ms % 1_000;
    if total_ms < 60_000 {
        return format!("{seconds:02}s {millis:03}ms");
    }
    format!("{}m {seconds:02}s {millis:03}ms", total_ms / 60_000)
}

/// 转换选项；默认值对齐 CLI 默认行为。
#[derive(Debug, Clone)]
pub struct ConvertOptions {
    pub template_dir: Option<PathBuf>,
    pub output_dir: Option<PathBuf>,
    pub max_workers: usize,
    /// IBOM output unit (auto/mm/mil), shared with the CLI.
    pub output_unit: OutputUnit,
    /// HTML 生成配置；转换开始时随其他选项一起快照，Runner 不再自行取默认值。
    pub html_config: HtmlConfig,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            template_dir: None,
            output_dir: None,
            max_workers: 1,
            output_unit: OutputUnit::Auto,
            html_config: HtmlConfig::default(),
        }
    }
}

impl ConvertOptions {
    /// 与 CLI 拖放路径一致：同目录同 stem + 稳定 8 位后缀，扩展名改为 `.html`；
    /// 指定输出目录时改为 `<dir>/<stem>_<8hex>.html`。stem 保留原始大小写。
    /// 后缀由执行时单次读取得到的源文件摘要生成，与内容严格同源。
    pub fn output_path_for(input: &Path, output_dir: Option<&Path>, digest: &[u8; 32]) -> PathBuf {
        silkbom::artifact::output_path(input, "html", output_dir, digest)
    }
}

/// 单个任务的生命周期状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobState {
    Queued,
    Running { stage: Option<Stage> },
    Succeeded { output: PathBuf, elapsed: Duration },
    Failed { message: String },
    Cancelled { stage: &'static str },
}

/// 状态/进度/日志边界上流向 UI 的消息。
#[derive(Debug, Clone)]
pub enum UiMessage {
    Added(JobId, PathBuf),
    Progress(JobId, Event),
    State(JobId, JobState),
    FinishedAll,
}

/// 与进度流分离的技术日志。`job` 为 `None` 表示与具体任务无关。
#[derive(Debug, Clone)]
pub struct LogRecord {
    pub job: Option<JobId>,
    /// 任务日志的来源文件名；并发时用来区分同阶段的重复行。
    pub label: Option<String>,
    pub level: log::Level,
    pub target: &'static str,
    pub message: String,
    /// 面板渲染用的完整文本，入队时格式化一次，避免每帧对可见行重复分配。
    pub line: String,
}

impl LogRecord {
    pub fn new(
        job: Option<JobId>,
        label: Option<String>,
        level: log::Level,
        target: &'static str,
        message: String,
    ) -> Self {
        // 统一顺序：时间 → 级别 → 来源 → 任务 → 正文。
        // 时间用本地时区毫秒，便于把并发交错的日志按先后排列；级别定宽缩写置第二位。
        let tag = silkbom::log_level::abbrev(level);
        let stamp = silkbom::log_level::timestamp();
        let line = match &label {
            Some(label) => format!("[{stamp}] [{tag}] [{target}] [{label}] : {message}"),
            None => format!("[{stamp}] [{tag}] [{target}] : {message}"),
        };
        Self {
            job,
            label,
            level,
            target,
            message,
            line,
        }
    }

    /// 面板显示文本：前缀不变，正文按当前界面语言翻译。
    /// `line` 仍是英文原文，供 CLI/JSONL 与测试共用。
    pub fn display_line(&self) -> String {
        self.display_line_in(&*rust_i18n::locale())
    }

    /// 显式语言的显示版本，供测试锁定前缀与正文的组合。
    pub fn display_line_in(&self, locale: &str) -> String {
        let translated = crate::log_i18n::display_in(&self.message, locale);
        if translated == self.message {
            return self.line.clone();
        }
        let prefix_len = self.line.len() - self.message.len();
        format!("{}{}", &self.line[..prefix_len], translated)
    }

    /// 两行式日志的前缀（时间 → 级别 → 来源 → 任务），不含正文。
    /// 前缀是技术标识，不随界面语言翻译。
    pub fn display_prefix(&self) -> &str {
        let prefix_len = self.line.len() - self.message.len();
        &self.line[..prefix_len]
    }

    /// 两行式日志的正文，按当前界面语言翻译。
    pub fn display_body(&self) -> String {
        self.display_body_in(&*rust_i18n::locale())
    }

    /// 显式语言的正文，供测试锁定翻译不与全局 locale 竞争。
    pub fn display_body_in(&self, locale: &str) -> String {
        crate::log_i18n::display_in(&self.message, locale)
    }
}

/// 并发日志的可读前缀：直接用文件名，比 8 位哈希更容易与队列行对应。
pub fn job_label(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// 把 `log::Log` 记录转发到 GUI 日志通道的轻量 sink。
///
/// 不安装全局 logger：由 `main` 决定何时 `log::set_boxed_logger`。
/// 发送一律 `try_send`，满则丢弃，绝不阻塞调用方。
#[derive(Clone)]
pub struct GuiLogger {
    tx: Sender<LogRecord>,
    job: Option<JobId>,
    label: Option<String>,
    // log 的 target 在 Record<'_> 里不保证 'static；同一个 target 只泄漏一次。
    targets: Arc<Mutex<HashSet<&'static str>>>,
}

impl GuiLogger {
    pub fn new(tx: Sender<LogRecord>) -> Self {
        Self {
            tx,
            job: None,
            label: None,
            targets: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    /// 绑定任务 id 与文件名，转发时自动填入 `LogRecord.job` 与日志前缀。
    pub fn with_job(tx: Sender<LogRecord>, job: JobId, label: String) -> Self {
        Self {
            job: Some(job),
            label: Some(label),
            ..Self::new(tx)
        }
    }

    fn intern_target(&self, target: &str) -> &'static str {
        let mut targets = self.targets.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(interned) = targets.get(target) {
            return interned;
        }
        let leaked: &'static str = Box::leak(target.to_owned().into_boxed_str());
        targets.insert(leaked);
        leaked
    }
}

/// 日志面板只显示本项目记录。eframe/egui 在每次鼠标移动时会产生大量
/// `trace!`（repaint/pointer 事件），不能让它们挤掉转换日志。
fn is_project_log(metadata: &log::Metadata<'_>) -> bool {
    (metadata.target().starts_with("silkbom::") || metadata.target().starts_with("silkbom_gui::"))
        && metadata.level() <= Level::Debug
}

impl Log for GuiLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        is_project_log(metadata)
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let _ = self.tx.try_send(LogRecord::new(
            self.job,
            self.label.clone(),
            record.level(),
            self.intern_target(record.target()),
            record.args().to_string(),
        ));
    }

    fn flush(&self) {}
}

#[cfg(test)]
mod tests {
    use super::{format_elapsed, LogRecord};
    use std::time::Duration;

    #[test]
    fn elapsed_uses_fixed_width_segments() {
        let cases = [
            (0, "0ms"),
            (26, "26ms"),
            (999, "999ms"),
            (1_000, "01s 000ms"),
            (1_023, "01s 023ms"),
            (59_999, "59s 999ms"),
            (60_000, "1m 00s 000ms"),
            (61_234, "1m 01s 234ms"),
            (3_661_234, "61m 01s 234ms"),
        ];
        for (ms, expected) in cases {
            assert_eq!(format_elapsed(Duration::from_millis(ms as u64)), expected);
        }
    }

    #[test]
    fn elapsed_truncates_submillisecond_precision() {
        assert_eq!(format_elapsed(Duration::from_micros(26_540)), "26ms");
        assert_eq!(format_elapsed(Duration::from_micros(999_900)), "999ms");
        assert_eq!(
            format_elapsed(Duration::from_micros(1_023_900)),
            "01s 023ms"
        );
    }

    #[test]
    fn log_timestamp_has_fixed_millisecond_shape() {
        let stamp = silkbom::log_level::timestamp();
        assert_eq!(stamp.len(), 12, "{stamp}");
        let bytes = stamp.as_bytes();
        assert_eq!(bytes[2], b':');
        assert_eq!(bytes[5], b':');
        assert_eq!(bytes[8], b'.');
        assert!(
            stamp
                .bytes()
                .enumerate()
                .all(|(i, b)| [2, 5, 8].contains(&i) || b.is_ascii_digit()),
            "{stamp}"
        );
    }

    #[test]
    fn display_line_keeps_prefix_and_translates_body_only() {
        let record = LogRecord::new(
            None,
            Some("board.brd".to_owned()),
            log::Level::Warn,
            "silkbom_gui::runner",
            "[W-CONSTRAINT-UNMODELED] BRD design rules absent from IBOM: x1D 1, x2C 7 (BoardIR.constraints only)".to_owned(),
        );
        assert_eq!(record.display_line_in("en"), record.line);
        // 前缀顺序：时间 → 级别 → 来源 → 任务 → 正文。
        let rest = record.line.split_once("] ").unwrap().1;
        assert!(
            rest.starts_with("[WRN] [silkbom_gui::runner] [board.brd] : [W-CONSTRAINT-UNMODELED] "),
            "{rest}"
        );
        let zh = record.display_line_in(crate::i18n::ZH_CN);
        assert!(zh.contains("设计规则"), "{zh}");
        assert!(zh.starts_with(&record.line[..12]), "{zh}");
    }

    #[test]
    fn two_line_display_splits_technical_prefix_from_translated_body() {
        let record = LogRecord::new(
            None,
            Some("board.brd".to_owned()),
            log::Level::Warn,
            "silkbom_gui::runner",
            "[W-CONSTRAINT-UNMODELED] BRD design rules absent from IBOM: x1D 1, x2C 7 (BoardIR.constraints only)".to_owned(),
        );
        let prefix = record.display_prefix();
        // 前缀含时间/级别/来源/任务，不含正文，也不含正文里的设计规则字样。
        assert!(prefix.contains("[WRN]"), "{prefix}");
        assert!(prefix.contains("[silkbom_gui::runner]"), "{prefix}");
        assert!(prefix.contains("[board.brd]"), "{prefix}");
        assert!(!prefix.contains("BRD design rules"), "{prefix}");
        assert!(prefix.ends_with(" : "), "{prefix}");
        // 正文按界面语言翻译，且不含技术前缀（显式 locale，避免全局竞争）。
        let body = record.display_body_in(crate::i18n::ZH_CN);
        assert!(body.contains("设计规则"), "{body}");
        assert!(!body.contains("[WRN]"), "{body}");
        // 前缀 + 正文 == 完整显示行，信息不丢。
        assert_eq!(
            format!("{prefix}{body}"),
            record.display_line_in(crate::i18n::ZH_CN)
        );
    }
}
