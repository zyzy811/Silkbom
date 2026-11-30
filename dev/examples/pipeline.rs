//! Demonstrates the in-memory pipeline API for a future GUI / daemon port.
//!
//!   cargo run --manifest-path rust/Cargo.toml --release --example pipeline -- \
//!       <board.brd> [out.html] [--progress json]
//!
//! Nothing is materialised until `fs::write` at the end; the pipeline itself
//! only returns an HTML `String` plus structured events.

use std::cell::RefCell;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use silkbom::format::LengthUnit;
use silkbom::html::config::HtmlConfig;
use silkbom::html::template::Template;
use silkbom::pipeline::{BoardSource, Event, Pipeline, SourceKind};

fn main() {
    let mut args = env::args().skip(1);
    let board = PathBuf::from(
        args.next()
            .expect("usage: pipeline <board.brd> [out.html] [--progress json]"),
    );
    let mut json_progress = false;
    let mut out = None;
    for arg in args {
        match arg.as_str() {
            "--progress" => json_progress = true,
            other => out = Some(PathBuf::from(other)),
        }
    }
    let out = out.unwrap_or_else(|| {
        let mut p = board.clone();
        p.set_extension("html");
        p
    });

    let seen = RefCell::new(Vec::new());
    let sink = |event: Event| {
        if json_progress {
            println!("{}", event.to_json_line());
        } else {
            seen.borrow_mut().push(event);
        }
    };
    let never_cancel = || false;
    let pipeline = Pipeline::new(&sink, &never_cancel);

    println!(
        "plan: {:?}",
        Pipeline::plan(SourceKind::Board)
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
    );

    let source = BoardSource::from_path(Path::new(&board), LengthUnit::Nm).expect("read board");
    let template = Template::load(None).expect("load compiled-in template");
    let html = pipeline
        .board_to_html(source, &template, &HtmlConfig::default())
        .expect("convert board");
    fs::write(&out, html.as_bytes()).expect("write html");

    if !json_progress {
        for event in seen.borrow().iter() {
            match event {
                Event::Started(stage) => println!("started {}", stage.as_str()),
                Event::Finished(stage, elapsed) => {
                    println!("finished {} in {}ms", stage.as_str(), elapsed.as_millis())
                }
                Event::Warning(message) => println!("warning: {message}"),
            }
        }
    }
    println!("wrote {}", out.display());
}
