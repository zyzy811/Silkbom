//! 后台任务执行器。通道纪律：状态/结果 unbounded，进度与日志 bounded + `try_send`。

use std::cell::Cell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crossbeam_channel::{bounded, select, unbounded, Receiver, Sender};
use log::{Level, Log, Record};
use silkbom::error::{Error, Result};
use silkbom::format::{LengthUnit, OutputUnit};
use silkbom::hash::hex_prefix;
use silkbom::html::template::Template;
use silkbom::pipeline::{Event, LoadedBoard, Pipeline};

use super::{
    format_elapsed, job_label, CancelToken, ConvertOptions, GuiLogger, JobId, JobState, LogRecord,
    UiMessage,
};

const PROGRESS_CAP: usize = 256;
const LOG_CAP: usize = 5000;
const LOG_TARGET: &str = "silkbom_gui::runner";

/// 队列只携带路径。摘要在任务真正执行时与解析共用同一次文件读取。
type WorkItem = (JobId, PathBuf);

/// 拥有工作线程与转发线程的任务执行器。`Drop` 会先取消再 join，不泄漏线程。
pub struct Runner {
    state_tx: Sender<UiMessage>,
    state_rx: Receiver<UiMessage>,
    log_rx: Receiver<LogRecord>,
    work_tx: Sender<WorkItem>,
    shutdown_tx: Sender<()>,
    tokens: Arc<Mutex<HashMap<JobId, CancelToken>>>,
    pending: Arc<AtomicUsize>,
    next_id: AtomicU64,
    workers: Vec<JoinHandle<()>>,
    forwarder: Option<JoinHandle<()>>,
    stopped: bool,
}

impl Runner {
    /// 加载一次模板并启动 `max_workers.clamp(1, 2)` 个 worker。
    ///
    /// 内部创建日志通道，`log_rx()` 可读取 worker 日志。GUI 使用
    /// [`Runner::with_log_sender`] 与全局 logger 共用外部通道。
    pub fn new(options: ConvertOptions) -> Result<Self> {
        let (log_tx, log_rx) = bounded::<LogRecord>(LOG_CAP);
        Self::build(options, log_tx, log_rx, 1)
    }

    /// 使用外部日志通道构造 Runner，使全局 `GuiLogger` 与 worker 日志
    /// 汇入同一个 bounded 通道。此构造器的 `log_rx()` 返回空接收端，
    /// 调用方应持有外部 `Receiver<LogRecord>` 读取日志。
    pub fn with_log_sender(options: ConvertOptions, log_tx: Sender<LogRecord>) -> Result<Self> {
        Self::build(options, log_tx, crossbeam_channel::never(), 1)
    }

    /// 与 [`Self::with_log_sender`] 相同，但指定首个任务 ID。
    /// GUI 每轮新建 Runner，需从上一轮最大 ID 之后续号，否则新任务会覆盖
    /// 旧任务的队列记录（跳过已完成后，已完成项变成未完成）。
    pub fn with_log_sender_from(
        options: ConvertOptions,
        log_tx: Sender<LogRecord>,
        first_job_id: JobId,
    ) -> Result<Self> {
        Self::build(options, log_tx, crossbeam_channel::never(), first_job_id)
    }

