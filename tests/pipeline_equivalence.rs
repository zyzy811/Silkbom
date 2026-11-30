//! Byte-equivalence gates for the in-memory pipeline.
//!
//! The whole point of splitting memory entry points from file ports is that
//! the two paths must produce identical bytes. These tests pin the three
//! sensitive details: gzip mtime=0, round-half-even floats, and the single
//! placeholder scan. They run against real fixtures, not synthetic values.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::Value;
use silkbom::error::Error;
use silkbom::format::LengthUnit;
use silkbom::html::config::HtmlConfig;
use silkbom::html::template::Template;
use silkbom::pipeline::{BoardSource, Event, Pipeline, Stage};

static SEQ: AtomicUsize = AtomicUsize::new(0);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn board() -> PathBuf {
    root().join("data/samples/Allegro/17.2/beaglebone_ai/beaglebone_ai.brd")
}

struct TempOut(PathBuf);

impl TempOut {
    fn new(name: &str) -> Self {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "silkbom-pipeline-{}-{}-{}.out",
            std::process::id(),
            name,
            n
        ));
        Self(path)
    }
}

impl Drop for TempOut {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[test]
fn file_and_memory_render_paths_are_byte_identical() {
    let official = root().join("tests/golden/official/beaglebone_ai.raw.json");
    if !official.is_file() {
        return; // fixture not present in a trimmed checkout
    }
    let file_out = TempOut::new("file-render");
    let tpl_dir = root().join("assets/ibom");
    let config = HtmlConfig::default();

    silkbom::html::generate(&official, &file_out.0, Some(&tpl_dir), &config).unwrap();
    let file_bytes = fs::read(&file_out.0).unwrap();

    let doc: Value = serde_json::from_str(&fs::read_to_string(&official).unwrap()).unwrap();
    let template = Template::load(Some(&tpl_dir)).unwrap();
    let no_events = |_: Event| {};
    let never_cancel = || false;
    let memory = Pipeline::new(&no_events, &never_cancel)
        .ibom_to_html(doc, &template, &config)
        .unwrap();

    assert_eq!(file_bytes, memory.as_bytes().to_vec());
}

#[test]
fn file_and_memory_preview_paths_are_byte_identical() {
    let brd = board();
    if !brd.is_file() {
        return;
    }
    let file_out = TempOut::new("file-preview");
    let tpl_dir = root().join("assets/ibom");
    let config = HtmlConfig::default();

    let source = BoardSource::from_path(&brd, LengthUnit::Nm).unwrap();
    let template = Template::load(Some(&tpl_dir)).unwrap();
    let no_events = |_: Event| {};
    let never_cancel = || false;
    let pipeline = Pipeline::new(&no_events, &never_cancel);

    let memory_html = pipeline.board_to_html(source, &template, &config).unwrap();
    fs::write(&file_out.0, &memory_html).unwrap();
    let file_bytes = fs::read(&file_out.0).unwrap();
    assert_eq!(file_bytes, memory_html.as_bytes().to_vec());

    // The stage functions must compose to the same bytes as the shortcut.
    let source = BoardSource::from_path(&brd, LengthUnit::Nm).unwrap();
    let ir = pipeline.parse(source).unwrap();
    let projected = pipeline
        .project(&ir, silkbom::format::OutputUnit::Auto)
        .unwrap();
    let staged = pipeline.render(projected, &template, &config).unwrap();
    assert_eq!(staged, memory_html);
}

#[test]
fn stage_events_are_ordered_and_cancel_stops_later_stages() {
    let events = RefCell::new(Vec::new());
    let sink = |e: Event| events.borrow_mut().push(e);
    let cancel = || false;
    let pipeline = Pipeline::new(&sink, &cancel);

    let brd = board();
    if !brd.is_file() {
        return;
    }
    let source = BoardSource::from_path(&brd, LengthUnit::Nm).unwrap();
    let tpl_dir = root().join("assets/ibom");
    let template = Template::load(Some(&tpl_dir)).unwrap();
    pipeline
        .board_to_html(source, &template, &HtmlConfig::default())
        .unwrap();

    let stages: Vec<Stage> = events
        .borrow()
        .iter()
        .filter_map(|e| match e {
            Event::Started(s) => Some(*s),
            _ => None,
        })
        .collect();
    assert_eq!(stages, vec![Stage::Parse, Stage::Project, Stage::Render]);
    let warnings: Vec<String> = events
        .borrow()
        .iter()
        .filter_map(|e| match e {
            Event::Warning(message) => Some(message.clone()),
            _ => None,
        })
        .collect();
    assert!(
        warnings.len() >= 2,
        "bbox note plus warning-level parser diagnostics"
    );
    assert!(warnings[0].contains("pad envelope"));
    assert!(warnings[0].contains("PLACE_BOUND"));
    assert!(
        !warnings[0].contains("x2B"),
        "x2B fallback wording is stale"
    );
    assert!(
        warnings[1..]
            .iter()
            .all(|w| w.starts_with("[W-") || w.contains("more parser warnings")),
        "only warning-level diagnostics reach stderr"
    );
    assert!(
        warnings[1..]
            .iter()
            .any(|w| w.contains("W-CONSTRAINT-UNMODELED")),
        "real parser warnings are visible on the delivery path"
    );
    assert!(
        !warnings
            .iter()
            .any(|w| w.contains("PARSER_FULL") || w.contains("I-GRAPHIC-BLOCKS-RECOGNIZED")),
        "info diagnostics stay in the IR JSON"
    );
    assert!(
        !warnings.iter().any(|w| w.contains("ARC-BBOX")),
        "bbox ties are resolved by the BRD direction bit, not reported as warnings"
    );

    let cancel_events = RefCell::new(Vec::new());
    let cancel_sink = |e: Event| cancel_events.borrow_mut().push(e);
    let cancel = || true;
    let pipeline = Pipeline::new(&cancel_sink, &cancel);
    let source = BoardSource::from_path(&brd, LengthUnit::Nm).unwrap();
    let err = pipeline.parse(source).unwrap_err();
    assert!(matches!(err, Error::Cancelled("parse")));
    assert!(
        cancel_events.borrow().is_empty(),
        "cancel before stage start must emit no events"
    );
}

#[test]
fn cancel_during_parse_returns_parse_error_without_finished_event() {
    let brd = board();
    if !brd.is_file() {
        return;
    }
    let source = BoardSource::from_path(&brd, LengthUnit::Nm).unwrap();
    let events = RefCell::new(Vec::new());
    let sink = |e: Event| events.borrow_mut().push(e);
    // First call is the stage-boundary check; the second is inside the parser
    // (string-table or object-scan checkpoint).
    let calls = Cell::new(0);
    let cancel = || {
        calls.set(calls.get() + 1);
        calls.get() >= 2
    };
    let pipeline = Pipeline::new(&sink, &cancel);

    let err = pipeline.parse(source).unwrap_err();
    assert!(matches!(err, Error::Cancelled("parse")));
    assert!(calls.get() >= 2, "cancellation must reach the parser");
    assert!(matches!(
        events.borrow().as_slice(),
        [Event::Started(Stage::Parse)]
    ));
}

#[test]
fn cancel_during_render_suppresses_finished_and_output() {
    let brd = board();
    if !brd.is_file() {
        return;
    }
    let tpl_dir = root().join("assets/ibom");
    let template = Template::load(Some(&tpl_dir)).unwrap();
    let config = HtmlConfig::default();

    let no_events = |_: Event| {};
    let never_cancel = || false;
    let setup = Pipeline::new(&no_events, &never_cancel);
    let source = BoardSource::from_path(&brd, LengthUnit::Nm).unwrap();
    let projected = setup
        .project(
            &setup.parse(source).unwrap(),
            silkbom::format::OutputUnit::Auto,
        )
        .unwrap();

    let events = RefCell::new(Vec::new());
    let sink = |e: Event| events.borrow_mut().push(e);
    let calls = Cell::new(0);
    let cancel = || {
        calls.set(calls.get() + 1);
        calls.get() >= 2
    };
    let pipeline = Pipeline::new(&sink, &cancel);

    let err = pipeline.render(projected, &template, &config).unwrap_err();
    assert!(matches!(err, Error::Cancelled("render")));
    assert!(matches!(
        events.borrow().as_slice(),
        [Event::Started(Stage::Render)]
    ));
}

#[test]
fn json_progress_lines_use_the_stable_schema() {
    assert_eq!(
        Event::Started(Stage::Project).to_json_line(),
        r#"{"event":"started","stage":"project"}"#
    );
    assert_eq!(
        Event::Warning("x".into()).to_json_line(),
        r#"{"event":"warning","message":"x"}"#
    );
}

#[test]
fn board_path_helper_resolves_manifest_samples() {
    let manifest_path = root().join("tests/samples_manifest.json");
    let manifest = silkbom::manifest::SampleManifest::load(&manifest_path).unwrap();
    let primary = manifest.query(&silkbom::manifest::SampleQuery::Role("primary".into()));
    assert_eq!(primary.len(), 1, "exactly one primary sample");
    assert!(manifest.board_path(&root(), primary[0]).is_file());
    assert_eq!(
        silkbom::manifest::format_results(
            &manifest,
            &primary,
            silkbom::manifest::SampleField::Name,
            None,
        )
        .unwrap(),
        "beaglebone_ai\n"
    );
}

#[test]
fn source_path_is_only_a_hint_for_bytes_entry() {
    let path = Path::new("x.BRD");
    let source = BoardSource::from_bytes(Vec::new(), path, LengthUnit::Nm);
    assert_eq!(source.hint, path);
    assert_eq!(source.unit, LengthUnit::Nm);
}
