mod common;

use std::path::Path;
use std::time::Duration;

use silkbom::pipeline::{Event, Stage};
use silkbom_gui::core::{ConvertOptions, JobState, Runner, UiMessage};

use common::TempDir;

#[test]
fn successful_board_emits_expected_event_sequence() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let input = root.join("data/samples/Allegro/17.2/nixie/nixie.brd");
    assert!(input.exists(), "sample missing: {}", input.display());

    let tmp = TempDir::new("events");
    let options = ConvertOptions {
        output_dir: Some(tmp.path().to_path_buf()),
        ..ConvertOptions::default()
    };
    let runner = Runner::new(options).expect("runner");
    let rx = runner.state_rx();

    let ids = runner.enqueue([input.clone()]);
    assert_eq!(ids.len(), 1);
    let id = ids[0];

    let mut messages = Vec::new();
    while let Ok(msg) = rx.recv_timeout(Duration::from_secs(60)) {
        let done = matches!(msg, UiMessage::FinishedAll);
        messages.push(msg);
        if done {
            break;
        }
    }

    assert!(
        matches!(messages.last(), Some(UiMessage::FinishedAll)),
        "expected FinishedAll, got {messages:#?}"
    );
    assert_eq!(
        messages
            .iter()
            .filter(|m| matches!(m, UiMessage::FinishedAll))
            .count(),
        1
    );
    assert!(
        matches!(messages.first(), Some(UiMessage::Added(j, p)) if *j == id && *p == input),
        "Added must come first"
    );

    let queued = messages
        .iter()
        .position(|m| matches!(m, UiMessage::State(j, JobState::Queued) if *j == id))
        .expect("Queued state");
    let succeeded = messages
        .iter()
        .position(|m| matches!(m, UiMessage::State(j, JobState::Succeeded { .. }) if *j == id))
        .expect("Succeeded state");
    assert!(queued < succeeded);

    let started: Vec<Stage> = messages
        .iter()
        .filter_map(|m| match m {
            UiMessage::Progress(j, Event::Started(stage)) if *j == id => Some(*stage),
            _ => None,
        })
        .collect();
    assert_eq!(started, vec![Stage::Parse, Stage::Project, Stage::Render]);
    let finished: Vec<Stage> = messages
        .iter()
        .filter_map(|m| match m {
            UiMessage::Progress(j, Event::Finished(stage, _)) if *j == id => Some(*stage),
            _ => None,
        })
        .collect();
    assert_eq!(finished, vec![Stage::Parse, Stage::Project, Stage::Render]);

    let expected_output = tmp
        .path()
        .join(format!("{}.html", silkbom::artifact::artifact_stem(&input)));
    assert!(matches!(
        &messages[succeeded],
        UiMessage::State(_, JobState::Succeeded { output, .. }) if *output == expected_output
    ));
    assert!(expected_output.exists(), "HTML output not written");
    assert_eq!(runner.active_count(), 0);
}
