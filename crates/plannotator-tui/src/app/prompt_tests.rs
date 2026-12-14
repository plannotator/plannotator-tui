//! The prompt each reply answers: a dimmed second line in the picker, and a quote above the
//! reply that is never part of the reviewed document.

#![allow(clippy::expect_used, clippy::indexing_slicing, reason = "tests assert by panicking")]

use std::sync::atomic::{AtomicUsize, Ordering};

use plannotator_tui_hosts::{Message, Reply, Role};
use plannotator_tui_schema::Kind;
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};

use super::review_test_support::{RecordingDelivery, draw};
use super::{App, Mode};

const LONG_PROMPT: &str = "The tests fail now:\n\n```\nFAIL test/delivery.test.ts\n  x retries a 502\n  x gives up after 5 attempts\n```\n\nFix them without making them slow.";

fn reply(id: &str, text: &str, minute: u32, prompt: Option<&str>) -> Reply {
    Reply {
        message: Message {
            id: id.to_owned(),
            role: Role::Assistant,
            text: text.to_owned(),
            at: Some(format!("2026-08-28T12:{minute:02}:00.000Z")),
        },
        prompt: prompt.map(str::to_owned),
    }
}

/// Three replies, newest first: two answer one long prompt, the oldest a short one.
fn replies() -> Vec<Reply> {
    vec![
        reply("m3", "# Summary\n\nthe tests pass\n", 41, Some(LONG_PROMPT)),
        reply("m2", "Running the tests first.\n", 40, Some(LONG_PROMPT)),
        reply("m1", "# Summary\n\nmiddle message\n", 30, Some("Add retries to sendWebhook.")),
    ]
}

/// A reply review over `replies`, isolated from the developer's data and recording sends.
fn reply_review(replies: Vec<Reply>) -> (App, RecordingDelivery) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let delivery = RecordingDelivery::default();
    let mut app = App::open_message(
        "claude",
        "/tmp/transcript.jsonl",
        None,
        replies,
        80,
        Box::new(delivery.clone()),
        false,
    )
    .expect("opens");
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    app.data_dir = std::env::temp_dir().join(format!("plannotator-tui-prompt-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&app.data_dir);
    app.clock_offset = 0;
    (app, delivery)
}

fn key(app: &mut App, code: KeyCode) {
    app.handle_event(&Event::Key(KeyEvent::from(code))).expect("key");
}

fn mouse(app: &mut App, kind: MouseEventKind, column: u16, row: u16) {
    app.handle_event(&Event::Mouse(MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE }))
        .expect("mouse");
}

fn rows(screen: &str) -> Vec<&str> {
    screen.lines().collect()
}

/// The screen row whose text contains `needle`.
fn row_of(screen: &str, needle: &str) -> u16 {
    rows(screen).iter().position(|row| row.contains(needle)).expect(needle) as u16
}

#[test]
fn the_picker_shows_the_start_of_each_replys_prompt_dimmed_under_it() {
    let (mut app, _) = reply_review(replies());
    assert_eq!(app.mode, Mode::Pick);
    let screen = draw(&mut app, 100, 30);
    let lines = rows(&screen);
    let oldest = usize::from(row_of(&screen, "12:30  # Summary"));
    assert!(lines[oldest + 1].contains("       Add retries to sendWebhook."), "{screen}");
    // A multi-line prompt reads as one line, cut to the picker's width.
    let newest = usize::from(row_of(&screen, "12:41  # Summary"));
    assert!(lines[newest + 1].contains("The tests fail now: ``` FAIL test/delivery.test.ts"), "{screen}");
    assert!(lines[newest + 1].trim_end().ends_with("\u{2026}\u{2502}"), "cut with an ellipsis: {screen}");
    // Replies in one turn share its prompt.
    let middle = usize::from(row_of(&screen, "12:40  Running the tests first."));
    assert_eq!(lines[middle + 1], lines[newest + 1]);
}

#[test]
fn a_click_on_a_replys_prompt_line_opens_that_reply() {
    let (mut app, _) = reply_review(replies());
    let screen = draw(&mut app, 100, 30);
    let prompt_line = row_of(&screen, "Add retries to sendWebhook.");
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 30, prompt_line);
    assert_eq!(app.mode, Mode::Browse);
    assert_eq!(app.open.doc.source, "# Summary\n\nmiddle message\n");
}

