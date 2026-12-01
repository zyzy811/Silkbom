//! In-memory conversion pipeline shared by every port (CLI, GUI, daemon).
//!
//! The whole chain stays in memory: bytes in, HTML string out. Only a port
//! decides where bytes came from and where the HTML goes — this module never
//! opens an output file. BoardIR and IBOM intermediate values are returned by
//! the stage functions so a caller can stop after any stage.
//!
//! Three composable stages, same order as the data contract:
//!   parse   external board bytes -> BoardIr
//!   project BoardIr -> IbomDoc + BRD-only pad numbers
//!   render  IbomDoc / loose IBOM Value -> HTML string
//!
//! Progress and cancellation are injected as borrowed callbacks. The pipeline
//! is synchronous: GUI callers run it on a worker thread. Cancellation is
//! checked at stage boundaries, parse sub-phase boundaries, and every 1024
//! scanned objects; a cancelled stage never emits `Finished`. No async runtime,
//! no event bus, no new dependency.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::diagnostics::{diagnostic_warning_notes, pure_brd_note};
use crate::error::{Error, Result};
use crate::format::{import_board_ir_from_bytes, LengthUnit, OutputUnit};
use crate::html::config::HtmlConfig;
use crate::html::template::Template;
use crate::ibom::IbomDoc;
use crate::ir::BoardIr;
use crate::mapper::{convert, validate_projection_layers};
use serde_json::Value;

/// One stage of the conversion chain. `plan()` uses these to describe work
/// before it starts, so a GUI can show progress without hardcoding stage names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Parse,
    Project,
    Render,
}

impl Stage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Parse => "parse",
            Self::Project => "project",
            Self::Render => "render",
        }
    }
}

/// What a caller can expect for a given source shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    /// External board bytes: all three stages.
    Board,
    /// IBOM JSON (official exportJson or our own): render only.
    Ibom,
}

impl SourceKind {
    /// One input-shape decision shared by every CLI entry point.
    ///
    /// The extension registry in `format::detect` is the single source of
    /// truth for external board formats. Anything else falls through to the
    /// IBOM JSON path, which is the historical `convert` contract (including
    /// extensionless and `.json` inputs).
    pub fn for_path(path: &std::path::Path) -> Self {
        match crate::format::detect(path) {
            Ok(_) => Self::Board,
            Err(_) => Self::Ibom,
        }
    }
}

/// Structured progress. Ports map these to text, a progress bar, or JSONL.
#[derive(Debug, Clone)]
pub enum Event {
    Started(Stage),
    /// Stage finished; duration is measured at stage boundaries.
    Finished(Stage, Duration),
    /// Non-fatal note that must reach the user (e.g. pure-BRD bbox fallback).
    Warning(String),
}

impl Event {
    /// One JSON line, for daemon/GUI ports that consume progress on stderr.
    /// Kept here so every port emits the same schema.
    pub fn to_json_line(&self) -> String {
        match self {
            Self::Started(stage) => {
                format!(r#"{{"event":"started","stage":"{}"}}"#, stage.as_str())
            }
            Self::Finished(stage, elapsed) => format!(
                r#"{{"event":"finished","stage":"{}","ms":{}}}"#,
                stage.as_str(),
                elapsed.as_millis()
            ),
            Self::Warning(message) => format!(
                r#"{{"event":"warning","message":{}}}"#,
                serde_json::to_string(message).unwrap_or_else(|_| "null".to_string())
            ),
        }
    }
}

/// Board bytes plus the metadata needed to parse them.
///
/// `hint` is used only for format detection and diagnostic messages; no file
/// is opened after construction.
#[derive(Debug, Clone)]
pub struct BoardSource {
    pub bytes: Vec<u8>,
    pub hint: PathBuf,
    pub unit: LengthUnit,
    /// IBOM output unit choice. Auto is resolved during `project` against the
    /// board's own `source.board_units`, so every port shares one rule.
    pub output_unit: OutputUnit,
}

impl BoardSource {
    /// Construct from bytes already in memory (GUI / daemon / drag-and-drop).
    pub fn from_bytes(bytes: Vec<u8>, hint: impl Into<PathBuf>, unit: LengthUnit) -> Self {
        Self {
            bytes,
            hint: hint.into(),
            unit,
            output_unit: OutputUnit::Auto,
        }
    }