    fn build(
        options: ConvertOptions,
        log_tx: Sender<LogRecord>,
        log_rx: Receiver<LogRecord>,
        first_job_id: JobId,
    ) -> Result<Self> {
        let template = Arc::new(Template::load(options.template_dir.as_deref())?);
        let (state_tx, state_rx) = unbounded::<UiMessage>();
        let (progress_tx, progress_rx) = bounded::<(JobId, Event)>(PROGRESS_CAP);
        let (work_tx, work_rx) = unbounded::<WorkItem>();
        let (shutdown_tx, shutdown_rx) = unbounded::<()>();
        let tokens = Arc::new(Mutex::new(HashMap::new()));
        let pending = Arc::new(AtomicUsize::new(0));

        let forward_tx = state_tx.clone();
        let forwarder = thread::Builder::new()
            .name("silkbom-gui-progress".to_owned())
            .spawn(move || {
                for (job, event) in progress_rx.iter() {
                    let _ = forward_tx.send(UiMessage::Progress(job, event));
                }
            })?;

        let options = Arc::new(options);
        let workers = (0..options.max_workers.clamp(1, 2))
            .map(|index| {
                let options = Arc::clone(&options);
                let template = Arc::clone(&template);
                let work_rx = work_rx.clone();
                let shutdown_rx = shutdown_rx.clone();
                let progress_tx = progress_tx.clone();
                let log_tx = log_tx.clone();
                let state_tx = state_tx.clone();
                let tokens = Arc::clone(&tokens);
                let pending = Arc::clone(&pending);
                thread::Builder::new()
                    .name(format!("silkbom-gui-worker-{index}"))
                    .spawn(move || {
                        worker_loop(
                            options,
                            template,
                            work_rx,
                            shutdown_rx,
                            progress_tx,
                            log_tx,
                            state_tx,
                            tokens,
                            pending,
                        );
                    })
            })
            .collect::<std::io::Result<Vec<_>>>()?;

        Ok(Self {
            state_tx,
            state_rx,
            log_rx,
            work_tx,
            shutdown_tx,
            tokens,
            pending,
            next_id: AtomicU64::new(first_job_id),
            workers,
            forwarder: Some(forwarder),
            stopped: false,
        })
    }

    /// 先投递 Added/Queued，再累计 pending，最后投递工作项；
    /// 保证最后一个任务完成时 pending 归零只发一次 `FinishedAll`。
    ///
    /// 只投递路径；摘要在 worker 执行该任务时随解析一次性读出，避免整批
    /// 文件在点击开始时同步扫描，也让身份与内容来自同一快照。
    pub fn enqueue<I: IntoIterator<Item = PathBuf>>(&self, inputs: I) -> Vec<JobId> {
        let inputs: Vec<PathBuf> = inputs.into_iter().collect();
        if inputs.is_empty() {
            if self.pending.load(Ordering::SeqCst) == 0 {
                let _ = self.state_tx.send(UiMessage::FinishedAll);
            }
            return Vec::new();
        }

        let first = self
            .next_id
            .fetch_add(inputs.len() as u64, Ordering::SeqCst);
        let ids: Vec<JobId> = (first..first + inputs.len() as u64).collect();
        {
            let mut tokens = self.tokens.lock().unwrap_or_else(|e| e.into_inner());
            for (id, input) in ids.iter().zip(inputs.iter()) {
                tokens.insert(*id, CancelToken::new(false));
                let _ = self.state_tx.send(UiMessage::Added(*id, input.clone()));
                let _ = self.state_tx.send(UiMessage::State(*id, JobState::Queued));
            }
        }
        self.pending.fetch_add(inputs.len(), Ordering::SeqCst);
        for (id, input) in ids.iter().zip(inputs) {
            let _ = self.work_tx.send((*id, input));
        }
        ids
    }

    /// 请求取消单个任务；取消在 pipeline 的下一个检查点生效。
    pub fn cancel(&self, id: JobId) {
        let tokens = self.tokens.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(token) = tokens.get(&id) {
            token.cancel();
        }
    }

    /// 请求取消所有未完成的任务。
    pub fn cancel_all(&self) {
        let tokens = self.tokens.lock().unwrap_or_else(|e| e.into_inner());
        for token in tokens.values() {
            token.cancel();
        }
    }

    pub fn state_rx(&self) -> Receiver<UiMessage> {
        self.state_rx.clone()
    }

    pub fn log_rx(&self) -> Receiver<LogRecord> {
        self.log_rx.clone()
    }

    /// 尚未完成的任务数（排队中 + 执行中）。
    pub fn active_count(&self) -> usize {
        self.pending.load(Ordering::SeqCst)
    }