#[test]
fn two_line_rows_still_keep_the_picker_cursor_in_view() {
    let many: Vec<Reply> = (0..30)
        .map(|index| reply(&format!("m{index}"), &format!("reply {index}\n"), 0, Some("same prompt")))
        .collect();
    let (mut app, _) = reply_review(many);
    for _ in 0..20 {
        key(&mut app, KeyCode::Char('j'));
    }
    let screen = draw(&mut app, 80, 14);
    let (cursor, _) = app.geometry.pick_rows.iter().find(|(_, index)| *index == 20).expect("cursor drawn");
    assert_eq!(cursor.height, 2);
    assert!(rows(&screen)[usize::from(cursor.y)].contains("reply 20"), "{screen}");
    assert!(rows(&screen)[usize::from(cursor.y) + 1].contains("same prompt"), "{screen}");
    let inside = app.geometry.pick_rows.iter().all(|(rect, _)| rect.bottom() <= 13);
    assert!(inside, "every drawn row fits inside the box: {:?}", app.geometry.pick_rows);
}

#[test]
fn a_tiny_terminal_cuts_the_picker_to_the_screen() {
    for (width, height) in [(80, 1), (80, 3), (80, 5), (80, 8), (12, 8), (3, 2)] {
        let (mut app, _) = reply_review(replies());
        let screen = draw(&mut app, width, height);
        let inside = app.geometry.pick_rows.iter().all(|(rect, _)| rect.bottom() <= height);
        assert!(inside, "{width}x{height}: {:?}\n{screen}", app.geometry.pick_rows);
    }
    // Eight rows hold two replies with their prompts; five rows drop the prompt lines.
    let (mut app, _) = reply_review(replies());
    let screen = draw(&mut app, 80, 8);
    assert_eq!(app.geometry.pick_rows.len(), 2, "{screen}");
    assert!(screen.contains("The tests fail now"), "{screen}");
    let (mut app, _) = reply_review(replies());
    let screen = draw(&mut app, 80, 5);
    assert!(app.geometry.pick_rows.iter().all(|(rect, _)| rect.height == 1), "{screen}");
}

#[test]
fn wide_text_is_cut_inside_the_picker() {
    let prompt = "日本語のプロンプト🙂".repeat(20);
    let (mut app, _) = reply_review(vec![
        reply("m2", &format!("{}\n", "返信の最初の行🙂".repeat(20)), 41, Some(&prompt)),
        reply("m1", "older\n", 30, Some("a question")),
    ]);
    let screen = draw(&mut app, 60, 20);
    let newest = usize::from(row_of(&screen, "12:41"));
    for line in &rows(&screen)[newest..=newest + 1] {
        let cut = line.contains("\u{2026} \u{2502}") || line.contains("\u{2026}\u{2502}");
        assert!(cut, "cut with an ellipsis inside the box: {screen}");
    }
}

#[test]
fn a_host_without_prompts_keeps_one_line_rows() {
    let (mut app, _) = reply_review(vec![reply("m2", "newer\n", 41, None), reply("m1", "older\n", 30, None)]);
    let screen = draw(&mut app, 80, 20);
    assert!(app.geometry.pick_rows.iter().all(|(rect, _)| rect.height == 1));
    assert!(!screen.contains("no prompt"), "{screen}");
}

#[test]
fn a_reply_with_no_prompt_found_says_so_where_the_others_show_theirs() {
    let (mut app, _) =
        reply_review(vec![reply("m2", "newer\n", 41, Some("a question")), reply("m1", "older\n", 30, None)]);
    let screen = draw(&mut app, 80, 20);
    let older = usize::from(row_of(&screen, "12:30  older"));
    assert!(rows(&screen)[older + 1].contains("(no prompt in the transcript)"), "{screen}");
}

#[test]
fn the_reply_view_quotes_the_prompt_above_the_reply_cut_to_four_rows() {
    let (mut app, _) = reply_review(replies());
    key(&mut app, KeyCode::Esc);
    let screen = draw(&mut app, 80, 24);
    let lines = rows(&screen);
    let first = usize::from(row_of(&screen, "The tests fail now:"));
    assert_eq!(
        &lines[first..first + 4].iter().map(|row| row.trim()).collect::<Vec<_>>(),
        &[
            "\u{2502} The tests fail now:",
            "\u{2502} ```",
            "\u{2502} FAIL test/delivery.test.ts",
            "\u{2502} \u{2026} 4 more rows of the prompt, L shows them",
        ]
    );
    // The reply starts after a blank row, and the document's first row is its first line.
    assert_eq!(lines[first + 4].trim(), "");
    assert_eq!(app.geometry.doc.y, first as u16 + 5);
    assert!(lines[first + 5].contains("Summary"), "{screen}");
}

#[test]
fn the_quoted_prompt_follows_the_reply_the_picker_opens() {
    let (mut app, _) = reply_review(replies());
    key(&mut app, KeyCode::End);
    key(&mut app, KeyCode::Enter);
    let screen = draw(&mut app, 80, 24);
    assert!(screen.contains("\u{2502} Add retries to sendWebhook."), "{screen}");
    assert!(!screen.contains("The tests fail now"), "{screen}");
}