    /// Set the IBOM output unit (`auto`/`mm`/`mil`) on a source.
    pub fn with_output_unit(mut self, unit: OutputUnit) -> Self {
        self.output_unit = unit;
        self
    }

    /// Read a board from disk into memory. This is the only I/O in the module.
    pub fn from_path(path: &Path, unit: LengthUnit) -> Result<Self> {
        Ok(Self::from_bytes(
            read_board_bytes(path)?,
            path.to_path_buf(),
            unit,
        ))
    }
}

fn read_board_bytes(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).map_err(|e| Error::io(format!("read {}: {}", path.display(), e)))
}

/// 单次读取的全部产物：解析源、内容摘要、头部前缀。
///
/// 转换主链路（CLI 与 GUI）统一走这里：摘要与解析基于**同一份字节快照**，
/// 排队期间源文件被重存也不会出现“旧身份 + 新内容”。`header` 保留前
/// 1 KiB 供 `probe_bytes` 使用，省掉 worker 的第二次头部读取。
#[derive(Debug, Clone)]
pub struct LoadedBoard {
    pub source: BoardSource,
    pub digest: [u8; 32],
    pub header: Vec<u8>,
}

impl LoadedBoard {
    /// 读取一次文件，同时产出摘要与可解析的源。
    pub fn read(path: &Path, unit: LengthUnit) -> Result<Self> {
        let bytes = read_board_bytes(path)?;
        let digest = crate::hash::sha256_bytes(&bytes);
        let header = bytes[..bytes.len().min(0x400)].to_vec();
        Ok(Self {
            source: BoardSource::from_bytes(bytes, path.to_path_buf(), unit),
            digest,
            header,
        })
    }
}

/// Result of the project stage: the IBOM document, which now carries the
/// BRD-only pad payload as a first-class in-memory field (scheme B). There is
/// no longer a separate side-channel product for a port to thread through.
#[derive(Debug)]
pub struct Projected {
    pub ibom: IbomDoc,
}

/// In-memory pipeline. Callbacks are borrowed for the duration of a conversion
/// so no `Arc` / `Mutex` is required; a worker thread owns them naturally.
pub struct Pipeline<'a> {
    sink: &'a dyn Fn(Event),
    cancel: &'a dyn Fn() -> bool,
}

impl<'a> Pipeline<'a> {
    pub fn new(sink: &'a dyn Fn(Event), cancel: &'a dyn Fn() -> bool) -> Self {
        Self { sink, cancel }
    }

    /// Stages a port should expect for this source shape.
    pub fn plan(kind: SourceKind) -> Vec<Stage> {
        match kind {
            SourceKind::Board => vec![Stage::Parse, Stage::Project, Stage::Render],
            SourceKind::Ibom => vec![Stage::Render],
        }
    }

    fn begin(&self, stage: Stage) -> Result<(Instant, bool)> {
        crate::error::check_cancel(self.cancel, stage.as_str())?;
        let emit_warning = stage == Stage::Project;
        (self.sink)(Event::Started(stage));
        Ok((Instant::now(), emit_warning))
    }

    /// A cancelled stage must not report `Finished`; otherwise a port can
    /// treat a half-finished stage as a successful one.
    fn end(&self, stage: Stage, started: Instant) -> Result<()> {
        crate::error::check_cancel(self.cancel, stage.as_str())?;
        (self.sink)(Event::Finished(stage, started.elapsed()));
        Ok(())
    }

    /// Stage 1 — external board bytes to faithful BoardIR.
    pub fn parse(&self, source: BoardSource) -> Result<BoardIr> {
        let (started, _) = self.begin(Stage::Parse)?;
        let ir = import_board_ir_from_bytes(source.bytes, source.unit, &source.hint, self.cancel)?;
        self.end(Stage::Parse, started)?;
        Ok(ir)
    }

