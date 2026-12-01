//! eframe 主界面：输入、转换、任务表、日志与设置。
//!
//! 运行期参数在转换开始时快照给 Runner；设置面板在任务执行期间只读。
//! 主题只作用于 egui 自身，不进入 `HtmlConfig`。

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender};
use eframe::{App, CreationContext, Frame, Storage};
use egui::{
    Align, Color32, Context, CornerRadius, CursorIcon, Id, Layout, Rect, Response, RichText, Sense,
    Stroke, StrokeKind, Ui, UiBuilder, Vec2, ViewportCommand,
};
use elegance::{Accent, Badge, BadgeTone, Button, ButtonSize, Modal, ProgressBar, Toast, Toasts};
use log::Level;
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, WindowHandle,
};
use rust_i18n::t;
use silkbom::format::OutputUnit;
use silkbom::pipeline::{Event, Stage};
use silkbom::probe::{inspect, BoardFormat, BrdInspection};

use crate::core::{format_elapsed, ConvertOptions, JobId, JobState, LogRecord, Runner, UiMessage};
use crate::i18n::tr;
use crate::settings::{
    format_list, parse_list, BomMode, BomView, BomViewMode, CanvasDir, GuiField, HtmlLanguage,
    HtmlSection, HtmlTheme, LayerView, LocaleChoice, Pin1Highlight, Settings, SettingsGroup,
    ThemeChoice, BOARD_ROTATION_MAX_DEG, BOARD_ROTATION_STEP_DEG,
};
use crate::theme::{
    current, icon, AccentChoice, EMPTY_STATE_ICON_SIZE, FIELD_APPLY_SLOT, FIELD_CONTROL_MAX_WIDTH,
    FIELD_LABEL_WIDTH, FIELD_PATH_BUTTON_SLOT, FIELD_RESET_BUTTON_WIDTH, FIELD_ROW_HEIGHT,
    FONT_BODY, FONT_MONO, FONT_SMALL, LOG_MAX_HEIGHT, LOG_MIN_HEIGHT, LOG_RAIL_WIDTH,
    META_TYPE_WIDTH, META_UNIT_WIDTH, META_VERSION_WIDTH, QUEUE_ACTION_SLOT, QUEUE_REMOVE_SLOT,
    RADIUS_MD, SEGMENT_CONTROL_WIDTH, SLIDER_ROW_HEIGHT, SPACE_1, SPACE_2,
};
use crate::widgets::{inline_select, outline_press_feedback, segmented};

#[path = "ui/mod.rs"]
mod ui;

const MAX_STATE_PER_FRAME: usize = 256;
const MAX_LOG_PER_FRAME: usize = 256;
const LOG_HISTORY_CAP: usize = 5000;
const LOG_RENDER_LIMIT: usize = 200;
const CANCEL_DEBOUNCE: Duration = Duration::from_millis(500);
const REPAINT_INTERVAL: Duration = Duration::from_millis(100);

/// HTML 参数页中哪些分组用树 / 行式控件，而不是逐字段平铺。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HtmlTreeKind {
    None,
    Layers,
    ComponentText,
}

/// 单位下拉文案，与 CLI 的 `--unit auto|mm|mil` 一致。
fn unit_label(unit: OutputUnit) -> String {
    let key = match unit {
        OutputUnit::Auto => "app.unit_auto",
        OutputUnit::Mm => "app.unit_mm",
        OutputUnit::Mil => "app.unit_mil",
    };
    tr(key)
}
/// 再次开始时默认只处理未完成项：成功项跳过，失败/取消/排队项可重试。
fn pending_inputs(inputs: &[PathBuf], jobs: &HashMap<JobId, JobView>) -> Vec<PathBuf> {
    inputs
        .iter()
        .filter(|path| {
            !jobs.values().any(|job| {
                job.input.as_path() == path.as_path()
                    && matches!(job.state, JobState::Succeeded { .. })
            })
        })
        .cloned()
        .collect()
}

/// 核心用 language-neutral 的 `unknown`；GUI 统一显示为「未知」并弱化处理。
fn meta_text(value: &str) -> RichText {
    if value == "unknown" {
        RichText::new(tr("common.unknown")).weak()
    } else {
        RichText::new(value.to_owned())
    }
}

/// 主题色预设色块：圆角正方形（Ant ColorPicker 口径），选中项加粗描边；不引入下拉框层级。
fn color_swatch(ui: &mut Ui, id: &str, color: Color32, selected: bool, label: &str) -> bool {
    let size = Vec2::splat(24.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let response = ui.interact(rect, Id::unique(id), Sense::click());
    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::same(RADIUS_MD as u8);
        ui.painter().rect_filled(rect, radius, color);
        let stroke = if selected || response.hovered() {
            Stroke::new(2.0, ui.visuals().strong_text_color())
        } else {
            Stroke::new(1.0, ui.visuals().widgets.inactive.bg_stroke.color)
        };
        ui.painter()
            .rect_stroke(rect, radius, stroke, StrokeKind::Middle);
    }
    response.on_hover_text(label).clicked()
}

/// 固定尺寸但按左边缘放置控件。
///
/// `Ui::add_sized` 内部用 `centered_and_justified`，短文本会在固定槽里居中；
/// 字段标签与路径文本必须贴同一条左基线，因此改用左对齐布局分配同样的尺寸。
/// 控件统一保持上限，主题色例外；路径按钮与恢复按钮都紧跟路径文字。
/// 返回的是控件区宽度，恢复按钮另占行尾预留槽。
fn field_control_width(field: GuiField, available: f32, reset_reserve: f32) -> f32 {
    let available = available - reset_reserve;
    if field == GuiField::Accent {
        // 主题色行要同时容下自适应触发器与 6 个预设色块。
        available.max(80.0)
    } else {
        available.clamp(80.0, FIELD_CONTROL_MAX_WIDTH)
    }
}

fn left_sized(ui: &mut Ui, size: Vec2, widget: impl egui::Widget) -> Response {
    // 横向贴左槽边、纵向按行中线居中；Align::LEFT 在横排里等价于顶部对齐，
    // 会让标题与 30px 高的下拉框呈现"上对齐"错觉。
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        // 不占满槽宽时，父布局只按文本实际宽度推进光标，后续列会向前挤。
        ui.take_available_width();
        ui.add(widget)
    })
    .inner
}

/// 可操作的空状态：装饰图标 + 主文案（加粗）+ 下一步副文案。
/// `framed` 时额外画淡色圆角框，表达「可放置文件的区域」。
fn empty_state_ui(
    ui: &mut Ui,
    palette: &crate::theme::Palette,
    glyph: char,
    title: &str,
    sub: &str,
    framed: bool,
) {
    let height = if framed { 88.0 } else { 68.0 };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    if framed {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(RADIUS_MD as u8),
            Stroke::new(1.0, palette.divider),
            StrokeKind::Inside,
        );
    }
    // 内容画在预留 rect 内部，垂直居中；不要在 rect 之后另起布局。
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child.vertical_centered(|ui| {
        ui.add(egui::Label::new(
            RichText::new(glyph.to_string())
                .size(EMPTY_STATE_ICON_SIZE)
                .color(palette.text_faint),
        ));
        ui.add(egui::Label::new(
            RichText::new(title)
                .size(FONT_BODY)
                .strong()
                .color(palette.text),
        ));
        ui.add(egui::Label::new(
            RichText::new(sub)
                .size(FONT_SMALL)
                .color(palette.text_muted),
        ));
    });
}

/// 日志导轨竖线端点：从图标底部贯穿到内容底部；内容比图标矮时不倒挂。
fn log_rail_segment(rail: egui::Rect, content_bottom: f32) -> [egui::Pos2; 2] {
    let x = rail.center().x;
    let bottom = content_bottom.max(rail.bottom());
    [egui::pos2(x, rail.bottom()), egui::pos2(x, bottom)]
}

// 两个 Card 共用父 scope_id，ScrollArea 默认 id_salt 相同会共享滚动状态，
// 日志区 stick_to_bottom 会把队列区一起拉到底部。显式区分。
const QUEUE_SCROLL_ID: &str = "silkbom-queue-scroll";
const LOGS_SCROLL_ID: &str = "silkbom-logs-scroll";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LogFilter {
    All,
    WarningsAndErrors,
}

impl LogFilter {
    fn accepts(self, record: &LogRecord) -> bool {
        match self {
            Self::All => true,
            Self::WarningsAndErrors => matches!(record.level, Level::Warn | Level::Error),
        }
    }
}

/// 关窗事件如何处置。我们的 `ViewportCommand::Close` 下一帧会被 egui 回送成
/// `close_requested()`；已决定退出时必须放行，否则会自己取消自己的关闭请求。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CloseAction {
    Accept,
    CancelForConfirm,
    IgnoreOwnClose,
}

fn close_action(closing: bool, running: bool) -> CloseAction {
    if closing {
        CloseAction::IgnoreOwnClose
    } else if running {
        CloseAction::CancelForConfirm
    } else {
        CloseAction::Accept
    }
}

#[derive(Debug, Clone)]
struct JobView {
    input: PathBuf,
    state: JobState,
    stage: Option<Stage>,
}

/// 已有成功任务时再次点击开始：让用户选「跳过已完成」还是「重新转换全部」。
struct ReconvertPrompt {
    inputs: Vec<PathBuf>,
    options: ConvertOptions,
    done: usize,
}

/// 待展示的 Toast。终态与错误先入队，在 `ui()` 末尾统一投递，避免借 `Ui` 跨帧持有。
struct Notice {
    title: String,
    description: String,
    tone: BadgeTone,
}

/// 原生对话框的父窗口句柄。由 `CreationContext` 捕获后按值持有，
/// 生命周期与 eframe 主窗口一致；无可用句柄时返回 `Err`，`rfd` 会安全忽略。
#[derive(Clone, Copy, Default)]
struct ParentWindow {
    window: Option<RawWindowHandle>,
    display: Option<RawDisplayHandle>,
}

impl ParentWindow {
    fn from_cc(cc: &CreationContext<'_>) -> Self {
        Self {
            window: cc.window_handle().ok().map(|handle| handle.as_raw()),
            display: cc.display_handle().ok().map(|handle| handle.as_raw()),
        }
    }
}

impl HasWindowHandle for ParentWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        match self.window {
            // Safety: raw handle 来自仍存活的 eframe 主窗口，借出周期不超过该窗口。
            Some(raw) => unsafe { Ok(WindowHandle::borrow_raw(raw)) },
            None => Err(HandleError::NotSupported),
        }
    }
}

impl HasDisplayHandle for ParentWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        match self.display {
            // Safety: 同上，display handle 与主窗口同生命周期。
            Some(raw) => unsafe { Ok(DisplayHandle::borrow_raw(raw)) },
            None => Err(HandleError::NotSupported),
        }
    }
}

/// egui 应用状态。`new` 只预填存在的 `.brd`，不自动开始转换。
pub struct SilkbomApp {
    /// 文件对话框的父窗口：让原生弹窗归属主窗口，避免点击穿透并改善焦点/居中。
    parent: ParentWindow,
    page: ui::Page,
    /// 左导航展开态；纯视图状态，不写入应用配置。
    nav_expanded: bool,
    settings: Settings,
    log_rx: Receiver<LogRecord>,
    log_tx: Sender<LogRecord>,
    runner: Option<Runner>,
    state_rx: Option<Receiver<UiMessage>>,
    inputs: Vec<PathBuf>,
    /// 入列时只读头部得到的展示元信息；键与 `inputs` 一一对应。
    infos: HashMap<PathBuf, BrdInspection>,
    jobs: HashMap<JobId, JobView>,
    logs: VecDeque<LogRecord>,
    log_filter: LogFilter,
    last_error: Option<String>,
    cancel_message: Option<String>,
    last_cancel_click: Option<Instant>,
    close_confirm: bool,
    closing: bool,
    close_cmd_sent: bool,
    reconvert: Option<ReconvertPrompt>,
    notices: VecDeque<Notice>,
    /// 列表字段的编辑副本：只有点“应用”才写回 Settings。
    fields_draft: String,
    checkboxes_draft: String,
}

