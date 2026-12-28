//! Mermaid blocks as the reader meets them: drawn, switched with `T`, noted and searched on
//! their source, and left as code when there is no drawing.

#![allow(clippy::expect_used, reason = "tests assert by panicking")]

use std::path::PathBuf;
use std::time::Duration;

use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};

use super::App;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::style::Color;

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

/// A plan long enough to scroll: a diagram, forty paragraphs, the same diagram and an end.
fn long_plan(app: &mut App, root: &std::path::Path) {
    let text = (0..40).map(|n| format!("Paragraph {n}")).collect::<Vec<_>>().join("\n\n");
    let block = format!("```mermaid\n{FLOW}\n```\n\n");
    std::fs::write(root.join("docs/a.md"), format!("Intro\n\n{block}{text}\n\n{block}End\n"))
        .expect("document");
    reopen(app);
    draw(app, 100, 20);
}

fn drawing() -> Vec<String> {
    (0..12).map(|n| format!("\u{2500} drawn row {n}")).collect()
}

/// The document's rows, without the header and the footer around them.
fn body(screen: &str) -> Vec<&str> {
    screen.lines().skip(2).take(14).collect()
}

/// A drawing that comes late waits for its block to leave the screen, and the rows it then
/// adds above the view do not move the text in it.
#[test]
fn a_late_drawing_does_not_move_the_text_on_screen() {
    let (root, mut app, _) = file_app("diagram-late");
    long_plan(&mut app, &root);
    let answers = app.open.layout.answer_by_hand();
    let before = draw(&mut app, 100, 20);
    assert!(shows_source(&before), "the source does not show meanwhile:\n{before}");
    for answer in &answers {
        answer.send(Ok(drawing())).expect("someone waits for the drawing");
    }
    app.poll_background();
    let after = draw(&mut app, 100, 20);
    assert_eq!(body(&after), body(&before), "the text on screen moved");
    assert!(app.open.layout.shows_diagram(app.open.layout.blocks.len() - 2), "one out of sight is not drawn");
    assert!(!app.open.layout.is_drawing(), "still waiting for a drawing that came");

    app.scroll_by(30);
    let before = draw(&mut app, 100, 20);
    let (rows, scroll) = (app.open.layout.total_rows, app.scroll);
    assert!(app.poll_background(), "the drawing did not land once its block was off screen");
    let after = draw(&mut app, 100, 20);
    assert!(app.open.layout.shows_diagram(1), "the held drawing is not shown");
    assert!(app.open.layout.total_rows > rows && app.scroll > scroll, "the drawing added no rows above");
    assert_eq!(body(&after), body(&before), "the text on screen moved");
    let _ = std::fs::remove_dir_all(&root);
}

/// With the cursor out, a drawing cannot be placed, so the event loop is not kept awake for
/// it; it lands once the cursor is put away.
#[test]
fn a_drawing_waits_for_the_cursor_without_hurrying_the_event_loop() {
    let (root, mut app, _) = file_app("diagram-cursor");
    long_plan(&mut app, &root);
    let answers = app.open.layout.answer_by_hand();
    assert!(app.background_pending(), "the loop does not wait for the drawing");
    press(&mut app, 'i');
    assert!(app.roam, "no cursor");
    assert!(!app.background_pending(), "the loop hurries for a drawing it cannot place");
    for answer in &answers {
        answer.send(Ok(drawing())).expect("someone waits for the drawing");
    }
    app.poll_background();
    let last = app.open.layout.blocks.len() - 2;
    assert!(!app.open.layout.shows_diagram(last), "rows changed under the cursor");

    key(&mut app, KeyCode::Esc);
    assert!(app.background_pending(), "the drawing is forgotten");
    app.poll_background();
    assert!(app.open.layout.shows_diagram(last), "the drawing did not land");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_cursor_stays_on_text_when_the_last_block_gets_shorter() {
    let (root, mut app, _) = file_app("diagram-shorter");
    std::fs::write(root.join("docs/a.md"), format!("Intro\n\n```mermaid\n{FLOW}\n```\n")).expect("document");
    reopen(&mut app);
    draw(&mut app, 100, 40);
    for answer in app.open.layout.answer_by_hand() {
        answer.send(Ok(drawing())).expect("someone waits for the drawing");
    }
    app.open.layout.settle_diagrams(Duration::ZERO);
    app.cursor = (app.open.layout.total_rows - 1, 12);
    let rows = app.open.layout.total_rows;
    app.reveal_source(Some(1));
    assert!(app.open.layout.total_rows < rows, "the source is not shorter than the drawing");
    let row = app.open.layout.row(app.cursor.0).expect("the cursor is on a row");
    assert!(app.cursor.1 < row.cells.len(), "the cursor is past the end of its row");
    let _ = std::fs::remove_dir_all(&root);
}

/// The tint tells words from lines by a mark on the words, not by any colour, so it holds
/// in a theme that gives both the same one.
#[test]
fn a_note_on_a_drawing_tints_its_words_and_not_its_lines() {
    let (root, mut app, _) = diagram_app("diagram-tint", FLOW);
    type_keys(&mut app, "cWhich office?");
    key(&mut app, KeyCode::Enter);
    let mut terminal = Terminal::new(TestBackend::new(100, 40)).expect("terminal");
    terminal.draw(|frame| app.draw(frame)).expect("draw");
    let doc = app.geometry.doc;
    let backgrounds = |wanted: &str| -> Vec<Color> {
        let buffer = terminal.backend().buffer();
        let cells = doc.positions().filter_map(|at| buffer.cell(at));
        cells.filter(|cell| wanted.contains(cell.symbol())).map(|cell| cell.bg).collect()
    };
    let (words, lines) = (backgrounds("Ph"), backgrounds("\u{2502}\u{251c}\u{2500}"));
    let tint = crate::theme::palette().comment_bg;
    assert!(words.contains(&tint), "no word is tinted: {words:?}");
    assert!(!lines.is_empty() && !lines.contains(&tint), "a line is tinted: {lines:?}");
    let _ = std::fs::remove_dir_all(&root);
}

/// `T` holds for the diagram, not for the layout: a reload and a new cut of the document
/// lay it out again.
#[test]
fn a_diagram_switched_to_its_source_stays_so_after_a_reload_and_a_recut() {
    let (root, mut app, _) = diagram_app("diagram-kept", FLOW);
    press(&mut app, 'T');
    let path = root.join("docs/a.md");
    let text = std::fs::read_to_string(&path).expect("document");
    std::fs::write(&path, format!("New first line\n\n- one\n- two\n\n{text}")).expect("document");
    app.reload().expect("reload");
    let reloaded = draw(&mut app, 100, 40);
    assert!(reloaded.contains("New first line") && shows_source(&reloaded), "after a reload:\n{reloaded}");

    app.select_block(1);
    let blocks = app.open.doc.blocks.len();
    press(&mut app, 'J');
    assert_ne!(app.open.doc.blocks.len(), blocks, "the list was not cut again");
    let recut = draw(&mut app, 100, 40);
    assert!(shows_source(&recut), "after a new cut:\n{recut}");
    let _ = std::fs::remove_dir_all(&root);
}