    /// Stage 2 — BoardIR to IBOM projection plus pad numbers.
    ///
    /// Pure-BRD projection now resolves a real footprint boundary from BRD
    /// geometry: PLACE_BOUND when present, pad envelope otherwise. Emit a
    /// data-driven note from the IR provenance, and only report custom pads
    /// when a padstack actually lacks recoverable geometry.
    pub fn project(&self, ir: &BoardIr, output_unit: OutputUnit) -> Result<Projected> {
        let (started, warn) = self.begin(Stage::Project)?;
        if warn {
            (self.sink)(Event::Warning(pure_brd_note(ir)));
            for note in diagnostic_warning_notes(ir) {
                (self.sink)(Event::Warning(note));
            }
        }
        validate_projection_layers(ir).map_err(Error::usage)?;
        let target = output_unit.resolve(ir.source.board_units);
        if output_unit == OutputUnit::Auto && ir.source.board_units.is_none() {
            (self.sink)(Event::Warning(
                "board unit unknown; --unit auto -> mm".to_owned(),
            ));
        }
        let ibom = convert(ir, target);
        self.end(Stage::Project, started)?;
        Ok(Projected { ibom })
    }

    /// Stage 3a — our own mapper output to HTML string.
    pub fn render(
        &self,
        projected: Projected,
        template: &Template,
        config: &HtmlConfig,
    ) -> Result<String> {
        let (started, _) = self.begin(Stage::Render)?;
        let html = crate::html::generate_from_doc_to_string(projected.ibom, template, config)?;
        self.end(Stage::Render, started)?;
        Ok(html)
    }

    /// Stage 3b — a loose IBOM document (official exportJson) to HTML string.
    ///
    /// Kept separate from `render`: official JSON is a superset of our schema
    /// and must be read as `Value`. No pad-number side channel exists here.
    pub fn render_ibom(
        &self,
        doc: Value,
        template: &Template,
        config: &HtmlConfig,
    ) -> Result<String> {
        let (started, _) = self.begin(Stage::Render)?;
        let html = crate::html::generate_to_string(doc, template, config)?;
        self.end(Stage::Render, started)?;
        Ok(html)
    }

    /// Compose all three stages for a board source. Nothing is written to disk.
    pub fn board_to_html(
        &self,
        source: BoardSource,
        template: &Template,
        config: &HtmlConfig,
    ) -> Result<String> {
        let output_unit = source.output_unit;
        let ir = self.parse(source)?;
        let projected = self.project(&ir, output_unit)?;
        self.render(projected, template, config)
    }

    /// Composed render-only path for an IBOM document in memory.
    pub fn ibom_to_html(
        &self,
        doc: Value,
        template: &Template,
        config: &HtmlConfig,
    ) -> Result<String> {
        self.render_ibom(doc, template, config)
    }

    /// Batch convenience for drag-and-drop: one sink/cancel pair, a result per
    /// source. A failed board does not stop the others.
    pub fn board_batch_to_html(
        &self,
        sources: Vec<BoardSource>,
        template: &Template,
        config: &HtmlConfig,
    ) -> Vec<Result<String>> {
        sources
            .into_iter()
            .map(|source| self.board_to_html(source, template, config))
            .collect()
    }
}

/// No-op event sink for callers that do not need progress.
pub fn discard_events(_: Event) {}