impl SilkbomApp {
    pub fn new(
        cc: &CreationContext<'_>,
        log_rx: Receiver<LogRecord>,
        log_tx: Sender<LogRecord>,
        argv_paths: Vec<PathBuf>,
    ) -> Self {
        let settings = cc.storage.map(Settings::load).unwrap_or_default();
        crate::i18n::set_locale(&settings.locale.locale());
        let fields_draft = format_list(&settings.fields);
        let checkboxes_draft = format_list(&settings.checkboxes);
        let inputs: Vec<PathBuf> = argv_paths
            .into_iter()
            .filter(|path| is_brd(path) && path.is_file())
            .collect();
        let infos = inputs
            .iter()
            .map(|path| (path.clone(), inspect(path)))
            .collect();
        Self {
            parent: ParentWindow::from_cc(cc),
            page: ui::Page::default(),
            nav_expanded: true,
            settings,
            log_rx,
            log_tx,
            runner: None,
            state_rx: None,
            inputs,
            infos,
            jobs: HashMap::new(),
            logs: VecDeque::new(),
            log_filter: LogFilter::All,
            last_error: None,
            cancel_message: None,
            last_cancel_click: None,
            close_confirm: false,
            closing: false,
            close_cmd_sent: false,
            reconvert: None,
            notices: VecDeque::new(),
            fields_draft,
            checkboxes_draft,
        }
    }

    fn is_running(&self) -> bool {
        self.runner
            .as_ref()
            .is_some_and(|runner| runner.active_count() > 0)
    }

    fn apply_state(&mut self, message: UiMessage) {
        match message {
            UiMessage::Added(id, path) => {
                self.jobs.insert(
                    id,
                    JobView {
                        input: path,
                        state: JobState::Queued,
                        stage: None,
                    },
                );
            }
            UiMessage::Progress(id, event) => {
                if let (Some(job), Event::Started(stage)) = (self.jobs.get_mut(&id), event) {
                    job.stage = Some(stage);
                }
            }
            UiMessage::State(id, state) => {
                if let Some(job) = self.jobs.get_mut(&id) {
                    if let JobState::Running { stage } = &state {
                        job.stage = *stage;
                    }
                    let name = job
                        .input
                        .file_name()
                        .map(|value| value.to_string_lossy().into_owned())
                        .unwrap_or_else(|| job.input.to_string_lossy().into_owned());
                    match &state {
                        JobState::Succeeded { output, .. } => self.notices.push_back(Notice {
                            title: t!("app.convert_done", name = name).to_string(),
                            description: output.to_string_lossy().into_owned(),
                            tone: BadgeTone::Ok,
                        }),
                        JobState::Failed { message } => self.notices.push_back(Notice {
                            title: t!("app.convert_failed", name = name).to_string(),
                            description: message.clone(),
                            tone: BadgeTone::Danger,
                        }),
                        JobState::Cancelled { stage } => {
                            let stage_text = stage_label(*stage);
                            self.notices.push_back(Notice {
                                title: t!("app.job_cancelled", name = name).to_string(),
                                description: t!("app.cancelled_short", stage = stage_text)
                                    .to_string(),
                                tone: BadgeTone::Warning,
                            });
                        }
                        JobState::Queued | JobState::Running { .. } => {}
                    }
                    job.state = state;
                }
            }
            UiMessage::FinishedAll => {
                // 任务结束后设置恢复可编辑；runner 保留至下次转换时被替换。
            }
        }
    }

    fn snapshot_options(&self) -> ConvertOptions {
        ConvertOptions {
            template_dir: self.settings.template_dir.clone(),
            output_dir: self.settings.output_dir.clone(),
            max_workers: self.settings.max_workers,
            output_unit: self.settings.unit,
            html_config: self.settings.html_config(),
        }
    }

    fn start_conversion(&mut self) {
        if self.inputs.is_empty() {
            self.note_error(tr("app.add_brd_first"));
            return;
        }
        let options = self.snapshot_options();
        let done = self.inputs.len() - pending_inputs(&self.inputs, &self.jobs).len();
        if done > 0 {
            // 批处理类工具的常见做法：默认跳过已完成，仍允许显式全量重跑。
            self.reconvert = Some(ReconvertPrompt {
                inputs: self.inputs.clone(),
                options,
                done,
            });
            return;
        }
        self.prepare_launch(options, self.inputs.clone());
    }

    /// 点击开始时只做写入前置校验，不触碰 BRD 内容：摘要、头部探测与解析
    /// 都在任务真正执行时由 worker 从同一次读取中取得。单个文件读取失败只
    /// 让该任务失败，不阻断整批。
    fn prepare_launch(&mut self, options: ConvertOptions, inputs: Vec<PathBuf>) {
        if inputs.is_empty() {
            self.notices.push_back(Notice {
                title: tr("app.no_duplicate"),
                description: tr("app.no_duplicate_detail"),
                tone: BadgeTone::Warning,
            });
            return;
        }
        if let Err(message) = probe_outputs(&inputs, options.output_dir.as_deref()) {
            self.note_error(message);
            return;
        }
        self.launch(options, inputs);
    }

    /// 每轮转换都会新建 Runner；从现有最大 ID 后续号，避免新任务覆盖
    /// 上一轮已完成任务的队列记录（跳过已完成时尤其明显）。
    fn next_job_id(&self) -> JobId {
        self.jobs
            .keys()
            .copied()
            .max()
            .map_or(1, |id| id.saturating_add(1))
    }

    fn launch(&mut self, options: ConvertOptions, inputs: Vec<PathBuf>) {
        let runner =
            match Runner::with_log_sender_from(options, self.log_tx.clone(), self.next_job_id()) {
                Ok(runner) => runner,
                Err(error) => {
                    self.note_error(t!("app.launch_failed", error = error).to_string());
                    return;
                }
            };
        self.state_rx = Some(runner.state_rx());
        runner.enqueue(inputs);
        self.runner = Some(runner);
        self.last_error = None;
    }

    fn request_cancel(&mut self) {
        let now = Instant::now();
        if self
            .last_cancel_click
            .is_some_and(|last| now.duration_since(last) < CANCEL_DEBOUNCE)
        {
            return;
        }
        self.last_cancel_click = Some(now);
        if let Some(runner) = &self.runner {
            runner.cancel_all();
        }
        self.cancel_message = Some(tr("app.cancel_message"));
    }

    fn note_invalid(&mut self, invalid: &[PathBuf]) {
        if invalid.is_empty() {
            return;
        }
        let names: Vec<String> = invalid
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        self.note_error(t!("app.ignored_non_brd", names = names.join("、")).to_string());
    }

    fn note_error(&mut self, message: String) {
        self.notices.push_back(Notice {
            title: message.clone(),
            description: String::new(),
            tone: BadgeTone::Danger,
        });
        self.last_error = Some(message);
    }

    fn add_paths(&mut self, paths: Vec<PathBuf>) {
        let mut unreadable = Vec::new();
        for path in paths {
            if !is_brd(&path) || self.inputs.contains(&path) {
                continue;
            }
            // 阶段一：1 KiB 头部读取，立刻筛掉打不开或不是 Allegro 的文件，
            // 不让它们占位到真正执行时才失败。
            let info = inspect(&path);
            if info.format == BoardFormat::Unknown {
                unreadable.push(path);
                continue;
            }
            self.infos.insert(path.clone(), info);
            self.inputs.push(path);
        }
        if !unreadable.is_empty() {
            let names = unreadable
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("、");
            self.note_error(t!("app.ignored_unreadable", names = names).to_string());
        }
    }

    fn handle_drops(&mut self, ctx: &Context) {
        let dropped = ctx.input(|input| input.raw.dropped_files.clone());
        let (valid, invalid) =
            filter_brd(dropped.into_iter().map(|file| file.path().to_path_buf()));
        self.add_paths(valid);
        self.note_invalid(&invalid);
    }

    pub(crate) fn open_path(&mut self, path: &Path) {
        if let Err(error) = open_in_shell(path) {
            self.note_error(
                t!(
                    "app.open_failed",
                    path = path.display().to_string(),
                    error = error
                )
                .to_string(),
            );
        }
    }

    /// 原生文件对话框统一入口：保留 `new()` 的平台初始化，只附加父窗口。
    pub(crate) fn file_dialog(&self) -> rfd::FileDialog {
        rfd::FileDialog::new().set_parent(&self.parent)
    }

    /// 首页的「转换选项」卡片。
    pub fn fields_ui(&mut self, group: SettingsGroup, ui: &mut Ui) {
        self.render_fields(
            &group.label(),
            GuiField::ALL
                .into_iter()
                .filter(|field| field.group() == group),
            ui,
            HtmlTreeKind::None,
        );
    }

    /// HTML 参数页的分组卡片。
    pub fn html_fields_ui(&mut self, section: HtmlSection, ui: &mut Ui) {
        let tree_kind = match section {
            HtmlSection::LayersColors => HtmlTreeKind::Layers,
            HtmlSection::ComponentText => HtmlTreeKind::ComponentText,
            _ => HtmlTreeKind::None,
        };
        let fields = GuiField::ALL
            .into_iter()
            .filter(move |field| field.group() == SettingsGroup::Html && section.contains(*field));
        self.render_fields(&section.label(), fields, ui, tree_kind);
    }

    /// 视图组成：按最近方向回写五态 `bom_view`；仅 BOM 时保留方向供切回。
    fn set_bom_view_mode(&mut self, mode: BomViewMode) {
        self.settings.bom_view = BomView::from_mode_dir(mode, self.settings.canvas_dir);
    }

    /// 排布方向：仅 BOM 时只记录方向，其余按当前视图组成回写五态值。
    fn set_canvas_dir(&mut self, dir: CanvasDir) {
        self.settings.canvas_dir = dir;
        let mode = self.settings.bom_view.view_mode();
        if mode != BomViewMode::BomOnly {
            self.settings.bom_view = BomView::from_mode_dir(mode, dir);
        }
    }

