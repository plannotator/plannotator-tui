//! Mermaid blocks as the reader meets them: drawn, switched with `T`, noted and searched on
//! their source, and left as code when there is no drawing.

#![allow(clippy::expect_used, reason = "tests assert by panicking")]

use std::path::PathBuf;
use std::time::Duration;

use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};

use super::App;
use super::review_test_support::{RecordingDelivery, draw, file_app, press, reopen};

const FLOW: &str = "flowchart LR\n  A[Phone] -->|sends| B[Office]";

/// A file app on `Intro`, a Mermaid block of `source` and `After`, drawn at 100 columns
/// with the block selected and its drawing settled.
fn diagram_app(tag: &str, source: &str) -> (PathBuf, App, RecordingDelivery) {
    let (root, mut app, delivery) = file_app(tag);
    std::fs::write(root.join("docs/a.md"), format!("Intro\n\n```mermaid\n{source}\n```\n\nAfter\n"))
        .expect("document");
    reopen(&mut app);
    draw(&mut app, 100, 40);
    app.open.layout.settle_diagrams(Duration::from_secs(30));
    press(&mut app, 'j');
    (root, app, delivery)
}

fn type_keys(app: &mut App, text: &str) {
    text.chars().for_each(|ch| press(app, ch));
}

fn key(app: &mut App, code: KeyCode) {
    app.handle_event(&Event::Key(KeyEvent::from(code))).expect("key");
}

fn shows_source(screen: &str) -> bool {
    screen.contains("A[Phone] -->|sends| B[Office]")
}

#[test]
fn a_mermaid_block_is_drawn_and_t_switches_it_to_its_source_and_back() {
    let (root, mut app, _) = diagram_app("diagram-key", FLOW);
    let drawn = draw(&mut app, 100, 40);
    assert!(drawn.contains("│ Phone ├"), "no drawing:\n{drawn}");
    assert!(!shows_source(&drawn), "the source shows beside the drawing:\n{drawn}");
    assert!(drawn.contains("T source"), "the footer does not name the key:\n{drawn}");

    press(&mut app, 'T');
    let source = draw(&mut app, 100, 40);
    assert!(shows_source(&source) && !source.contains("│ Phone ├"), "not the source alone:\n{source}");

    press(&mut app, 'T');
    let again = draw(&mut app, 100, 40);
    assert!(again.contains("│ Phone ├") && !shows_source(&again), "not the drawing again:\n{again}");
    let _ = std::fs::remove_dir_all(&root);
}

/// Whether the block is noted whole or by selecting inside the drawing, the agent gets the
/// Mermaid source and none of the drawing.
#[test]
fn a_note_on_a_drawing_quotes_the_mermaid_source() {
    for select in [false, true] {
        let (root, mut app, delivery) = diagram_app("diagram-note", FLOW);
        if select {
            type_keys(&mut app, "vllj");
            key(&mut app, KeyCode::Enter);
        }
        type_keys(&mut app, "cWhich office?");
        key(&mut app, KeyCode::Enter);
        let screen = draw(&mut app, 100, 40);
        assert!(screen.contains("│ Phone ├") && screen.contains("Which office?"), "{screen}");

        press(&mut app, 'E');
        let sent = delivery.calls.borrow().join("\n");
        assert!(sent.contains("A[Phone] -->|sends| B[Office]"), "select {select}: no source in:\n{sent}");
        assert!(!sent.contains('├'), "select {select}: the drawing was sent:\n{sent}");
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn a_search_finds_mermaid_source_and_shows_it_until_it_is_cleared() {
    let (root, mut app, _) = diagram_app("diagram-search", FLOW);
    type_keys(&mut app, "g/-->|");
    key(&mut app, KeyCode::Enter);
    let found = draw(&mut app, 100, 40);
    assert!(shows_source(&found) && found.contains("1/1"), "the match is not shown:\n{found}");

    key(&mut app, KeyCode::Esc);
    let cleared = draw(&mut app, 100, 40);
    assert!(cleared.contains("│ Phone ├"), "the drawing did not come back:\n{cleared}");
    let _ = std::fs::remove_dir_all(&root);
}

/// No drawing means today's code block, and the key says why there is none.
#[test]
fn a_diagram_that_cannot_be_drawn_stays_its_source() {
    let wide = "flowchart LR\n  Phone --> Queue --> Service --> Worker --> Database --> Archive --> Report";
    for (source, line, why) in [
        ("flowchart LR\n  A[Unclosed --> B{", "A[Unclosed --> B{", "can\u{2019}t draw this diagram"),
        ("pie title Pets\n  \"Dogs\" : 3", "\"Dogs\" : 3", "can\u{2019}t draw this diagram"),
        ("not mermaid at all", "not mermaid at all", "can\u{2019}t draw this diagram"),
        (wide, "Database --> Archive", "columns and the text has"),
    ] {
        let (root, mut app, _) = diagram_app("diagram-fallback", source);
        let before = draw(&mut app, 100, 40);
        assert!(before.contains("▐ ") && before.contains(line), "no code block for {source:?}:\n{before}");
        press(&mut app, 'T');
        let after = draw(&mut app, 160, 40);
        assert!(after.contains(line) && after.contains(why), "no reason for {source:?}:\n{after}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