#[test]
fn a_selection_maps_to_the_reply_and_the_prompt_is_never_sent() {
    let (mut app, delivery) = reply_review(replies());
    key(&mut app, KeyCode::End);
    key(&mut app, KeyCode::Enter);
    let screen = draw(&mut app, 80, 24);

    // Pressing on the prompt selects nothing: it is not in the document.
    let prompt_row = row_of(&screen, "Add retries to sendWebhook.");
    let x = app.geometry.doc.x;
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), x + 2, prompt_row);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), x + 6, prompt_row);
    assert!(app.pending.is_none(), "no selection on the prompt");

    // A drag over "middle" selects exactly that word of the reply.
    let y = row_of(&screen, "middle message");
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), x, y);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), x + 5, y);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), x + 5, y);
    let range = app.pending.as_ref().map(|pending| pending.range.clone()).expect("a selection");
    assert_eq!(app.open.doc.source.get(range), Some("middle"));

    key(&mut app, KeyCode::Esc);
    app.add_block_annotation(1, Kind::Comment, "why?".to_owned()).expect("annotate");
    key(&mut app, KeyCode::Char('E'));
    let calls = delivery.calls.borrow();
    assert_eq!(calls.len(), 1);
    assert!(calls[0].contains("(line 3)") && calls[0].contains("middle message"), "{}", calls[0]);
    assert!(!calls[0].contains("sendWebhook"), "the prompt is not feedback: {}", calls[0]);
    drop(calls);
    let _ = std::fs::remove_dir_all(&app.data_dir);
}

#[test]
fn a_short_pane_gives_every_row_to_the_reply() {
    let (mut app, _) = reply_review(replies());
    key(&mut app, KeyCode::Esc);
    let screen = draw(&mut app, 80, 8);
    assert!(!screen.contains("The tests fail now"), "{screen}");
}

/// The rows of the quoted prompt on `screen`, from the one holding `first` to the blank row.
fn quoted_rows<'a>(screen: &'a str, first: &str) -> Vec<&'a str> {
    let start = usize::from(row_of(screen, first));
    rows(screen)[start..].iter().map(|row| row.trim()).take_while(|row| !row.is_empty()).collect()
}

#[test]
fn full_prompt_shows_the_whole_prompt_and_a_second_press_shortens_it_again() {
    let (mut app, _) = reply_review(replies());
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Char('L'));
    let screen = draw(&mut app, 80, 24);
    assert_eq!(
        quoted_rows(&screen, "The tests fail now:"),
        [
            "\u{2502} The tests fail now:",
            "\u{2502} ```",
            "\u{2502} FAIL test/delivery.test.ts",
            "\u{2502}   x retries a 502",
            "\u{2502}   x gives up after 5 attempts",
            "\u{2502} ```",
            "\u{2502} Fix them without making them slow.",
        ]
    );
    assert_eq!(app.geometry.doc.y, row_of(&screen, "The tests fail now:") + 8, "the reply starts below it");

    key(&mut app, KeyCode::Char('L'));
    let screen = draw(&mut app, 80, 24);
    assert_eq!(quoted_rows(&screen, "The tests fail now:").len(), 4, "{screen}");
}

#[test]
fn the_whole_prompt_stays_shown_while_stepping_between_replies() {
    let (mut app, _) = reply_review(replies());
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Char('L'));
    key(&mut app, KeyCode::Char('['));
    let screen = draw(&mut app, 80, 24);
    assert!(app.open.doc.source.starts_with("Running the tests first."), "the older reply is open");
    assert_eq!(quoted_rows(&screen, "The tests fail now:").len(), 7, "{screen}");
}

#[test]
fn the_whole_prompt_still_leaves_the_reply_its_rows() {
    let (mut app, _) = reply_review(replies());
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Char('L'));
    let screen = draw(&mut app, 80, 14);
    let quoted = quoted_rows(&screen, "The tests fail now:");
    assert!(quoted.len() < 7, "cut to the room there is: {screen}");
    assert!(quoted.last().is_some_and(|row| row.ends_with("more rows of the prompt")), "{screen}");
    assert!(app.geometry.doc.height >= 6, "{screen}");
}

#[test]
fn full_prompt_does_nothing_on_a_reply_without_a_prompt() {
    let (mut app, _) =
        reply_review(vec![reply("m2", "newer\n", 41, None), reply("m1", "older\n", 30, Some("a question"))]);
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Char('L'));
    let screen = draw(&mut app, 80, 24);
    assert!(screen.contains("newer"), "{screen}");
    assert!(!screen.contains("a question"), "{screen}");
}