    fn render_fields(
        &mut self,
        heading: &str,
        fields: impl Iterator<Item = GuiField>,
        ui: &mut Ui,
        tree_kind: HtmlTreeKind,
    ) {
        let running = self.is_running();
        // 列表字段先编辑副本，点“应用”才写回 Settings；运行期快照不受影响。
        let mut fields_draft = std::mem::take(&mut self.fields_draft);
        let mut checkboxes_draft = std::mem::take(&mut self.checkboxes_draft);

        // 大量同构控件用宏生成控件表达式，文案与样式仍与既有字段一致。
        macro_rules! html_switch {
            ($ui:ident, $member:ident) => {{
                $ui.add(
                    elegance::Switch::new(&mut self.settings.$member, tr("common.enable"))
                        .hide_label(),
                );
            }};
        }
        macro_rules! html_ratio {
            ($ui:ident, $member:ident, $min:expr, $max:expr) => {{
                // 与板旋转滑块同构：在 32px 字段行里套一条居中的细槽。
                let slot = $ui.max_rect();
                let slider_rect = Rect::from_center_size(
                    slot.center(),
                    Vec2::new(slot.width(), SLIDER_ROW_HEIGHT),
                );
                let mut slider_ui = $ui.new_child(
                    UiBuilder::new()
                        .max_rect(slider_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                // elegance Slider 悬停设 Grab，Windows 映射为四向十字；水平滑条用左右箭头。
                slider_ui
                    .add(
                        elegance::Slider::new(&mut self.settings.$member, ($min)..=($max))
                            .desired_width(slot.width())
                            .step(1.0)
                            .suffix("%"),
                    )
                    .on_hover_and_drag_cursor(CursorIcon::ResizeHorizontal);
            }};
        }

        elegance::Card::new()
            .heading(heading.to_owned())
            .show(ui, |ui| {
                // Card 背景按内容收缩；强制占满当前列，与 HTML 参数页/设置页平铺一致。
                ui.take_available_width();
                // 统一行高：horizontal 的初始高度取 interact_size.y，避免各行
                // 被不同控件（Select/Switch/文本框）撑成不同高度。
                ui.spacing_mut().interact_size.y = FIELD_ROW_HEIGHT;
                if running {
                    ui.disable();
                }
                for field in fields.filter(|field| match tree_kind {
                    HtmlTreeKind::Layers => !field.is_layer_tree_field(),
                    HtmlTreeKind::ComponentText => !field.is_component_text_field(),
                    HtmlTreeKind::None => true,
                }) {
                    ui.horizontal(|ui| {
                        ui.take_available_width();
                        // 字段标签降为常规字重，让 16px 卡片标题成为唯一加粗层级。
                        left_sized(
                            ui,
                            Vec2::new(FIELD_LABEL_WIDTH, FIELD_ROW_HEIGHT),
                            egui::Label::new(egui::RichText::new(field.label())).truncate(),
                        );
                        ui.add_space(SPACE_2);
                        let row_height = FIELD_ROW_HEIGHT;
                        // 恢复按钮紧贴控件右侧，只有显示它的行才预留自身宽度 + 间距。
                        // 控件统一受 FIELD_CONTROL_MAX_WIDTH 上限，主题色行例外。
                        let reset_reserve = if field.shows_reset() {
                            FIELD_RESET_BUTTON_WIDTH + SPACE_2
                        } else {
                            0.0
                        };
                        let control_width =
                            field_control_width(field, ui.available_width(), reset_reserve);
                        ui.allocate_ui_with_layout(
                            Vec2::new(control_width, row_height),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.take_available_width();
                                match field {
                                    GuiField::Theme => {
                                        inline_select(
                                            ui,
                                            field.key(),
                                            &mut self.settings.theme,
                                            ThemeChoice::ALL.map(|c| (c, c.label())),
                                        );
                                    }
                                    GuiField::Locale => {
                                        let mut selected = self.settings.locale;
                                        inline_select(
                                            ui,
                                            field.key(),
                                            &mut selected,
                                            LocaleChoice::ALL.map(|c| (c, c.label())),
                                        );
                                        if selected != self.settings.locale {
                                            self.settings.locale = selected;
                                            crate::i18n::set_locale(&selected.locale());
                                            ui.ctx().request_repaint();
                                        }
                                    }
                                    GuiField::Accent => {
                                        // 首位是「自定义」：色块 + 色值触发取色器；
                                        // 后面是预设色块，点击即把颜色写到这里。
                                        let mut edited = self.settings.accent.color();
                                        crate::color_picker::portrait_color_picker(
                                            ui,
                                            "gui-accent",
                                            &mut edited,
                                        );
                                        if edited != self.settings.accent.color() {
                                            self.settings.accent = AccentChoice::Custom(edited);
                                        }
                                        ui.add_space(SPACE_2);
                                        for (index, choice) in
                                            AccentChoice::ALL.into_iter().enumerate()
                                        {
                                            let id = format!("gui-accent-{index}");
                                            if color_swatch(
                                                ui,
                                                &id,
                                                choice.color(),
                                                self.settings.accent == choice,
                                                &choice.label(),
                                            ) {
                                                self.settings.accent = choice;
                                            }
                                            if index + 1 < AccentChoice::ALL.len() {
                                                ui.add_space(SPACE_1);
                                            }
                                        }
                                    }
                                    GuiField::Unit => {
                                        // 行内 Select 统一走 helper：按最宽选项自适应、
                                        // 有统一最小宽度，并锁 Medium 档行高。
                                        inline_select(
                                            ui,
                                            field.key(),
                                            &mut self.settings.unit,
                                            OutputUnit::ALL.map(|u| (u, unit_label(u))),
                                        );
                                    }
                                    GuiField::TemplateDir => {
                                        let shown = self
                                            .settings
                                            .template_dir
                                            .as_ref()
                                            .map(|path| path.to_string_lossy().into_owned())
                                            .unwrap_or_else(|| tr("common.builtin_template"));
                                        let path_width =
                                            (control_width - FIELD_PATH_BUTTON_SLOT).max(64.0);
                                        left_sized(
                                            ui,
                                            Vec2::new(path_width, row_height),
                                            egui::Label::new(shown).truncate(),
                                        );
                                        let dir_button = ui.add(
                                            Button::icon(icon::PICK_FILES, tr("common.select_dir"))
                                                .size(ButtonSize::Small)
                                                .outline(),
                                        );
                                        outline_press_feedback(
                                            ui,
                                            &dir_button,
                                            self.settings.accent,
                                        );
                                        if dir_button.clicked() {
                                            if let Some(dir) = self.file_dialog().pick_folder() {
                                                self.settings.template_dir = Some(dir);
                                            }
                                        }
                                    }
                                    GuiField::OutputDir => {
                                        // None 就是「自动」：输出到输入同目录；恢复默认按钮负责回到该档。
                                        let shown = self
                                            .settings
                                            .output_dir
                                            .as_ref()
                                            .map(|path| path.to_string_lossy().into_owned())
                                            .unwrap_or_else(|| tr("common.auto_output_dir"));
                                        let path_width =
                                            (control_width - FIELD_PATH_BUTTON_SLOT).max(64.0);
                                        left_sized(
                                            ui,
                                            Vec2::new(path_width, row_height),
                                            egui::Label::new(shown).truncate(),
                                        );
                                        let dir_button = ui.add(
                                            Button::icon(icon::PICK_FILES, tr("common.select_dir"))
                                                .size(ButtonSize::Small)
                                                .outline(),
                                        );
                                        outline_press_feedback(
                                            ui,
                                            &dir_button,
                                            self.settings.accent,
                                        );
                                        if dir_button.clicked() {
                                            if let Some(dir) = self.file_dialog().pick_folder() {
                                                self.settings.output_dir = Some(dir);
                                            }
                                        }
                                    }
                                    GuiField::MaxWorkers => {
                                        // 存储键沿用 max_workers，避免旧配置丢失；文案与控件改为并发数下拉。
                                        let mut selected = self.settings.max_workers.clamp(1, 2);
                                        inline_select(
                                            ui,
                                            field.key(),
                                            &mut selected,
                                            [(1usize, "1"), (2usize, "2")],
                                        );
                                        self.settings.max_workers = selected.clamp(1, 2);
                                    }
                                    GuiField::HtmlTheme => {
                                        inline_select(
                                            ui,
                                            field.key(),
                                            &mut self.settings.html_theme,
                                            HtmlTheme::ALL.map(|c| (c, c.label())),
                                        );
                                    }
                                    GuiField::HtmlLanguage => {
                                        inline_select(
                                            ui,
                                            field.key(),
                                            &mut self.settings.html_language,
                                            HtmlLanguage::ALL.map(|c| (c, c.label())),
                                        );
                                    }
                                    GuiField::HtmlShowPads => {
                                        ui.add(
                                            elegance::Switch::new(
                                                &mut self.settings.show_pads,
                                                tr("common.enable"),
                                            )
                                            .hide_label(),
                                        );
                                    }
                                    GuiField::HtmlShowFabrication => {
                                        ui.add(
                                            elegance::Switch::new(
                                                &mut self.settings.show_fabrication,
                                                tr("common.enable"),
                                            )
                                            .hide_label(),
                                        );
                                    }
                                    GuiField::HtmlShowSilkscreen => {
                                        ui.add(
                                            elegance::Switch::new(
                                                &mut self.settings.show_silkscreen,
                                                tr("common.enable"),
                                            )
                                            .hide_label(),
                                        );
                                    }
                                    GuiField::HtmlHighlightPin1 => {
                                        inline_select(
                                            ui,
                                            field.key(),
                                            &mut self.settings.highlight_pin1,
                                            Pin1Highlight::ALL.map(|c| (c, c.label())),
                                        );
                                    }
                                    GuiField::HtmlRedrawOnDrag => {
                                        ui.add(
                                            elegance::Switch::new(
                                                &mut self.settings.redraw_on_drag,
                                                tr("common.enable"),
                                            )
                                            .hide_label(),
                                        );
                                    }
                                    GuiField::HtmlBoardRotation => {
                                        // elegance Slider 内部用 vertical 布局，本体按顶部对齐；
                                        // 在 32px 字段行里再套一个 15px 中线条形槽，避免滑块贴顶。
                                        let slot = ui.max_rect();
                                        let slider_rect = Rect::from_center_size(
                                            slot.center(),
                                            Vec2::new(slot.width(), SLIDER_ROW_HEIGHT),
                                        );
                                        let mut slider_ui = ui.new_child(
                                            UiBuilder::new()
                                                .max_rect(slider_rect)
                                                .layout(Layout::left_to_right(Align::Center)),
                                        );
                                        slider_ui
                                            .add(
                                                elegance::Slider::new(
                                                    &mut self.settings.board_rotation,
                                                    -BOARD_ROTATION_MAX_DEG
                                                        ..=BOARD_ROTATION_MAX_DEG,
                                                )
                                                .desired_width(slot.width())
                                                .step(BOARD_ROTATION_STEP_DEG as f64)
                                                .suffix("°"),
                                            )
                                            .on_hover_and_drag_cursor(CursorIcon::ResizeHorizontal);
                                    }
                                    GuiField::HtmlOffsetBackRotation => {
                                        ui.add(
                                            elegance::Switch::new(
                                                &mut self.settings.offset_back_rotation,
                                                tr("common.enable"),
                                            )
                                            .hide_label(),
                                        );
                                    }
                                    GuiField::HtmlCheckboxes => {
                                        ui.add(
                                            elegance::TextInput::new(&mut checkboxes_draft)
                                                .desired_width(control_width - FIELD_APPLY_SLOT),
                                        );
                                        let apply_button = ui.add(
                                            Button::new(tr("common.apply"))
                                                .size(ButtonSize::Small)
                                                .outline(),
                                        );
                                        outline_press_feedback(
                                            ui,
                                            &apply_button,
                                            self.settings.accent,
                                        );
                                        if apply_button.clicked() {
                                            self.settings.checkboxes =
                                                parse_list(&checkboxes_draft);
                                        }
                                    }
                                    GuiField::HtmlMarkWhenChecked => {
                                        ui.add(
                                            elegance::TextInput::new(
                                                &mut self.settings.mark_when_checked,
                                            )
                                            .desired_width(control_width),
                                        );
                                    }
                                    GuiField::HtmlBomView => {
                                        // 对齐 HTML 顶栏：视图组成与排布方向是两个独立选择。
                                        let mut mode = self.settings.bom_view.view_mode();
                                        inline_select(
                                            ui,
                                            "html-bom-view-mode",
                                            &mut mode,
                                            BomViewMode::ALL.map(|c| (c, c.label())),
                                        );
                                        if mode != self.settings.bom_view.view_mode() {
                                            self.set_bom_view_mode(mode);
                                        }
                                        ui.add_space(SPACE_2);
                                        let mut dir = self.settings.canvas_dir;
                                        ui.scope(|ui| {
                                            // 仅 BOM 时无画布可排，方向组与 HTML 一样禁用。
                                            if mode == BomViewMode::BomOnly {
                                                ui.disable();
                                            }
                                            inline_select(
                                                ui,
                                                "html-bom-view-dir",
                                                &mut dir,
                                                CanvasDir::ALL.map(|c| (c, c.label())),
                                            );
                                        });
                                        if dir != self.settings.canvas_dir {
                                            self.set_canvas_dir(dir);
                                        }
                                    }
                                    GuiField::HtmlLayerView => {
                                        inline_select(
                                            ui,
                                            field.key(),
                                            &mut self.settings.layer_view,
                                            LayerView::ALL.map(|c| (c, c.label())),
                                        );
                                    }
                                    GuiField::HtmlFields => {
                                        ui.add(
                                            elegance::TextInput::new(&mut fields_draft)
                                                .desired_width(control_width - FIELD_APPLY_SLOT),
                                        );
                                        let apply_button = ui.add(
                                            Button::new(tr("common.apply"))
                                                .size(ButtonSize::Small)
                                                .outline(),
                                        );
                                        outline_press_feedback(
                                            ui,
                                            &apply_button,
                                            self.settings.accent,
                                        );
                                        if apply_button.clicked() {
                                            self.settings.fields = parse_list(&fields_draft);
                                        }
                                    }
                                    GuiField::HtmlFabricationTextVisible => {
                                        html_switch!(ui, fabrication_text_visible)
                                    }
                                    GuiField::HtmlFabricationEdgeVisible => {
                                        html_switch!(ui, fabrication_edge_visible)
                                    }
                                    GuiField::HtmlFabricationGraphicsVisible => {
                                        html_switch!(ui, fabrication_graphics_visible)
                                    }
                                    GuiField::HtmlSilkTextVisible => {
                                        html_switch!(ui, silk_text_visible)
                                    }
                                    GuiField::HtmlSilkGraphicsVisible => {
                                        html_switch!(ui, silk_graphics_visible)
                                    }
                                    GuiField::HtmlReferencesVisible => {
                                        html_switch!(ui, references_visible)
                                    }
                                    GuiField::HtmlValuesVisible => html_switch!(ui, values_visible),
                                    GuiField::HtmlPadNumbersVisible => {
                                        html_switch!(ui, pad_numbers_visible)
                                    }
                                    GuiField::HtmlTextStroke => html_switch!(ui, text_stroke),
                                    GuiField::HtmlLabelRatioRef => {
                                        html_ratio!(ui, label_ratio_ref_pct, 5, 80)
                                    }
                                    GuiField::HtmlLabelRatioValue => {
                                        html_ratio!(ui, label_ratio_value_pct, 5, 80)
                                    }
                                    GuiField::HtmlLabelRatioPad => {
                                        html_ratio!(ui, label_ratio_pad_pct, 5, 80)
                                    }
                                    GuiField::HtmlTracksVisible => html_switch!(ui, tracks_visible),
                                    GuiField::HtmlZonesVisible => html_switch!(ui, zones_visible),
                                    GuiField::HtmlDnpOutline => html_switch!(ui, dnp_outline),
                                    GuiField::HtmlBomMode => {
                                        inline_select(
                                            ui,
                                            field.key(),
                                            &mut self.settings.bom_mode,
                                            BomMode::ALL.map(|c| (c, c.label())),
                                        );
                                    }
                                    GuiField::HtmlBomSplitRatio => {
                                        html_ratio!(ui, bom_split_ratio_pct, 10, 90)
                                    }
                                    GuiField::HtmlCanvasSplitRatio => {
                                        html_ratio!(ui, canvas_split_ratio_pct, 10, 90)
                                    }
                                    GuiField::HtmlHighlightRowOnClick => {
                                        html_switch!(ui, highlight_row_on_click)
                                    }
                                    GuiField::HtmlAutoLocateOnRowClick => {
                                        html_switch!(ui, auto_locate_on_row_click)
                                    }
                                    GuiField::HtmlGroupSelectsFiltered => {
                                        html_switch!(ui, group_selects_filtered)
                                    }
                                    GuiField::HtmlExactRefMode => html_switch!(ui, exact_ref_mode),
                                }
                            },
                        );
                        // 恢复按钮紧贴控件右侧（控件 + SPACE_2 + 按钮），
                        // 且只在 shows_reset() 的字段出现；不显示的字段不再预留行尾槽。
                        if field.shows_reset() {
                            ui.add_space(SPACE_2);
                            let reset_button = ui.add(
                                Button::icon(icon::REFRESH, tr("common.reset_default"))
                                    .size(ButtonSize::Small)
                                    .outline(),
                            );
                            outline_press_feedback(ui, &reset_button, self.settings.accent);
                            if reset_button.clicked() {
                                self.settings.reset_field(field);
                                match field {
                                    GuiField::HtmlFields => {
                                        fields_draft = format_list(&self.settings.fields)
                                    }
                                    GuiField::HtmlCheckboxes => {
                                        checkboxes_draft = format_list(&self.settings.checkboxes);
                                    }
                                    _ => {}
                                }
                            }
                        }
                    });
                }
                match tree_kind {
                    HtmlTreeKind::Layers => {
                        ui.add_space(SPACE_1);
                        self.render_layer_tree(ui);
                    }
                    HtmlTreeKind::ComponentText => {
                        ui.add_space(SPACE_1);
                        self.render_component_text(ui);
                    }
                    HtmlTreeKind::None => {}
                }
            });
        self.fields_draft = fields_draft;
        self.checkboxes_draft = checkboxes_draft;
    }

    /// 「图层与颜色」分组的三棵树：基础层 / 装配层 / 丝印层。
    /// 三棵树默认收起；焊盘与走线、铜皮、DNP 外框同属基础层。
    fn render_layer_tree(&mut self, ui: &mut Ui) {
        egui::CollapsingHeader::new(tr("settings.tree.basic"))
            .id_salt("html-layer-basic")
            .default_open(false)
            .show(ui, |ui| {
                self.layer_switch_ui(GuiField::HtmlShowPads, ui, 1);
                self.layer_switch_ui(GuiField::HtmlTracksVisible, ui, 1);
                self.layer_switch_ui(GuiField::HtmlZonesVisible, ui, 1);
                self.layer_switch_ui(GuiField::HtmlDnpOutline, ui, 1);
            });

        self.master_layer_tree_ui(
            ui,
            "html-layer-fabrication",
            tr("settings.tree.fabrication"),
            GuiField::HtmlShowFabrication,
            |app, ui| {
                app.layer_switch_ui(GuiField::HtmlFabricationTextVisible, ui, 0);
                app.layer_switch_ui(GuiField::HtmlFabricationEdgeVisible, ui, 0);
                app.layer_switch_ui(GuiField::HtmlFabricationGraphicsVisible, ui, 0);
            },
        );

        self.master_layer_tree_ui(
            ui,
            "html-layer-silkscreen",
            tr("settings.tree.silkscreen"),
            GuiField::HtmlShowSilkscreen,
            |app, ui| {
                app.layer_switch_ui(GuiField::HtmlSilkTextVisible, ui, 0);
                app.layer_switch_ui(GuiField::HtmlSilkGraphicsVisible, ui, 0);
            },
        );
    }

    /// 装配层 / 丝印层：总开关放在父节点标题行，与 HTML 设置侧栏一致。
    /// 子项只保留各自的分项开关；折叠状态由 egui 持久化。
    fn master_layer_tree_ui(
        &mut self,
        ui: &mut Ui,
        id_salt: &str,
        label: String,
        master: GuiField,
        children: impl FnOnce(&mut Self, &mut Ui),
    ) {
        let id = ui.make_persistent_id(id_salt);
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
            .show_header(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.take_available_width();
                    let label_width = (FIELD_LABEL_WIDTH - ui.spacing().indent).max(80.0);
                    left_sized(
                        ui,
                        Vec2::new(label_width, FIELD_ROW_HEIGHT),
                        egui::Label::new(label).truncate(),
                    );
                    ui.add_space(SPACE_2);
                    let control_width = ui.available_width().clamp(80.0, FIELD_CONTROL_MAX_WIDTH);
                    ui.allocate_ui_with_layout(
                        Vec2::new(control_width, FIELD_ROW_HEIGHT),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.take_available_width();
                            let target = self.bool_field_mut(master);
                            ui.add(elegance::Switch::new(target, tr("common.enable")).hide_label());
                        },
                    );
                });
            })
            .body(|ui| children(self, ui));
    }

    /// 「元件文字」分组：位号 / 规格 / 引脚 / 文字描边四行，不套折叠树。
    fn render_component_text(&mut self, ui: &mut Ui) {
        self.text_label_row_ui(
            GuiField::HtmlReferencesVisible,
            GuiField::HtmlLabelRatioRef,
            ui,
        );
        self.text_label_row_ui(
            GuiField::HtmlValuesVisible,
            GuiField::HtmlLabelRatioValue,
            ui,
        );
        self.text_label_row_ui(
            GuiField::HtmlPadNumbersVisible,
            GuiField::HtmlLabelRatioPad,
            ui,
        );
        self.layer_switch_ui(GuiField::HtmlTextStroke, ui, 0);
    }

    /// 位号 / 规格 / 引脚行：左侧字段标签，右侧「比例 → 显隐 → 恢复默认」。
    /// 三个控件各占独立宽度，避免滑块与开关重叠。
    fn text_label_row_ui(&mut self, toggle: GuiField, ratio: GuiField, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.take_available_width();
            left_sized(
                ui,
                Vec2::new(FIELD_LABEL_WIDTH, FIELD_ROW_HEIGHT),
                egui::Label::new(toggle.label()).truncate(),
            );
            ui.add_space(SPACE_2);
            let reset_reserve = if ratio.shows_reset() {
                FIELD_RESET_BUTTON_WIDTH + SPACE_2
            } else {
                0.0
            };
            let control_width =
                (ui.available_width() - reset_reserve).clamp(120.0, FIELD_CONTROL_MAX_WIDTH);
            let switch_width = (FIELD_APPLY_SLOT - SPACE_2).min(control_width * 0.3);
            let slider_width = control_width - switch_width - SPACE_2;

            ui.allocate_ui_with_layout(
                Vec2::new(slider_width, FIELD_ROW_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.take_available_width();
                    self.label_ratio_slider_ui(ratio, slider_width, ui);
                },
            );
            ui.add_space(SPACE_2);
            ui.allocate_ui_with_layout(
                Vec2::new(switch_width, FIELD_ROW_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    let target = self.bool_field_mut(toggle);
                    ui.add(elegance::Switch::new(target, tr("common.enable")).hide_label());
                },
            );
            if ratio.shows_reset() {
                ui.add_space(SPACE_2);
                let reset_button = ui.add(
                    Button::icon(icon::REFRESH, tr("common.reset_default"))
                        .size(ButtonSize::Small)
                        .outline(),
                );
                outline_press_feedback(ui, &reset_button, self.settings.accent);
                if reset_button.clicked() {
                    self.settings.reset_field(ratio);
                }
            }
        });
    }

    /// 三个比例字段共用的紧凑滑块：宽度由调用方显式分配，不与相邻控件叠加。
    fn label_ratio_slider_ui(&mut self, field: GuiField, width: f32, ui: &mut Ui) {
        let (target, min, max) = match field {
            GuiField::HtmlLabelRatioRef => (&mut self.settings.label_ratio_ref_pct, 5, 80),
            GuiField::HtmlLabelRatioValue => (&mut self.settings.label_ratio_value_pct, 5, 80),
            GuiField::HtmlLabelRatioPad => (&mut self.settings.label_ratio_pad_pct, 5, 80),
            _ => unreachable!("non-ratio field in component text group: {field:?}"),
        };
        let center = ui.max_rect().center();
        let slider_rect = Rect::from_center_size(center, Vec2::new(width, SLIDER_ROW_HEIGHT));
        let mut slider_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(slider_rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        slider_ui
            .add(
                elegance::Slider::new(target, min..=max)
                    .desired_width(width)
                    .step(1.0)
                    .suffix("%"),
            )
            .on_hover_and_drag_cursor(CursorIcon::ResizeHorizontal);
    }

    /// 树节点中的单一开关行：缩进 + 字段标签 + Switch，无恢复按钮。
    fn layer_switch_ui(&mut self, field: GuiField, ui: &mut Ui, depth: usize) {
        ui.horizontal(|ui| {
            ui.take_available_width();
            let indent = SPACE_2 * depth as f32;
            ui.add_space(indent);
            left_sized(
                ui,
                Vec2::new(FIELD_LABEL_WIDTH - indent, FIELD_ROW_HEIGHT),
                egui::Label::new(field.label()).truncate(),
            );
            ui.add_space(SPACE_2);
            let control_width = ui.available_width().clamp(80.0, FIELD_CONTROL_MAX_WIDTH);
            ui.allocate_ui_with_layout(
                Vec2::new(control_width, FIELD_ROW_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.take_available_width();
                    let target = self.bool_field_mut(field);
                    ui.add(elegance::Switch::new(target, tr("common.enable")).hide_label());
                },
            );
        });
    }

    fn bool_field_mut(&mut self, field: GuiField) -> &mut bool {
        match field {
            GuiField::HtmlShowPads => &mut self.settings.show_pads,
            GuiField::HtmlShowFabrication => &mut self.settings.show_fabrication,
            GuiField::HtmlFabricationTextVisible => &mut self.settings.fabrication_text_visible,
            GuiField::HtmlFabricationEdgeVisible => &mut self.settings.fabrication_edge_visible,
            GuiField::HtmlFabricationGraphicsVisible => {
                &mut self.settings.fabrication_graphics_visible
            }
            GuiField::HtmlShowSilkscreen => &mut self.settings.show_silkscreen,
            GuiField::HtmlSilkTextVisible => &mut self.settings.silk_text_visible,
            GuiField::HtmlSilkGraphicsVisible => &mut self.settings.silk_graphics_visible,
            GuiField::HtmlReferencesVisible => &mut self.settings.references_visible,
            GuiField::HtmlValuesVisible => &mut self.settings.values_visible,
            GuiField::HtmlPadNumbersVisible => &mut self.settings.pad_numbers_visible,
            GuiField::HtmlTextStroke => &mut self.settings.text_stroke,
            GuiField::HtmlTracksVisible => &mut self.settings.tracks_visible,
            GuiField::HtmlZonesVisible => &mut self.settings.zones_visible,
            GuiField::HtmlDnpOutline => &mut self.settings.dnp_outline,
            GuiField::HtmlHighlightRowOnClick => &mut self.settings.highlight_row_on_click,
            _ => unreachable!("non-layer field in layer tree: {field:?}"),
        }
    }

    pub fn clear_queue(&mut self) {
        if self.is_running() {
            return;
        }
        self.inputs.clear();
        self.infos.clear();
        self.jobs.clear();
    }

    /// 移除单行：输入、探测缓存与终态任务都要清掉，否则行会从 jobs 复活。
    fn drop_input(&mut self, path: &Path) {
        self.inputs.retain(|input| input != path);
        self.infos.remove(path);
        self.jobs.retain(|_, job| job.input != path);
    }

    /// 每一行对应一个输入：文件名、状态、阶段进度与结果操作都在同一行。
    pub fn queue_ui(&mut self, ui: &mut Ui) {
        let rows = self.queue_inputs();
        let palette = current(ui.ctx(), self.settings.accent).palette;
        if rows.is_empty() {
            empty_state_ui(
                ui,
                &palette,
                icon::PICK_FILES,
                &tr("common.empty_files_title"),
                &tr("common.empty_files_sub"),
                true,
            );
            return;
        }
        let mut remove = None;
        let mut open_html = None;
        let mut open_dir = None;

        egui::ScrollArea::vertical()
            .id_salt(QUEUE_SCROLL_ID)
            .max_height(260.0)
            .show(ui, |ui| {
                // 与设置/HTML 参数页共用统一行高，避免队列行明显矮一截。
                ui.spacing_mut().interact_size.y = FIELD_ROW_HEIGHT;
                // 表头行：给「类型/版本/单位」这些元信息列命名，12px 弱化字。
                // 列宽与数据行共用同一批常量，保证表头与内容严格对齐。
                ui.horizontal(|ui| {
                    ui.take_available_width();
                    let head = |ui: &mut Ui, text: String, width: f32| {
                        left_sized(
                            ui,
                            Vec2::new(width, FIELD_ROW_HEIGHT),
                            egui::Label::new(
                                RichText::new(text)
                                    .size(FONT_SMALL)
                                    .color(palette.text_faint),
                            ),
                        );
                    };
                    head(ui, tr("common.col_file"), FIELD_LABEL_WIDTH);
                    ui.add_space(SPACE_2);
                    head(ui, tr("common.col_type"), META_TYPE_WIDTH);
                    head(ui, tr("common.col_version"), META_VERSION_WIDTH);
                    head(ui, tr("common.col_unit"), META_UNIT_WIDTH);
                    head(ui, tr("common.col_status"), 72.0);
                    head(ui, tr("common.col_progress"), QUEUE_ACTION_SLOT);
                });
                for path in &rows {
                    let job = self.job_for(path);
                    ui.horizontal(|ui| {
                        ui.take_available_width();
                        let name = path
                            .file_name()
                            .map(|value| value.to_string_lossy().into_owned())
                            .unwrap_or_else(|| path.to_string_lossy().into_owned());
                        let row_height = FIELD_ROW_HEIGHT;
                        left_sized(
                            ui,
                            Vec2::new(FIELD_LABEL_WIDTH, row_height),
                            egui::Label::new(RichText::new(name).strong()).truncate(),
                        );
                        let meta = self.infos.get(path);
                        let format_label = match meta {
                            Some(value) if value.format != BoardFormat::Unknown => {
                                value.format.as_str()
                            }
                            _ => "unknown",
                        };
                        let columns = [
                            (format_label, META_TYPE_WIDTH),
                            (
                                meta.map(BrdInspection::version_label).unwrap_or("unknown"),
                                META_VERSION_WIDTH,
                            ),
                            (
                                meta.map(BrdInspection::unit_label).unwrap_or("unknown"),
                                META_UNIT_WIDTH,
                            ),
                        ];
                        for (index, (text, width)) in columns.into_iter().enumerate() {
                            // 已识别格式但未校准版本的板卡：版本列用主题错误色标出，
                            // 悬停仍显示 inspect 给出的原因。
                            let rich = if index == 1 && meta.is_some_and(|v| !v.supported) {
                                RichText::new(text).color(ui.visuals().error_fg_color)
                            } else {
                                meta_text(text)
                            };
                            let cell = left_sized(
                                ui,
                                Vec2::new(width, row_height),
                                egui::Label::new(rich).truncate(),
                            );
                            if let Some(note) = meta.and_then(|value| value.note.as_deref()) {
                                cell.on_hover_text(note);
                            }
                        }
                        if let Some(job) = job {
                            let badge =
                                ui.add(Badge::new(state_label(&job.state), badge_tone(&job.state)));
                            if let JobState::Failed { message } = &job.state {
                                badge.on_hover_text(message);
                            }
                            let text = match &job.state {
                                JobState::Queued => tr("common.queued"),
                                JobState::Running { .. } => job
                                    .stage
                                    .map(|stage| stage_label(stage.as_str()))
                                    .unwrap_or_else(|| tr("common.running")),
                                JobState::Succeeded { elapsed, .. } => {
                                    t!("app.done_elapsed", elapsed = format_elapsed(*elapsed))
                                        .to_string()
                                }
                                JobState::Failed { .. } => tr("common.failed"),
                                JobState::Cancelled { stage } => {
                                    let stage_text = stage_label(*stage);
                                    t!("app.cancelled_short", stage = stage_text).to_string()
                                }
                            };
                            let bar_width =
                                (ui.available_width() - QUEUE_ACTION_SLOT - SPACE_2).max(80.0);
                            ui.add(
                                ProgressBar::new(job_fraction(job))
                                    .desired_width(bar_width)
                                    .color(if matches!(job.state, JobState::Failed { .. }) {
                                        palette.danger
                                    } else {
                                        palette.primary
                                    })
                                    .text(text),
                            );
                            if let JobState::Succeeded { output, .. } = &job.state {
                                let html = ui.add(
                                    Button::icon(icon::OPEN_HTML, tr("common.open_html"))
                                        .size(ButtonSize::Small)
                                        .outline(),
                                );
                                outline_press_feedback(ui, &html, self.settings.accent);
                                if html.clicked() {
                                    open_html = Some(output.clone());
                                }
                                let folder = ui.add(
                                    Button::icon(icon::PICK_FILES, tr("common.open_dir"))
                                        .size(ButtonSize::Small)
                                        .outline(),
                                );
                                outline_press_feedback(ui, &folder, self.settings.accent);
                                if folder.clicked() {
                                    open_dir = Some(output.clone());
                                }
                            }
                            // 终态行同样可以移除；运行中禁用，避免移除后任务消息无处落地。
                            if !self.is_running() {
                                let remove_button = ui.add(
                                    Button::icon(icon::CLEAR, tr("common.remove"))
                                        .size(ButtonSize::Small)
                                        .outline(),
                                );
                                outline_press_feedback(ui, &remove_button, self.settings.accent);
                                if remove_button.clicked() {
                                    remove = Some(path.clone());
                                }
                            }
                        } else {
                            ui.add(Badge::new(tr("common.not_started"), BadgeTone::Neutral));
                            let bar_width =
                                (ui.available_width() - QUEUE_REMOVE_SLOT - SPACE_2).max(80.0);
                            ui.add(ProgressBar::new(0.0).desired_width(bar_width).text("—"));
                            if !self.is_running() {
                                let remove_button = ui.add(
                                    Button::icon(icon::CLEAR, tr("common.remove"))
                                        .size(ButtonSize::Small)
                                        .outline(),
                                );
                                outline_press_feedback(ui, &remove_button, self.settings.accent);
                                if remove_button.clicked() {
                                    remove = Some(path.clone());
                                }
                            }
                        }
                    });
                }
            });
        if let Some(path) = remove {
            self.drop_input(&path);
        }
        if let Some(path) = open_html {
            self.open_path(&path);
        }
        if let Some(path) = open_dir {
            let dir = path.parent().unwrap_or(Path::new("."));
            self.open_path(dir);
        }
    }

    fn queue_inputs(&self) -> Vec<PathBuf> {
        let mut rows = self.inputs.clone();
        for job in self.jobs.values() {
            if !rows.contains(&job.input) {
                rows.push(job.input.clone());
            }
        }
        rows
    }

    fn job_for(&self, path: &Path) -> Option<&JobView> {
        // 同一路径重跑后会有新旧两条记录；显示最新 ID 的任务状态。
        self.jobs
            .iter()
            .filter(|(_, job)| job.input.as_path() == path)
            .max_by_key(|(id, _)| **id)
            .map(|(_, job)| job)
    }

    /// 首页「任务与日志」卡片内的日志列表。
    pub fn logs_ui(&mut self, ui: &mut Ui) {
        // 嵌套 ScrollArea 的内容高度不会撑开父 Card；先给整块留出下限。
        ui.set_min_height(LOG_MIN_HEIGHT + FIELD_ROW_HEIGHT + SPACE_2);
        let palette = current(ui.ctx(), self.settings.accent).palette;
        let mut selected = if self.log_filter == LogFilter::All {
            0
        } else {
            1
        };
        let mut copy_all = false;
        ui.horizontal(|ui| {
            segmented(
                ui,
                &mut selected,
                [tr("common.filter_all"), tr("common.filter_warnings_errors")],
                Vec2::new(SEGMENT_CONTROL_WIDTH, FIELD_ROW_HEIGHT),
            );
            ui.add_space(SPACE_2);
            // egui 的文本选择局限在单个 Label：滚动会销毁旧行并清掉选择。
            // 提供整段复制入口，避开“只能复制当前可见部分”的限制。
            // Button::icon 已把 label 作为唯一 tooltip；再挂 on_hover_text 会叠两个提示。
            let copy_button = ui.add(
                Button::icon(icon::COPY_PATH, tr("common.copy_all_logs"))
                    .size(ButtonSize::Small)
                    .outline(),
            );
            outline_press_feedback(ui, &copy_button, self.settings.accent);
            copy_all = copy_button.clicked();
        });
        self.log_filter = if selected == 0 {
            LogFilter::All
        } else {
            LogFilter::WarningsAndErrors
        };
        if copy_all {
            let all = self
                .logs
                .iter()
                .map(|record| record.display_line())
                .collect::<Vec<_>>()
                .join("\n");
            ui.ctx().copy_text(all);
        }
        ui.add_space(SPACE_2);

        let filter = self.log_filter;
        let visible: Vec<&LogRecord> = self
            .logs
            .iter()
            .rev()
            .filter(|record| filter.accepts(record))
            .take(LOG_RENDER_LIMIT)
            .collect();
        let shown = visible.len();
        // 空日志也保留可见框：切换过滤条件时高度不再从 0 跳到满格。
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), LOG_MIN_HEIGHT),
            Layout::top_down(Align::LEFT),
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(LOGS_SCROLL_ID)
                    .min_scrolled_height(LOG_MIN_HEIGHT)
                    .max_height(LOG_MAX_HEIGHT)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        if visible.is_empty() {
                            empty_state_ui(
                                ui,
                                &palette,
                                icon::INFO,
                                &tr("common.empty_logs_title"),
                                &tr("common.empty_logs_sub"),
                                false,
                            );
                        }
                        for record in visible.into_iter().rev() {
                            let (glyph, color) = match record.level {
                                Level::Error => (icon::DANGER, palette.danger),
                                Level::Warn => (icon::WARNING, palette.warning),
                                _ => (icon::INFO, palette.text_muted),
                            };
                            // 单元式自闭合导轨：图标固定在左列，2px 语义色竖条从图标底部
                            // 贯穿到正文末行（随折行自动延长），每条记录自带导轨互不影响。
                            ui.horizontal(|ui| {
                                let rail = ui
                                    .allocate_exact_size(
                                        Vec2::new(LOG_RAIL_WIDTH, FONT_BODY),
                                        Sense::hover(),
                                    )
                                    .0;
                                ui.painter().text(
                                    rail.center(),
                                    egui::Align2::CENTER_CENTER,
                                    glyph.to_string(),
                                    egui::FontId::monospace(FONT_MONO),
                                    color,
                                );
                                let mut content_bottom = rail.bottom();
                                ui.vertical(|ui| {
                                    ui.add(egui::Label::new(
                                        RichText::new(record.display_prefix().trim_end())
                                            .monospace()
                                            .size(FONT_MONO)
                                            .color(palette.text_faint),
                                    ));
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(record.display_body())
                                                .size(FONT_BODY)
                                                .color(palette.text),
                                        )
                                        .wrap(),
                                    );
                                    content_bottom = ui.cursor().min.y;
                                });
                                ui.painter().line_segment(
                                    log_rail_segment(rail, content_bottom),
                                    Stroke::new(2.0, color),
                                );
                            });
                            ui.add_space(SPACE_1);
                        }
                    });
            },
        );
        if self.logs.len() > shown {
            ui.label(
                RichText::new(
                    t!(
                        "common.logs_truncated",
                        shown = shown,
                        total = self.logs.len()
                    )
                    .to_string(),
                )
                .weak()
                .small(),
            );
        }
    }

    fn modals(&mut self, ctx: &Context) {
        if self.close_confirm {
            let mut open = true;
            let mut proceed = false;
            let mut stay = false;
            Modal::new("close-confirm", &mut open)
                .heading(tr("app.close_confirm_heading"))
                .header_icon(icon::WARNING.to_string())
                .header_accent(Accent::Amber)
                .alert(true)
                .close_on_backdrop(false)
                .footer(|ui| {
                    if ui
                        .add(Button::new(tr("app.close_confirm_heading")).accent(Accent::Red))
                        .clicked()
                    {
                        proceed = true;
                    }
                    if ui.add(Button::new(tr("app.continue_running"))).clicked() {
                        stay = true;
                    }
                })
                .show(ctx, |ui| {
                    ui.label(tr("app.close_confirm_body"));
                });
            if proceed {
                self.close_confirm = false;
                if let Some(runner) = &self.runner {
                    runner.cancel_all();
                }
                self.closing = true;
            } else {
                // Esc / × 视为继续运行；只有显式确认才真正退出。
                self.close_confirm = open && !stay;
            }
        }

        if let Some(prompt) = self.reconvert.as_ref() {
            let done = prompt.done;
            let mut open = true;
            let mut skip = false;
            let mut redo = false;
            Modal::new("reconvert", &mut open)
                .heading(tr("app.reconvert_heading"))
                .header_icon(icon::WARNING.to_string())
                .header_accent(Accent::Amber)
                .alert(true)
                .close_on_backdrop(false)
                .footer(|ui| {
                    if ui.add(Button::new(tr("app.skip_done"))).clicked() {
                        skip = true;
                    }
                    if ui
                        .add(Button::new(tr("app.convert_all")).accent(Accent::Red))
                        .clicked()
                    {
                        redo = true;
                    }
                })
                .show(ctx, |ui| {
                    ui.label(t!("app.reconvert_body", done = done).to_string());
                });
            if skip || redo {
                let prompt = self.reconvert.take().expect("reconvert prompt present");
                let inputs = if redo {
                    prompt.inputs
                } else {
                    pending_inputs(&prompt.inputs, &self.jobs)
                };
                self.prepare_launch(prompt.options, inputs);
            } else if !open {
                // Esc / × 视为取消，保持队列与产物不变。
                self.reconvert = None;
            }
        }
    }

    /// 把本帧累积的终态/错误通知投递给 elegance Toast 层。
    fn flush_notices(&mut self, ctx: &Context) {
        while let Some(notice) = self.notices.pop_front() {
            let mut toast = Toast::new(notice.title).tone(notice.tone);
            if !notice.description.is_empty() {
                toast = toast.description(notice.description);
            }
            toast.show(ctx);
        }
        Toasts::new().render(ctx);
    }
}