/// Cancellation callback that never fires.
pub fn never_cancel() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::Diagnostic;
    use std::cell::RefCell;

    #[test]
    fn plan_matches_source_shape() {
        assert_eq!(
            Pipeline::plan(SourceKind::Board),
            vec![Stage::Parse, Stage::Project, Stage::Render]
        );
        assert_eq!(Pipeline::plan(SourceKind::Ibom), vec![Stage::Render]);
    }

    #[test]
    fn source_kind_for_path_uses_the_extension_registry() {
        use std::path::Path;
        assert_eq!(
            SourceKind::for_path(Path::new("board.brd")),
            SourceKind::Board
        );
        assert_eq!(
            SourceKind::for_path(Path::new("BOARD.BRD")),
            SourceKind::Board
        );
        // Preserve the historical convert contract: anything unregistered is
        // still treated as IBOM JSON, not rejected as an unknown format.
        assert_eq!(
            SourceKind::for_path(Path::new("ibom.json")),
            SourceKind::Ibom
        );
        assert_eq!(
            SourceKind::for_path(Path::new("notes.txt")),
            SourceKind::Ibom
        );
        assert_eq!(SourceKind::for_path(Path::new("noext")), SourceKind::Ibom);
    }

    #[test]
    fn events_serialise_to_stable_json_lines() {
        assert_eq!(
            Event::Started(Stage::Parse).to_json_line(),
            r#"{"event":"started","stage":"parse"}"#
        );
        assert_eq!(
            Event::Finished(Stage::Render, Duration::from_millis(12)).to_json_line(),
            r#"{"event":"finished","stage":"render","ms":12}"#
        );
        assert_eq!(
            Event::Warning("note".into()).to_json_line(),
            r#"{"event":"warning","message":"note"}"#
        );
    }

    #[test]
    fn project_emits_diagnostic_warnings_to_the_sink() {
        let events = RefCell::new(Vec::new());
        let sink = |e: Event| events.borrow_mut().push(e);
        let cancel = || false;
        let pipeline = Pipeline::new(&sink, &cancel);
        let ir = BoardIr {
            diagnostics: vec![Diagnostic {
                severity: "warning".to_owned(),
                code: "W-X30-REFDES-UNMAPPED".to_owned(),
                message: "6 texts dropped".to_owned(),
            }],
            ..Default::default()
        };
        // Explicit unit keeps this diagnostic-only test focused; the
        // Auto-without-provenance warning has its own test below.
        pipeline.project(&ir, OutputUnit::Mm).unwrap();
        let warnings: Vec<String> = events
            .borrow()
            .iter()
            .filter_map(|e| match e {
                Event::Warning(m) => Some(m.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(warnings.len(), 2);
        assert!(warnings[1].contains("[W-X30-REFDES-UNMAPPED] 6 texts dropped"));
    }

    #[test]
    fn auto_without_provenance_warns_and_falls_back_to_mm() {
        let events = RefCell::new(Vec::new());
        let sink = |e: Event| events.borrow_mut().push(e);
        let never = || false;
        let pipeline = Pipeline::new(&sink, &never);
        let projected = pipeline
            .project(&BoardIr::default(), OutputUnit::Auto)
            .unwrap();
        let warnings: Vec<String> = events
            .borrow()
            .iter()
            .filter_map(|e| match e {
                Event::Warning(m) => Some(m.clone()),
                _ => None,
            })
            .collect();
        assert!(warnings.iter().any(|m| m.contains("--unit auto")));
        // Fallback must be mm, i.e. the historical IBOM domain.
        assert_eq!(projected.ibom.pcbdata.edges_bbox.maxx, 0.0);
    }

    #[test]
    fn loaded_board_shares_one_snapshot_for_digest_and_parse() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let input = root.join("data/samples/Allegro/17.2/nixie/nixie.brd");
        let loaded = LoadedBoard::read(&input, LengthUnit::Nm).expect("read once");
        let bytes = std::fs::read(&input).expect("read for assertion");
        assert_eq!(loaded.source.bytes, bytes);
        assert_eq!(loaded.digest, crate::hash::sha256_bytes(&bytes));
        assert_eq!(
            loaded.digest,
            crate::hash::sha256_file(&input).expect("stream")
        );
        assert_eq!(loaded.header, bytes[..bytes.len().min(0x400)].to_vec());
        assert!(crate::probe::probe_bytes(&loaded.header).is_ok());
    }

    #[test]
    fn cancel_stops_before_the_first_stage() {
        let events = RefCell::new(Vec::new());
        let sink = |e: Event| events.borrow_mut().push(e);
        let cancel = || true;
        let pipeline = Pipeline::new(&sink, &cancel);
        let src = BoardSource::from_bytes(Vec::new(), "x.brd", LengthUnit::Nm);
        let err = pipeline.parse(src).unwrap_err();
        assert!(matches!(err, Error::Cancelled("parse")));
        assert!(
            events.borrow().is_empty(),
            "cancelled stage must not emit Started"
        );
    }
}