    /// 幂等：取消全部、唤醒 worker 退出，然后 join worker 与转发线程。
    pub fn shutdown(&mut self) {
        if self.stopped {
            return;
        }
        self.stopped = true;
        self.cancel_all();
        for _ in 0..self.workers.len() {
            let _ = self.shutdown_tx.try_send(());
        }
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
        if let Some(forwarder) = self.forwarder.take() {
            let _ = forwarder.join();
        }
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn no_cancel() -> bool {
    false
}

#[allow(clippy::too_many_arguments)]
fn worker_loop(
    options: Arc<ConvertOptions>,
    template: Arc<Template>,
    work_rx: Receiver<WorkItem>,
    shutdown_rx: Receiver<()>,
    progress_tx: Sender<(JobId, Event)>,
    log_tx: Sender<LogRecord>,
    state_tx: Sender<UiMessage>,
    tokens: Arc<Mutex<HashMap<JobId, CancelToken>>>,
    pending: Arc<AtomicUsize>,
) {
    loop {
        let (job, input) = select! {
            recv(work_rx) -> item => match item {
                Ok(item) => item,
                Err(_) => break,
            },
            recv(shutdown_rx) -> _ => break,
        };
        run_job(
            job,
            &input,
            &options,
            &template,
            &progress_tx,
            &log_tx,
            &state_tx,
            &tokens,
            &pending,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn run_job(
    job: JobId,
    input: &Path,
    options: &ConvertOptions,
    template: &Template,
    progress_tx: &Sender<(JobId, Event)>,
    log_tx: &Sender<LogRecord>,
    state_tx: &Sender<UiMessage>,
    tokens: &Mutex<HashMap<JobId, CancelToken>>,
    pending: &AtomicUsize,
) {
    let cancel_owned = {
        let guard = tokens.lock().unwrap_or_else(|e| e.into_inner());
        guard.get(&job).map(CancelToken::as_closure)
    };
    let cancel: &dyn Fn() -> bool = match &cancel_owned {
        Some(token) => token,
        None => &no_cancel,
    };

    let elapsed_total = Cell::new(Duration::ZERO);
    let logger = GuiLogger::with_job(log_tx.clone(), job, job_label(input));
    let sink = |event: Event| {
        match &event {
            Event::Started(stage) => {
                let _ = state_tx.send(UiMessage::State(
                    job,
                    JobState::Running {
                        stage: Some(*stage),
                    },
                ));
            }
            Event::Finished(stage, elapsed) => {
                elapsed_total.set(elapsed_total.get() + *elapsed);
                logger.log(
                    &Record::builder()
                        .args(format_args!(
                            "{} done {}",
                            stage.as_str(),
                            format_elapsed(*elapsed)
                        ))
                        .level(Level::Debug)
                        .target(LOG_TARGET)
                        .build(),
                );
            }
            Event::Warning(message) => {
                logger.log(
                    &Record::builder()
                        .args(format_args!("{message}"))
                        .level(Level::Warn)
                        .target(LOG_TARGET)
                        .build(),
                );
            }
        }
        let _ = progress_tx.try_send((job, event));
    };
    let pipeline = Pipeline::new(&sink, cancel);

    let mut html_config = options.html_config.clone();
    // 执行到本任务时才读取源文件一次：摘要、头部探测、解析共享同一份字节，
    // 排队期间 BRD 被重存也不会出现“旧身份 + 新内容”。
    let loaded = LoadedBoard::read(input, LengthUnit::Nm);
    if let Ok(item) = &loaded {
        // source_sha16 是派生字段，与文件名后缀同源。
        html_config.source_sha16 = hex_prefix(&item.digest, 16);
        // 头部字节已在同一次 read 中取得，不再额外开文件；探测只影响日志，
        // 坏头部留给真正的解析阶段报错，不让探测提前否决任务。
        if let Ok(meta) = silkbom::probe::probe_bytes(&item.header) {
            logger.log(
                &Record::builder()
                    .args(format_args!(
                        "board: Allegro {} {}/{}",
                        meta.version.label(),
                        meta.units.as_str(),
                        meta.unit_divisor
                    ))
                    .level(Level::Debug)
                    .target(LOG_TARGET)
                    .build(),
            );
            if options.output_unit == OutputUnit::Auto {
                logger.log(
                    &Record::builder()
                        .args(format_args!(
                            "IBOM unit: auto={} (board header)",
                            meta.auto_unit().label()
                        ))
                        .level(Level::Debug)
                        .target(LOG_TARGET)
                        .build(),
                );
            }
        }
    }
    let result = (|| -> Result<PathBuf> {
        let item = loaded?;
        let source = item.source.with_output_unit(options.output_unit);
        let html = pipeline.board_to_html(source, template, &html_config)?;
        let output =
            ConvertOptions::output_path_for(input, options.output_dir.as_deref(), &item.digest);
        fs::write(&output, html)?;
        Ok(output)
    })();

    match result {
        Ok(output) => {
            let _ = state_tx.send(UiMessage::State(
                job,
                JobState::Succeeded {
                    output,
                    elapsed: elapsed_total.get(),
                },
            ));
        }
        Err(Error::Cancelled(stage)) => {
            let _ = state_tx.send(UiMessage::State(job, JobState::Cancelled { stage }));
        }
        Err(err) => {
            let message = err.to_string();
            logger.log(
                &Record::builder()
                    .args(format_args!("{message}"))
                    .level(Level::Error)
                    .target(LOG_TARGET)
                    .build(),
            );
            let _ = state_tx.send(UiMessage::State(job, JobState::Failed { message }));
        }
    }

    tokens
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&job);
    if pending.fetch_sub(1, Ordering::SeqCst) == 1 {
        let _ = state_tx.send(UiMessage::FinishedAll);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use silkbom::format::LengthUnit;
    use silkbom::html::config::HtmlConfig;
    use silkbom::pipeline::BoardSource;
    use std::cell::RefCell;
    use std::path::Path;

    #[test]
    fn preset_cancel_stops_at_parse_boundary_without_output() {
        let cancel = CancelToken::new(true);
        let cancel_closure = cancel.as_closure();
        let events = RefCell::new(Vec::new());
        let sink = |event: Event| events.borrow_mut().push(event);
        let pipeline = Pipeline::new(&sink, &cancel_closure);
        let template = Template::load(None).expect("builtin template");
        let marker = format!("preset-cancel-{}.brd", std::process::id());
        let source = BoardSource::from_bytes(Vec::new(), &marker, LengthUnit::Nm);

        let result = pipeline.board_to_html(source, &template, &HtmlConfig::default());

        assert!(matches!(result, Err(Error::Cancelled("parse"))));
        assert!(
            events.borrow().is_empty(),
            "cancelled stage must emit neither Started nor Finished"
        );
        let output = ConvertOptions::output_path_for(Path::new(&marker), None, &[0u8; 32]);
        assert!(!output.exists(), "cancelled job must not write output");
    }

    #[test]
    fn with_log_sender_uses_the_external_channel() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let input = root.join("data/samples/Allegro/17.2/nixie/nixie.brd");
        assert!(input.exists(), "sample missing: {}", input.display());

        let (log_tx, log_rx) = bounded(LOG_CAP);
        let runner = Runner::with_log_sender(ConvertOptions::default(), log_tx)
            .expect("runner with external log channel");
        let state_rx = runner.state_rx();
        runner.enqueue([input]);
        while let Ok(msg) = state_rx.recv_timeout(Duration::from_secs(30)) {
            if matches!(msg, UiMessage::FinishedAll) {
                break;
            }
        }
        let logs: Vec<_> = std::iter::from_fn(|| log_rx.try_recv().ok()).collect();
        assert!(
            logs.iter().any(|r| r.level == Level::Debug),
            "external channel must receive stage-finished logs: {logs:#?}"
        );
        assert!(
            logs.iter().any(|r| r.level == Level::Warn),
            "Event::Warning from the project stage must reach the log channel, \
             otherwise GUI users never see it: {logs:#?}"
        );
    }

    #[test]
    fn with_log_sender_from_starts_at_requested_job_id() {
        let (log_tx, _log_rx) = bounded(LOG_CAP);
        let runner = Runner::with_log_sender_from(ConvertOptions::default(), log_tx, 900)
            .expect("runner with explicit start id");
        let state_rx = runner.state_rx();
        // 只检查首条 Added 消息；Drop 会取消 worker，不依赖实际转换结果。
        runner.enqueue([PathBuf::from("missing.brd")]);
        match state_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("Added")
        {
            UiMessage::Added(id, _) => assert_eq!(id, 900),
            other => panic!("unexpected first message: {other:?}"),
        }
    }
}