impl App for SilkbomApp {
    fn logic(&mut self, ctx: &Context, _frame: &mut Frame) {
        let preference: egui::ThemePreference = self.settings.theme.into();
        if ctx.options(|options| options.theme_preference) != preference {
            ctx.options_mut(|options| options.theme_preference = preference);
        }
        if let Some(rx) = self.state_rx.clone() {
            for _ in 0..MAX_STATE_PER_FRAME {
                match rx.try_recv() {
                    Ok(message) => self.apply_state(message),
                    Err(_) => break,
                }
            }
        }

        for _ in 0..MAX_LOG_PER_FRAME {
            match self.log_rx.try_recv() {
                Ok(record) => {
                    if self.logs.len() == LOG_HISTORY_CAP {
                        self.logs.pop_front();
                    }
                    self.logs.push_back(record);
                }
                Err(_) => break,
            }
        }

        // 主题令牌未变时跳过全量样式安装：鼠标移动触发的重绘不再反复
        // 走 add_font / global_style_mut，降低空闲交互时的 CPU 占用。
        let theme_key =
            crate::theme::ThemeKey::new(crate::theme::Mode::from_ctx(ctx), self.settings.accent);
        theme_key.install_if_changed(ctx);

        if ctx.input(|input| input.viewport().close_requested()) {
            match close_action(self.closing, self.is_running()) {
                CloseAction::CancelForConfirm => {
                    ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                    self.close_confirm = true;
                }
                // Idle user close: let eframe shut down. Our own Close echo:
                // never cancel it, or the window can never exit.
                CloseAction::Accept | CloseAction::IgnoreOwnClose => {}
            }
        }
        if self.closing && !self.is_running() && !self.close_cmd_sent {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            self.close_cmd_sent = true;
        }

        // runner 在任务结束后保留以复用线程；只判断 is_some 会让空闲窗口
        // 永远以 10Hz 自绘，这是 eframe 最常见的隐性 CPU 占用来源。
        if self.is_running() {
            ctx.request_repaint_after(REPAINT_INTERVAL);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut Frame) {
        let ctx = ui.ctx().clone();
        self.handle_drops(&ctx);
        ui::show(self, ui);
        self.modals(&ctx);
        self.flush_notices(&ctx);
    }

    fn save(&mut self, storage: &mut dyn Storage) {
        self.settings.save(storage);
    }
}

/// 扩展名大小写不敏感的 `.brd` 判定。
fn is_brd(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("brd"))
}

