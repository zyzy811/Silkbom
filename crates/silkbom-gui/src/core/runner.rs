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
use silkbom::html::template::Template;
use silkbom::pipeline::{BoardSource, Event, Pipeline};

use super::{
    format_elapsed, job_label, CancelToken, ConvertOptions, GuiLogger, JobId, JobState, LogRecord,
    UiMessage,
};

const PROGRESS_CAP: usize = 256;
const LOG_CAP: usize = 5000;
const LOG_TARGET: &str = "silkbom_gui::runner";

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
        Self::build(options, log_tx, log_rx)
    }

    /// 使用外部日志通道构造 Runner，使全局 `GuiLogger` 与 worker 日志
    /// 汇入同一个 bounded 通道。此构造器的 `log_rx()` 返回空接收端，
    /// 调用方应持有外部 `Receiver<LogRecord>` 读取日志。
    pub fn with_log_sender(options: ConvertOptions, log_tx: Sender<LogRecord>) -> Result<Self> {
        Self::build(options, log_tx, crossbeam_channel::never())
    }

    fn build(
        options: ConvertOptions,
        log_tx: Sender<LogRecord>,
        log_rx: Receiver<LogRecord>,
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
            next_id: AtomicU64::new(1),
            workers,
            forwarder: Some(forwarder),
            stopped: false,
        })
    }

    /// 先投递 Added/Queued，再累计 pending，最后投递工作项；
    /// 保证最后一个任务完成时 pending 归零只发一次 `FinishedAll`。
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

    let html_config = options.html_config.clone();
    // Read board version/unit from the header before converting. Probe only
    // touches the first 1 KB, so this adds no measurable cost; a bad header is
    // left to the real parse stage to report, so probe never fails a job.
    if let Ok(meta) = silkbom::probe::probe(input) {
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
    let result = (|| -> Result<PathBuf> {
        let source =
            BoardSource::from_path(input, LengthUnit::Nm)?.with_output_unit(options.output_unit);
        let html = pipeline.board_to_html(source, template, &html_config)?;
        let output = ConvertOptions::output_path_for(input, options.output_dir.as_deref());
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
        let output = ConvertOptions::output_path_for(Path::new(&marker), None);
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
}