/// 输入过滤：保留 `.brd`，其余返回给调用方给出明确错误提示。
fn filter_brd(paths: impl IntoIterator<Item = PathBuf>) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let (mut valid, mut invalid) = (Vec::new(), Vec::new());
    for path in paths {
        if is_brd(&path) {
            valid.push(path);
        } else {
            invalid.push(path);
        }
    }
    (valid, invalid)
}

/// 写入前置校验：目标目录缺失或不可写时返回错误。默认覆盖，不检查目标是否
/// 存在；目录来自输入父目录或显式输出目录，与文件摘要无关，因此可在点击时
/// 立即完成，无需预先读取任何 BRD。
fn probe_outputs(inputs: &[PathBuf], output_dir: Option<&Path>) -> Result<(), String> {
    for input in inputs {
        let parent = match output_dir {
            Some(dir) => dir,
            None => input
                .parent()
                .filter(|dir| !dir.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new(".")),
        };
        if !parent.is_dir() {
            return Err(t!(
                "app.output_dir_missing",
                path = parent.display().to_string()
            )
            .to_string());
        }
        if !directory_writable(parent) {
            return Err(t!(
                "app.output_dir_unwritable",
                path = parent.display().to_string()
            )
            .to_string());
        }
    }
    Ok(())
}

/// 用创建+删除探针文件真实测试目录可写性（不依赖平台权限 API 差异）。
fn directory_writable(dir: &Path) -> bool {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let probe = dir.join(format!(".silkbom-write-probe-{}-{seq}", std::process::id()));
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// 核心只上报阶段事件，没有百分比；这里按阶段给出确定性的近似进度。
fn job_fraction(job: &JobView) -> f32 {
    match &job.state {
        JobState::Queued => 0.0,
        JobState::Running { .. } => match job.stage {
            Some(Stage::Parse) => 0.2,
            Some(Stage::Project) => 0.55,
            Some(Stage::Render) => 0.85,
            None => 0.1,
        },
        JobState::Succeeded { .. } | JobState::Failed { .. } | JobState::Cancelled { .. } => 1.0,
    }
}

fn state_label(state: &JobState) -> String {
    let key = match state {
        JobState::Queued => "common.queued",
        JobState::Running { .. } => "common.running",
        JobState::Succeeded { .. } => "common.succeeded",
        JobState::Failed { .. } => "common.failed",
        JobState::Cancelled { .. } => "common.cancelled",
    };
    tr(key)
}

/// 核心 Stage 是 language-neutral 的 `as_str()`；端口侧按技术码翻译成界面阶段名。
fn stage_label(stage: &str) -> String {
    let key = match stage {
        "parse" => "common.stage_parse",
        "project" => "common.stage_project",
        "render" => "common.stage_render",
        _ => return stage.to_owned(),
    };
    tr(key)
}

fn badge_tone(state: &JobState) -> BadgeTone {
    match state {
        JobState::Queued => BadgeTone::Neutral,
        JobState::Running { .. } => BadgeTone::Info,
        JobState::Succeeded { .. } => BadgeTone::Ok,
        JobState::Failed { .. } => BadgeTone::Danger,
        JobState::Cancelled { .. } => BadgeTone::Warning,
    }
}

/// 通过系统默认程序打开 HTML/目录；GUI 内不嵌入 WebView。
fn open_in_shell(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        // explorer 走 ShellExecute：文件交给默认程序（HTML 用默认浏览器），目录直接打开；
        // 不经 cmd 解析，避免路径中的 `&` 等字符被误解释。
        Command::new("explorer").arg(path).spawn()?;
    }
    #[cfg(not(windows))]
    {
        let opener = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        Command::new(opener).arg(path).spawn()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    #[test]
    fn gui_version_matches_core_version() {
        assert_eq!(env!("CARGO_PKG_VERSION"), silkbom::version::VERSION);
    }

    fn tree_test_app() -> SilkbomApp {
        let settings = Settings::default();
        let fields_draft = format_list(&settings.fields);
        let checkboxes_draft = format_list(&settings.checkboxes);
        let (log_tx, log_rx) = crossbeam_channel::unbounded();
        SilkbomApp {
            parent: ParentWindow::default(),
            page: ui::Page::default(),
            nav_expanded: true,
            settings,
            log_rx,
            log_tx,
            runner: None,
            state_rx: None,
            inputs: Vec::new(),
            infos: HashMap::new(),
            jobs: HashMap::new(),
            logs: VecDeque::new(),
            log_filter: LogFilter::All,
            last_error: None,
            cancel_message: None,
            last_cancel_click: None,
            close_confirm: false,
            closing: false,
            close_cmd_sent: false,
            reconvert: None,
            notices: VecDeque::new(),
            fields_draft,
            checkboxes_draft,
        }
    }

    #[test]
    fn layer_tree_renders_with_every_group_expanded() {
        egui::__run_test_ui(|ui| {
            let mut app = tree_test_app();
            for salt in [
                "html-layer-basic",
                "html-layer-fabrication",
                "html-layer-silkscreen",
            ] {
                let id = ui.make_persistent_id(salt);
                let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
                    ui.ctx(),
                    id,
                    true,
                );
                state.set_open(true);
                state.store(ui.ctx());
            }
            app.render_layer_tree(ui);
        });
    }

    #[test]
    fn page_label_keys_exist_in_both_locales() {
        for page in [ui::Page::Home, ui::Page::Html, ui::Page::Settings] {
            let key = page.label_key();
            for locale in [crate::i18n::ZH_CN, crate::i18n::EN] {
                let text = rust_i18n::t!(key, locale = locale).to_string();
                assert!(!text.is_empty() && text != key, "{locale}/{key} missing");
            }
        }
    }

    #[test]
    fn pending_inputs_skips_only_succeeded_jobs() {
        let done = PathBuf::from("done.brd");
        let failed = PathBuf::from("failed.brd");
        let fresh = PathBuf::from("fresh.brd");
        let mut jobs = HashMap::new();
        jobs.insert(
            1,
            JobView {
                input: done.clone(),
                state: JobState::Succeeded {
                    output: PathBuf::from("done.html"),
                    elapsed: Duration::from_millis(26),
                },
                stage: None,
            },
        );
        jobs.insert(
            2,
            JobView {
                input: failed.clone(),
                state: JobState::Failed {
                    message: "boom".to_owned(),
                },
                stage: None,
            },
        );
        assert_eq!(
            pending_inputs(&[done, failed.clone(), fresh.clone()], &jobs),
            vec![failed, fresh]
        );
    }

    #[test]
    fn next_job_id_continues_after_existing_jobs() {
        let mut app = tree_test_app();
        assert_eq!(app.next_job_id(), 1);
        for id in [1, 7] {
            app.jobs.insert(
                id,
                JobView {
                    input: PathBuf::from(format!("job-{id}.brd")),
                    state: JobState::Queued,
                    stage: None,
                },
            );
        }
        assert_eq!(app.next_job_id(), 8);
    }

    #[test]
    fn relaunch_after_skip_keeps_completed_job_state() {
        let mut app = tree_test_app();
        let done = PathBuf::from("done.brd");
        app.jobs.insert(
            1,
            JobView {
                input: done.clone(),
                state: JobState::Succeeded {
                    output: PathBuf::from("done.html"),
                    elapsed: Duration::from_millis(26),
                },
                stage: None,
            },
        );
        let fresh = PathBuf::from("fresh.brd");
        app.launch(ConvertOptions::default(), vec![fresh.clone()]);

        // enqueue 同步投递 Added/Queued；只消费这些即可验证 ID 未覆盖旧任务。
        let rx = app.state_rx.take().expect("state receiver");
        while let Ok(msg) = rx.try_recv() {
            app.apply_state(msg);
        }
        assert!(
            matches!(
                app.jobs.get(&1).map(|job| &job.state),
                Some(JobState::Succeeded { .. })
            ),
            "completed job must stay succeeded after skip-relaunch"
        );
        assert!(app.jobs.contains_key(&2), "new job must get a fresh id");
        assert!(app.job_for(&fresh).is_some(), "new job must be enqueued");
    }

    #[test]
    fn job_for_uses_latest_attempt_for_same_path() {
        let mut app = tree_test_app();
        let path = PathBuf::from("board.brd");
        app.jobs.insert(
            1,
            JobView {
                input: path.clone(),
                state: JobState::Succeeded {
                    output: PathBuf::from("board.html"),
                    elapsed: Duration::from_millis(1),
                },
                stage: None,
            },
        );
        app.jobs.insert(
            2,
            JobView {
                input: path.clone(),
                state: JobState::Failed {
                    message: "retry failed".to_owned(),
                },
                stage: None,
            },
        );
        assert!(matches!(
            app.job_for(&path).map(|job| &job.state),
            Some(JobState::Failed { .. })
        ));
    }

    #[test]
    fn path_fields_cap_width_and_keep_buttons_together() {
        let available = 900.0;
        let reserve = FIELD_RESET_BUTTON_WIDTH + SPACE_2;
        let template_width = field_control_width(GuiField::TemplateDir, available, reserve);
        let output_width = field_control_width(GuiField::OutputDir, available, reserve);
        let accent_width = field_control_width(GuiField::Accent, available, reserve);
        let capped_width = field_control_width(GuiField::Unit, available, reserve);
        assert_eq!(
            template_width, FIELD_CONTROL_MAX_WIDTH,
            "template path must be capped: {template_width}"
        );
        assert_eq!(
            output_width, FIELD_CONTROL_MAX_WIDTH,
            "output path must be capped: {output_width}"
        );
        assert!(
            accent_width > FIELD_CONTROL_MAX_WIDTH,
            "accent row must fit the adaptive trigger plus 6 swatches: {accent_width}"
        );
        assert_eq!(capped_width, FIELD_CONTROL_MAX_WIDTH);
        // 路径文本 = 控件上限 - 单个按钮槽；恢复按钮紧随控件之后。
        assert_eq!(FIELD_PATH_BUTTON_SLOT, FIELD_RESET_BUTTON_WIDTH + SPACE_1);
        assert!(template_width - FIELD_PATH_BUTTON_SLOT > 300.0);
    }

    #[test]
    fn fixed_slot_labels_share_one_left_baseline() {
        let mut edges = Vec::new();
        let mut item_gap = 0.0;
        egui::__run_test_ui(|ui| {
            item_gap = ui.spacing().item_spacing.x;
            ui.horizontal(|ui| {
                ui.take_available_width();
                let label = left_sized(
                    ui,
                    Vec2::new(FIELD_LABEL_WIDTH, FIELD_ROW_HEIGHT),
                    egui::Label::new("输出单位").truncate(),
                );
                ui.add_space(SPACE_2);
                let path = left_sized(
                    ui,
                    Vec2::new(
                        FIELD_CONTROL_MAX_WIDTH - FIELD_PATH_BUTTON_SLOT,
                        FIELD_ROW_HEIGHT,
                    ),
                    egui::Label::new("内置模板").truncate(),
                );
                // 行中线对齐：标题与路径文本不能贴行顶。
                let row_mid = FIELD_ROW_HEIGHT * 0.5;
                assert!(
                    (label.rect.center().y - row_mid).abs() < 1.0,
                    "label top-aligned"
                );
                assert!(
                    (path.rect.center().y - row_mid).abs() < 1.0,
                    "path top-aligned"
                );
                edges.push((label.rect.left(), label.rect.width()));
                edges.push((path.rect.left(), path.rect.width()));
            });
        });
        // 第二列贴自己的槽左边缘；槽位置 = 标签宽 + 默认项间距 + 显式间距。
        assert!((edges[0].0 - 0.0).abs() < f32::EPSILON, "{edges:?}");
        let expected = FIELD_LABEL_WIDTH + item_gap + SPACE_2;
        assert!((edges[1].0 - expected).abs() < f32::EPSILON, "{edges:?}");
        assert!(edges[0].1 < FIELD_LABEL_WIDTH, "{edges:?}");
        assert!(
            edges[1].1 < FIELD_CONTROL_MAX_WIDTH - FIELD_PATH_BUTTON_SLOT,
            "{edges:?}"
        );
    }

    #[test]
    fn field_rows_share_one_height_across_control_types() {
        let (log_tx, log_rx) = crossbeam_channel::bounded(1);
        let mut app = SilkbomApp {
            parent: ParentWindow::default(),
            page: ui::Page::Home,
            nav_expanded: true,
            settings: Settings::default(),
            log_rx,
            log_tx,
            runner: None,
            state_rx: None,
            inputs: Vec::new(),
            infos: HashMap::new(),
            jobs: HashMap::new(),
            logs: VecDeque::new(),
            log_filter: LogFilter::All,
            last_error: None,
            cancel_message: None,
            last_cancel_click: None,
            close_confirm: false,
            closing: false,
            close_cmd_sent: false,
            reconvert: None,
            notices: VecDeque::new(),
            fields_draft: String::new(),
            checkboxes_draft: String::new(),
        };
        let mut heights = Vec::new();
        for field in [
            GuiField::Unit,
            GuiField::HtmlTheme,
            GuiField::HtmlBomView,
            GuiField::HtmlFields,
        ] {
            let mut height = 0.0;
            egui::__run_test_ui(|ui| {
                app.render_fields("height", std::iter::once(field), ui, HtmlTreeKind::None);
                height = ui.min_size().y;
            });
            heights.push(height);
        }
        // Select / Switch / TextInput 不再把各自卡片撑成不同高度。
        for height in &heights {
            assert!(
                (height - heights[0]).abs() < 1.0,
                "field row heights diverged: {heights:?}"
            );
        }
    }

    struct ScratchDir(PathBuf);

    impl ScratchDir {
        fn new(tag: &str) -> Self {
            static SEQ: AtomicU64 = AtomicU64::new(0);
            let seq = SEQ.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("silkbom-app-{tag}-{}-{seq}", std::process::id()));
            fs::create_dir_all(&path).expect("create scratch dir");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for ScratchDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn filter_brd_is_case_insensitive_and_keeps_rejects() {
        let (valid, invalid) = filter_brd([
            PathBuf::from("a.brd"),
            PathBuf::from("B.BRD"),
            PathBuf::from("c.BrD"),
            PathBuf::from("notes.txt"),
            PathBuf::from("boards"),
        ]);
        assert_eq!(
            valid,
            vec![
                PathBuf::from("a.brd"),
                PathBuf::from("B.BRD"),
                PathBuf::from("c.BrD")
            ]
        );
        assert_eq!(
            invalid,
            vec![PathBuf::from("notes.txt"), PathBuf::from("boards")]
        );
    }

    #[test]
    fn probe_outputs_allows_existing_files() {
        let scratch = ScratchDir::new("existing");
        let first = scratch.path().join("a.brd");
        fs::write(&first, "old").expect("write");
        let second = scratch.path().join("b.brd");
        // 默认覆盖：已存在同名产物不再是错误，预检只看目录。
        probe_outputs(&[first, second], None).expect("probe");
    }

    #[test]
    fn probe_outputs_rejects_missing_or_non_directory_parent() {
        let scratch = ScratchDir::new("parent");
        let missing = scratch.path().join("no-such-dir/a.brd");
        assert!(probe_outputs(&[missing], None).is_err());

        let blocker = scratch.path().join("blocker");
        fs::write(&blocker, "not a dir").expect("write");
        let invalid = blocker.join("a.brd");
        assert!(probe_outputs(&[invalid], None).is_err());
    }

    #[test]
    fn close_request_distinguishes_own_close_from_user_request() {
        assert_eq!(close_action(false, false), CloseAction::Accept);
        assert_eq!(close_action(false, true), CloseAction::CancelForConfirm);
        assert_eq!(close_action(true, true), CloseAction::IgnoreOwnClose);
        assert_eq!(close_action(true, false), CloseAction::IgnoreOwnClose);
    }

    #[test]
    fn job_fraction_tracks_stage_and_terminal_states() {
        let view = |state, stage| JobView {
            input: PathBuf::from("a.brd"),
            state,
            stage,
        };
        assert_eq!(job_fraction(&view(JobState::Queued, None)), 0.0);
        assert_eq!(
            job_fraction(&view(JobState::Running { stage: None }, Some(Stage::Parse))),
            0.2
        );
        assert_eq!(
            job_fraction(&view(
                JobState::Running { stage: None },
                Some(Stage::Render)
            )),
            0.85
        );
        assert_eq!(
            job_fraction(&view(
                JobState::Succeeded {
                    output: PathBuf::from("a.html"),
                    elapsed: Duration::from_secs(1)
                },
                Some(Stage::Render)
            )),
            1.0
        );
    }

    #[test]
    fn queue_rows_stay_compact_below_add_controls() {
        let (log_tx, log_rx) = crossbeam_channel::bounded(1);
        let settings = Settings::default();
        let mut app = SilkbomApp {
            parent: ParentWindow::default(),
            page: ui::Page::Home,
            nav_expanded: true,
            settings,
            log_rx,
            log_tx,
            runner: None,
            state_rx: None,
            inputs: vec![PathBuf::from("a.brd"), PathBuf::from("b.brd")],
            infos: HashMap::new(),
            jobs: HashMap::new(),
            logs: VecDeque::new(),
            log_filter: LogFilter::All,
            last_error: None,
            cancel_message: None,
            last_cancel_click: None,
            close_confirm: false,
            closing: false,
            close_cmd_sent: false,
            reconvert: None,
            notices: VecDeque::new(),
            fields_draft: String::new(),
            checkboxes_draft: String::new(),
        };
        egui::__run_test_ui(|ui| {
            app.queue_ui(ui);
            let height = ui.min_size().y;
            assert!(
                height < 120.0,
                "two queue rows should stay compact, got {height}px"
            );
        });
    }

    #[test]
    fn queue_rows_render_for_both_idle_and_running_jobs() {
        // Regression: a started job must still produce a visible queue row.
        // Both the "not started" branch (job absent) and the "running" branch
        // (job present) share one row per input; neither may collapse to zero.
        let (log_tx, log_rx) = crossbeam_channel::bounded(1);
        let input = PathBuf::from("a.brd");
        let mut app = SilkbomApp {
            parent: ParentWindow::default(),
            page: ui::Page::Home,
            nav_expanded: true,
            settings: Settings::default(),
            log_rx,
            log_tx,
            runner: None,
            state_rx: None,
            inputs: vec![input.clone()],
            infos: HashMap::new(),
            jobs: HashMap::new(),
            logs: VecDeque::new(),
            log_filter: LogFilter::All,
            last_error: None,
            cancel_message: None,
            last_cancel_click: None,
            close_confirm: false,
            closing: false,
            close_cmd_sent: false,
            reconvert: None,
            notices: VecDeque::new(),
            fields_draft: String::new(),
            checkboxes_draft: String::new(),
        };

        // Idle: one row, no job yet.
        let mut idle = 0.0;
        egui::__run_test_ui(|ui| {
            app.queue_ui(ui);
            idle = ui.min_size().y;
        });
        assert!(idle > 0.0, "idle queue row collapsed to {idle}px");

        // Started: the job exists and is Queued; the row must still render.
        app.jobs.insert(
            1,
            JobView {
                input: input.clone(),
                state: JobState::Queued,
                stage: None,
            },
        );
        let mut started = 0.0;
        egui::__run_test_ui(|ui| {
            app.queue_ui(ui);
            started = ui.min_size().y;
        });
        assert!(
            started > 0.0 && started < 120.0,
            "started queue row collapsed or overflowed: {started}px"
        );

        // 成功终态的行被移除后不能从 jobs 复活。
        app.jobs.insert(
            1,
            JobView {
                input: input.clone(),
                state: JobState::Succeeded {
                    output: PathBuf::from("out.html"),
                    elapsed: std::time::Duration::from_millis(26),
                },
                stage: None,
            },
        );
        app.drop_input(&input);
        assert!(app.queue_inputs().is_empty(), "removed row came back");
        assert!(app.jobs.is_empty() && app.infos.is_empty());
    }

    #[test]
    fn queue_and_log_scroll_areas_have_distinct_ids() {
        // 首页「转换」与「日志」是同一父 ui 下的两个兄弟 Card。Card 的 Frame
        // 用默认 id_salt("child")，两者 scope_id 相同。若 ScrollArea 也用默认
        // id_salt("scroll_area")，id 就会重合：日志区 stick_to_bottom 会把队列
        // 滚动位置一起拉到底，任务行滚出视野，停止滚动又弹回。
        use elegance::Card;
        let mut ids = Vec::new();
        egui::__run_test_ui(|ui| {
            Card::new().show(ui, |ui| {
                let out = egui::ScrollArea::vertical()
                    .id_salt(QUEUE_SCROLL_ID)
                    .show(ui, |ui| {
                        ui.label("queue");
                    });
                ids.push(out.id);
            });
            Card::new().show(ui, |ui| {
                let out = egui::ScrollArea::vertical()
                    .id_salt(LOGS_SCROLL_ID)
                    .show(ui, |ui| {
                        ui.label("log");
                    });
                ids.push(out.id);
            });
        });
        assert_eq!(ids.len(), 2);
        assert_ne!(
            ids[0], ids[1],
            "queue/log scroll areas must not share one persistent id"
        );
    }

    #[test]
    fn add_paths_inspects_headers_and_rejects_unknown_boards() {
        let scratch = ScratchDir::new("meta");
        let known = scratch.path().join("known.brd");
        let mut bytes = vec![0u8; 0x300];
        bytes[0..4].copy_from_slice(&0x0014_0400u32.to_le_bytes());
        bytes[0x180] = 0x03;
        bytes[0x26C..0x270].copy_from_slice(&10_000u32.to_le_bytes());
        fs::write(&known, bytes).expect("write known board");
        let unknown = scratch.path().join("unknown.brd");
        fs::write(&unknown, 0xDEAD_BEEFu32.to_le_bytes()).expect("write unknown board");

        let (log_tx, log_rx) = crossbeam_channel::bounded(1);
        let mut app = SilkbomApp {
            parent: ParentWindow::default(),
            page: ui::Page::Home,
            nav_expanded: true,
            settings: Settings::default(),
            log_rx,
            log_tx,
            runner: None,
            state_rx: None,
            inputs: Vec::new(),
            infos: HashMap::new(),
            jobs: HashMap::new(),
            logs: VecDeque::new(),
            log_filter: LogFilter::All,
            last_error: None,
            cancel_message: None,
            last_cancel_click: None,
            close_confirm: false,
            closing: false,
            close_cmd_sent: false,
            reconvert: None,
            notices: VecDeque::new(),
            fields_draft: String::new(),
            checkboxes_draft: String::new(),
        };
        app.add_paths(vec![known.clone(), unknown.clone()]);

        let seen = app.infos.get(&known).expect("known metadata");
        assert_eq!(seen.format, BoardFormat::Allegro);
        assert_eq!(seen.version_label(), "17.2");
        assert_eq!(seen.unit_label(), "mm");
        assert!(
            !app.inputs.contains(&unknown),
            "unknown board must not be queued"
        );
        assert!(app.infos.get(&unknown).is_none());
        assert!(app
            .notices
            .iter()
            .any(|note| note.title.contains(&unknown.to_string_lossy().into_owned())));
    }

    #[test]
    fn empty_logs_keep_a_visible_box() {
        let (log_tx, log_rx) = crossbeam_channel::bounded(1);
        let mut app = SilkbomApp {
            parent: ParentWindow::default(),
            page: ui::Page::Home,
            nav_expanded: true,
            settings: Settings::default(),
            log_rx,
            log_tx,
            runner: None,
            state_rx: None,
            inputs: Vec::new(),
            infos: HashMap::new(),
            jobs: HashMap::new(),
            logs: VecDeque::new(),
            log_filter: LogFilter::All,
            last_error: None,
            cancel_message: None,
            last_cancel_click: None,
            close_confirm: false,
            closing: false,
            close_cmd_sent: false,
            reconvert: None,
            notices: VecDeque::new(),
            fields_draft: String::new(),
            checkboxes_draft: String::new(),
        };
        let mut height = 0.0;
        egui::__run_test_ui(|ui| {
            app.logs_ui(ui);
            height = ui.min_size().y;
        });
        assert!(
            height >= LOG_MIN_HEIGHT,
            "empty log box collapsed to {height}px"
        );
    }

    #[test]
    fn log_rail_spans_from_icon_to_content_bottom() {
        let rail =
            egui::Rect::from_min_size(egui::pos2(10.0, 20.0), Vec2::new(LOG_RAIL_WIDTH, FONT_BODY));
        // 正文折行 taller：竖条终点必须跟到内容底部，且与图标同一 x。
        let [top, bottom] = log_rail_segment(rail, 90.0);
        assert!((top.x - bottom.x).abs() < 1e-5 && (top.x - rail.center().x).abs() < 1e-5);
        assert!((top.y - rail.bottom()).abs() < 1e-5);
        assert!((bottom.y - 90.0).abs() < 1e-5);
        // 内容比图标矮时不倒挂。
        let [_, short] = log_rail_segment(rail, 10.0);
        assert!((short.y - rail.bottom()).abs() < 1e-5);
    }

    #[test]
    fn log_filter_only_accepts_warnings_and_errors() {
        let record = |level| LogRecord::new(None, None, level, "test", String::new());
        assert!(LogFilter::All.accepts(&record(Level::Info)));
        assert!(!LogFilter::WarningsAndErrors.accepts(&record(Level::Info)));
        assert!(LogFilter::WarningsAndErrors.accepts(&record(Level::Warn)));
        assert!(LogFilter::WarningsAndErrors.accepts(&record(Level::Error)));
    }
}
