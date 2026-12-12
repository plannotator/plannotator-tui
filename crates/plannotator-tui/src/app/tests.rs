//! Behaviour of the header's Send button and the quit confirmation, drawn into a
//! `TestBackend` the way the `--snapshot` CLI does.

#![allow(clippy::expect_used, clippy::indexing_slicing, reason = "tests assert by panicking")]

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use plannotator_tui_schema::{DocumentSource, Kind, Provenance};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};

use super::send::SendState;
use super::{App, Mode};
use crate::delivery::{Delivery, Discard, HerdrAgent};

/// A fresh, empty data directory for one test. `App::open` resolves the real one, and a
/// successful send archives into it, so every app under test is pointed here instead:
/// nothing a test does may reach the developer's own Plannotator data.
fn scratch_data_dir() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("plannotator-tui-app-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch data dir");
    dir
}

/// A transient source: the app runs exactly as it does on a file, but nothing is written
/// to the Plannotator data directory. "Plan" draws on row 1 and its title rule on row 2,
/// so "first thing" is on row 4.
fn app(delivery: Box<dyn Delivery>) -> App {
    let source =
        DocumentSource::new("# Plan\n\nfirst thing\n".to_owned(), "plan.md", true, Provenance::Stdin);
    let mut app = App::open(source, 60, delivery).expect("app opens");
    app.data_dir = scratch_data_dir();
    app
}

/// `App::open_message` on `candidates()`, isolated like `app`.
fn message_app(session_id: Option<&str>, delivery: Box<dyn Delivery>) -> App {
    opened_message_app(session_id, delivery, false)
}

/// `message_app`, with `newest` as `plannotator-tui last --newest` passes it.
fn opened_message_app(session_id: Option<&str>, delivery: Box<dyn Delivery>, newest: bool) -> App {
    let mut app =
        App::open_message("claude", "/tmp/transcript.jsonl", session_id, candidates(), 60, delivery, newest)
            .expect("opens");
    app.data_dir = scratch_data_dir();
    app
}

/// Send the open message review through `Discard` and return the archive's one record.
fn archived_message_review(app: &mut App) -> serde_json::Value {
    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Esc))).expect("esc");
    app.add_block_annotation(0, Kind::Comment, "x".to_owned()).expect("annotation");
    app.send_feedback().expect("send");
    assert_eq!(app.send_state, SendState::Sent);
    let index = app.data_dir.join("feedback").join(&app.project).join("index.jsonl");
    let text = std::fs::read_to_string(&index).expect("index written under the test's data dir");
    serde_json::from_str(text.trim()).expect("one json record")
}

#[test]
fn a_message_review_archives_the_session_id_and_the_transcript_path_separately() {
    let id = "01a04583-a848-7b21-a890-f3ed0c9fef05";
    let mut app = message_app(Some(id), Box::new(Discard));
    let record = archived_message_review(&mut app);
    assert_eq!(record["surface"], "annotate-last");
    assert_eq!(record["target"]["agent"]["host"], "claude-code");
    assert_eq!(record["target"]["agent"]["session"], id);
    assert_eq!(record["target"]["agent"]["transcript"], "/tmp/transcript.jsonl");
}

#[test]
fn a_message_review_without_a_session_id_archives_only_the_transcript_path() {
    let mut app = message_app(None, Box::new(Discard));
    let record = archived_message_review(&mut app);
    assert!(record["target"]["agent"].get("session").is_none(), "no id means no session, never the path");
    assert_eq!(record["target"]["agent"]["transcript"], "/tmp/transcript.jsonl");
}

fn agent() -> Box<dyn Delivery> {
    Box::new(HerdrAgent::new(PathBuf::from("/nonexistent/herdr"), "w1:p1".into(), Some("claude".into())))
}

/// One frame, as one string per screen row.
fn draw(app: &mut App) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(80, 20)).expect("terminal");
    terminal.draw(|frame| app.draw(frame)).expect("draw");
    let buffer = terminal.backend().buffer();
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .filter_map(|x| buffer.cell((x, y)))
                .map(|c| c.symbol().to_owned())
                .collect()
        })
        .collect()
}

fn row(rows: &[String], index: usize) -> &str {
    rows.get(index).map_or("", String::as_str)
}

#[test]
fn the_header_draws_the_send_button_and_records_where_it_is() {
    let mut app = app(agent());
    app.add_block_annotation(0, Kind::Comment, "x".to_owned()).expect("annotation");
    let rows = draw(&mut app);
    let header = row(&rows, 0);
    assert!(header.contains("Send 1 to claude in w1:p1 ▸"), "header was {header:?}");
    let rect = app.geometry.send_button.expect("button rect recorded");
    assert_eq!(rect.y, 0);
    assert_eq!(rect.right(), 80, "the button sits on the right edge");
    app.send_state = SendState::Sent;
    let rows = draw(&mut app);
    assert!(row(&rows, 0).ends_with("Sent ✓ ▸ claude in w1:p1 "), "header was {:?}", row(&rows, 0));
}

#[test]
fn clicking_the_send_button_sends() {
    let mut app = app(Box::new(Discard));
    app.add_block_annotation(0, Kind::Comment, "x".to_owned()).expect("annotation");
    draw(&mut app);
    let rect = app.geometry.send_button.expect("button rect recorded");
    let click = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: rect.x + rect.width / 2,
        row: rect.y,
        modifiers: KeyModifiers::NONE,
    });
    app.handle_event(&click).expect("click");
    assert_eq!(app.send_state, SendState::Sent);
    let index = app.data_dir.join("feedback").join(&app.project).join("index.jsonl");
    assert!(index.is_file(), "the send was archived under the test's own data dir");
}

#[test]
fn quitting_with_unsent_feedback_asks_before_it_quits() {
    let mut app = app(agent());
    app.add_block_annotation(0, Kind::Comment, "x".to_owned()).expect("annotation");
    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Char('q')))).expect("q");
    assert_eq!(app.mode, Mode::ConfirmQuit);
    assert!(!app.quit, "the question is asked instead of quitting");
    let rows = draw(&mut app);
    let footer = row(&rows, 19);
    assert!(footer.contains("before quitting? y send · n quit · esc cancel"), "footer was {footer:?}");
    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Char('n')))).expect("n");
    assert!(app.quit, "n quits without sending");
    assert_eq!(app.send_state, SendState::Ready, "nothing was sent");
}

#[test]
fn clear_all_asks_first_and_only_yes_clears_the_document() {
    let mut app = app(Box::new(Discard));
    app.add_block_annotation(0, Kind::Comment, "first".to_owned()).expect("annotation");
    app.add_block_annotation(1, Kind::LooksGood, String::new()).expect("annotation");
    let press = |app: &mut App, c| app.handle_event(&Event::Key(KeyEvent::from(c))).expect("key");

    press(&mut app, KeyCode::Char('X'));
    assert_eq!(app.mode, Mode::ConfirmClearAll);
    let rows = draw(&mut app);
    let footer = row(&rows, 19);
    assert!(
        footer.contains("clear all 2 annotation(s) on current document? y clear · n cancel"),
        "{footer:?}"
    );
    // Enter is not an answer: a slip followed by Enter must not wipe every note.
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.mode, Mode::ConfirmClearAll);
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(app.mode, Mode::Browse);
    assert_eq!(app.open.store.len(), 2, "n keeps every note");
    press(&mut app, KeyCode::Char('X'));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.open.store.len(), 2, "esc keeps every note");

    press(&mut app, KeyCode::Char('X'));
    press(&mut app, KeyCode::Char('y'));
    assert_eq!(app.mode, Mode::Browse);
    assert_eq!(app.open.store.len(), 0);
    assert_eq!(app.status.as_deref(), Some("cleared 2 annotation(s) on current document"));

    press(&mut app, KeyCode::Char('X'));
    assert_eq!(app.mode, Mode::Browse, "nothing to clear, nothing to ask");
}

/// Three replies with no prompts, as a host that gives none reads.
fn candidates() -> Vec<plannotator_tui_hosts::Reply> {
    use plannotator_tui_hosts::{Message, Reply, Role};
    let message = |id: &str, text: &str, at: &str| Reply {
        message: Message {
            id: id.to_owned(),
            role: Role::Assistant,
            text: text.to_owned(),
            at: Some(at.to_owned()),
        },
        prompt: None,
    };
    vec![
        message("m3", "# Third\n\nnewest message\n", "2026-08-28T12:41:00.000Z"),
        message("m2", "# Second\n\nmiddle message\n", "2026-08-28T12:38:00.000Z"),
        message("m1", "# First\n\noldest message\n", "2026-08-28T12:30:00.000Z"),
    ]
}

#[test]
fn the_picker_lists_newest_first_and_opens_the_chosen_message() {
    let mut app = message_app(None, Box::new(Discard));
    app.clock_offset = 0;
    assert_eq!(app.mode, Mode::Pick, "more than one candidate asks which");
    let rows = draw(&mut app);
    let listed: Vec<&str> = rows.iter().map(String::as_str).filter(|r| r.contains("12:")).collect();
    assert_eq!(listed.len(), 3, "{rows:?}");
    assert!(listed[0].contains("12:41  # Third"), "{:?}", listed[0]);
    assert!(listed[2].contains("12:30  # First"), "{:?}", listed[2]);

    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Char('j')))).expect("j");
    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Enter))).expect("enter");
    assert_eq!(app.mode, Mode::Browse);
    assert_eq!(app.open.doc.source, "# Second\n\nmiddle message\n");
    assert!(app.open.store.is_transient(), "a message is never written to disk");
    app.add_block_annotation(0, Kind::Comment, "x".to_owned()).expect("annotate");
    assert!(app.open.store.is_transient());
}

#[test]
fn a_status_leads_the_footer_so_a_narrow_pane_cannot_truncate_it_away() {
    let mut app = message_app(None, Box::new(Discard));
    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Esc))).expect("esc");
    app.set_status("no session id from Herdr, showing the newest transcript for this folder".to_owned());
    let rows = draw(&mut app);
    let footer = row(&rows, rows.len() - 1);
    assert!(footer.trim_start().starts_with("no session id from Herdr"), "footer was {footer:?}");
    // At 80 columns the whole status is still there: the key help gives up its columns.
    assert!(
        footer.contains("no session id from Herdr, showing the newest transcript for this folder"),
        "footer was {footer:?}"
    );
}

#[test]
fn a_config_that_did_not_load_is_said_in_the_footer_ahead_of_the_screens_own_status() {
    let path = scratch_data_dir().join("config.toml");
    std::fs::create_dir_all(path.parent().expect("dir")).expect("dir");
    std::fs::write(&path, "[ui]\ncopy_on_select = false\n[review]\ntab_width = 99\n").expect("write");
    let (_, notice) = crate::config::Config::load_for_screen(&path);
    let mut app = app(Box::new(Discard));
    app.set_status("comment saved".to_owned());
    app.add_notice(notice.expect("a notice"));
    let rows = draw_sized(&mut app, 200, 20);
    let footer = row(&rows, 19);
    assert!(footer.trim_start().starts_with("config not loaded: tab_width 99 is out of range"), "{footer:?}");
    assert!(
        footer.contains("; using defaults (") && footer.contains("config.toml) \u{b7} comment saved"),
        "{footer:?}"
    );
}

#[test]
fn a_status_leads_the_footer_and_the_name_counters_and_key_help_stay() {
    let mut app = app(Box::new(Discard));
    app.add_block_annotation(0, Kind::Comment, "x".to_owned()).expect("annotation");
    app.set_status("comment saved".to_owned());
    let rows = draw_sized(&mut app, 140, 20);
    let footer = row(&rows, 19);
    assert!(
        footer.trim_start().starts_with("comment saved · plan.md · 1 annotations · block 1/"),
        "footer was {footer:?}"
    );
    let help = row(&rows, 18);
    assert!(help.trim_end().ends_with("· q quit"), "key help is still drawn: {help:?}");
    // Once the status is cleared the same line continues with the name.
    app.status = None;
    let rows = draw_sized(&mut app, 140, 20);
    let footer = row(&rows, 19);
    assert!(footer.trim_start().starts_with("plan.md · 1 annotations · block 1/"), "footer was {footer:?}");
}

#[test]
fn escaping_the_picker_keeps_the_newest_message() {
    let mut app = message_app(None, Box::new(Discard));
    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Esc))).expect("esc");
    assert_eq!(app.mode, Mode::Browse);
    assert_eq!(app.open.doc.source, "# Third\n\nnewest message\n");
    assert_eq!(app.open.source.name, "claude · last message");
    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Char('p')))).expect("p");
    assert_eq!(app.mode, Mode::Pick, "p reopens the picker");
}

#[test]
fn newest_opens_the_newest_reply_and_leaves_the_picker_on_p() {
    let mut app = opened_message_app(None, Box::new(Discard), true);
    assert_eq!(app.mode, Mode::Browse, "--newest has nothing to ask");
    assert_eq!(app.open.doc.source, "# Third\n\nnewest message\n");
    assert_eq!(app.candidates.len(), 3, "the other replies are still there to pick from");

    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Char('p')))).expect("p");
    assert_eq!(app.mode, Mode::Pick, "p opens the picker that was never shown");
    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Char('j')))).expect("j");
    assert_eq!(app.open.doc.source, "# Second\n\nmiddle message\n");
    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Esc))).expect("esc");
    assert_eq!(app.mode, Mode::Browse);
    assert_eq!(app.open.doc.source, "# Third\n\nnewest message\n", "esc returns to what was open");
}

#[test]
fn the_picker_scrolls_to_keep_the_cursor_in_view() {
    let mut app = picker_of_replies(30);
    for _ in 0..20 {
        app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Char('j')))).expect("j");
    }
    let rows = draw_sized(&mut app, 80, 14);
    let drawn = |app: &App, wanted: usize| {
        app.geometry.pick_rows.iter().find(|(_, index)| *index == wanted).map(|(rect, _)| *rect)
    };
    let cursor = drawn(&app, 20).expect("cursor row drawn");
    assert!(row(&rows, usize::from(cursor.y)).contains("reply 20"), "{rows:#?}");
    // A row above the cursor, so a click that opened the cursor's message would fail.
    let above = drawn(&app, 15).expect("rows above the cursor drawn too");
    click(&mut app, MouseEventKind::Down(MouseButton::Left), above.x, above.y);
    assert_eq!(app.mode, Mode::Browse);
    assert_eq!(app.open.doc.source, "reply 15\n");
}

/// A picker over `count` replies, `reply 0` the newest.
fn picker_of_replies(count: usize) -> App {
    use plannotator_tui_hosts::{Message, Reply, Role};
    let messages: Vec<Reply> = (0..count)
        .map(|index| Reply {
            message: Message {
                id: format!("m{index}"),
                role: Role::Assistant,
                text: format!("reply {index}\n"),
                at: Some("2026-08-28T12:00:00.000Z".to_owned()),
            },
            prompt: None,
        })
        .collect();
    let mut app =
        App::open_message("claude", "/tmp/transcript.jsonl", None, messages, 60, Box::new(Discard), false)
            .expect("opens");
    app.data_dir = scratch_data_dir();
    app
}

#[test]
fn page_keys_move_the_picker_half_a_list_and_home_and_end_to_either_end() {
    let mut app = picker_of_replies(30);
    draw_sized(&mut app, 80, 14);
    let page = app.geometry.pick_rows.len() / 2;
    assert!(page > 1, "the list shows a few rows");
    let mut press = |code: KeyCode| {
        app.handle_event(&Event::Key(KeyEvent::from(code))).expect("key");
        (app.pick_cursor, app.open.doc.source.clone())
    };
    assert_eq!(press(KeyCode::PageDown), (page, format!("reply {page}\n")), "the preview follows");
    assert_eq!(press(KeyCode::PageUp).0, 0);
    assert_eq!(press(KeyCode::End), (29, "reply 29\n".to_owned()));
    assert_eq!(press(KeyCode::PageDown).0, 29, "paging stops at the oldest");
    assert_eq!(press(KeyCode::Home).0, 0);
}

#[test]
fn moving_the_picker_cursor_previews_that_message() {
    let mut app = message_app(None, Box::new(Discard));
    assert_eq!(app.open.doc.source, "# Third\n\nnewest message\n", "the newest opens behind the picker");

    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Char('j')))).expect("j");

    assert_eq!(app.mode, Mode::Pick, "previewing does not leave the picker");
    assert_eq!(app.open.doc.source, "# Second\n\nmiddle message\n", "the document follows the cursor");
}

#[test]
fn previewing_away_and_back_keeps_annotations() {
    let mut app = message_app(None, Box::new(Discard));
    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Esc))).expect("esc");
    app.add_block_annotation(0, Kind::Comment, "keep me".to_owned()).expect("annotate");
    assert_eq!(app.open.store.placed().len(), 1);

    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Char('p')))).expect("p");
    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Char('j')))).expect("j");
    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Char('k')))).expect("k");

    assert_eq!(app.open.doc.source, "# Third\n\nnewest message\n", "back where we started");
    assert_eq!(app.open.store.placed().len(), 1, "a reply review only holds annotations in memory");
}

/// A folder of `count` Markdown files named `f00.md`, `f01.md`, … in a fresh temp dir.
fn folder(count: usize) -> PathBuf {
    let root = std::env::temp_dir().join(format!("plannotator-tui-folder-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    for i in 0..count {
        std::fs::write(root.join(format!("f{i:02}.md")), format!("# File {i}\n")).expect("write");
    }
    root
}

/// One frame at `width` × `height`, as one string per screen row.
fn draw_sized(app: &mut App, width: u16, height: u16) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("terminal");
    terminal.draw(|frame| app.draw(frame)).expect("draw");
    let buffer = terminal.backend().buffer();
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .filter_map(|x| buffer.cell((x, y)))
                .map(|c| c.symbol().to_owned())
                .collect()
        })
        .collect()
}

fn click(app: &mut App, kind: MouseEventKind, column: u16, row: u16) {
    app.handle_event(&Event::Mouse(MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE }))
        .expect("mouse");
}

fn blank(rows: &[String], columns: std::ops::Range<usize>) -> bool {
    rows.iter().all(|row| row.chars().skip(columns.start).take(columns.len()).all(|c| c == ' '))
}

#[test]
fn a_centered_app_leaves_both_margins_blank_and_its_buttons_still_click() {
    let mut app = app(Box::new(Discard));
    app.ui.horizontal_margin = 4;
    app.ui.max_width = 120;
    app.add_block_annotation(0, Kind::Comment, "centered comment".to_owned()).expect("annotation");
    let rows = draw_sized(&mut app, 180, 20);
    assert!(blank(&rows, 0..30) && blank(&rows, 150..180), "{rows:#?}");
    assert_eq!(app.geometry.doc.x, 32);
    let send = app.geometry.send_button.expect("send button");
    assert_eq!(send.right(), 150);
    click(&mut app, MouseEventKind::Down(MouseButton::Left), send.x + send.width / 2, send.y);
    assert_eq!(app.send_state, SendState::Sent);
}

#[test]
fn margins_yield_before_the_app_drops_below_80_columns_and_default_to_none() {
    let mut app = app(Box::new(Discard));
    app.ui.doc_width = 0;
    draw_sized(&mut app, 180, 20);
    assert_eq!(app.geometry.doc.x, 2, "full width without a reading column");
    app.ui.horizontal_margin = 4;
    app.ui.max_width = 120;
    for (width, left, viewport_width) in [(180, 30, 120), (100, 4, 92), (84, 2, 80), (60, 0, 60)] {
        draw_sized(&mut app, width, 20);
        let area = app.viewport(ratatui::layout::Rect::new(0, 0, width, 20));
        assert_eq!((area.x, area.width), (left, viewport_width), "terminal {width}");
        assert_eq!(app.geometry.doc.x, left + 2);
        assert_eq!(app.open.layout.width, usize::from(app.geometry.doc.width));
    }
}

#[test]
fn doc_width_is_a_reading_column_centred_in_what_the_rail_leaves() {
    let mut app = app(Box::new(Discard));
    app.notes_rail = crate::notes_rail::NotesRail::new(crate::notes_rail::RailStart::Shown);
    app.ui.doc_width = 100;
    // (terminal, column, left margin): the cap holds when wide, centred between the gutter
    // and the rail; when narrow the rail keeps its width and the column absorbs the shortfall.
    for (width, column, margin) in [(250, 100, 55), (140, 100, 0), (120, 81, 0), (90, 59, 0)] {
        draw_sized(&mut app, width, 20);
        let doc = app.geometry.doc;
        assert_eq!((doc.x, doc.width), (margin + 2, column), "terminal {width}");
        assert_eq!(app.open.layout.width, usize::from(column));
        let rail = width - if width < 100 { 28 } else { 36 };
        let spare = rail - 1 - doc.right();
        assert!(spare.abs_diff(margin) <= 1, "terminal {width}: {margin} left, {spare} right");
    }
    app.ui.doc_width = 0;
    draw_sized(&mut app, 250, 20);
    assert_eq!(app.geometry.doc.width, 250 - 2 - 1 - 36, "zero takes every column the rail leaves");
}

#[test]
fn the_reading_column_widens_and_narrows_by_eight_from_what_is_on_screen() {
    let mut app = app(Box::new(Discard));
    app.notes_rail = crate::notes_rail::NotesRail::new(crate::notes_rail::RailStart::Shown);
    draw_sized(&mut app, 250, 20);
    assert_eq!(app.open.layout.width, usize::from(crate::config::DOC_WIDTH));
    press_char(&mut app, '>');
    draw_sized(&mut app, 250, 20);
    assert_eq!(app.open.layout.width, 88);
    press_char(&mut app, '<');
    press_char(&mut app, '<');
    draw_sized(&mut app, 250, 20);
    assert_eq!(app.open.layout.width, 72);
    // At 120 columns the rail leaves 81: narrowing starts from those, not from a wider cap.
    app.ui.doc_width = 200;
    draw_sized(&mut app, 120, 20);
    press_char(&mut app, '<');
    draw_sized(&mut app, 120, 20);
    assert_eq!(app.open.layout.width, 73);
    for _ in 0..20 {
        press_char(&mut app, '<');
    }
    draw_sized(&mut app, 120, 20);
    assert_eq!(app.open.layout.width, 20, "the column stops at twenty");
}

#[test]
fn a_doc_width_that_does_not_bind_keeps_the_layout_down_to_the_narrowest_pane() {
    let mut app = app(Box::new(Discard));
    for doc_width in [0, 100] {
        app.ui.doc_width = doc_width;
        let rows = draw_sized(&mut app, 12, 10);
        // Too narrow for the gutter: the text takes every column, as it did before `[ui]`.
        assert_eq!((app.geometry.doc.x, app.geometry.doc.width), (0, 12), "doc_width {doc_width}: {rows:#?}");
    }
}

#[test]
fn popups_stay_inside_the_centered_app() {
    let mut app = app(Box::new(Discard));
    app.ui.horizontal_margin = 4;
    app.ui.max_width = 80;
    for mode in [Mode::Compose, Mode::ReviewMenu, Mode::Archive] {
        app.mode = mode;
        let rows = draw_sized(&mut app, 180, 20);
        assert!(blank(&rows, 0..50) && blank(&rows, 130..180), "{rows:#?}");
    }
}

#[test]
fn a_mouse_selection_in_a_centered_app_selects_the_text_under_the_pointer() {
    let mut app = app(Box::new(Discard));
    app.ui.horizontal_margin = 4;
    app.ui.max_width = 120;
    draw_sized(&mut app, 180, 20);
    let doc = app.geometry.doc;
    click(&mut app, MouseEventKind::Down(MouseButton::Left), doc.x, doc.y);
    click(&mut app, MouseEventKind::Drag(MouseButton::Left), doc.x + 3, doc.y);
    click(&mut app, MouseEventKind::Up(MouseButton::Left), doc.x + 3, doc.y);
    let pending = app.pending.as_ref().expect("selection");
    assert_eq!(&app.open.doc.source[pending.range.clone()], "Plan");
}

fn open_path(app: &App) -> String {
    match &app.open.source.provenance {
        Provenance::File { path } => path.file_name().expect("name").to_string_lossy().into_owned(),
        _ => String::new(),
    }
}

#[test]
fn the_tree_scrolls_to_keep_the_cursor_visible_and_hit_tests_through_the_offset() {
    let root = folder(30);
    let mut app = App::open_folder(&root, 100, Box::new(Discard)).expect("folder opens");
    app.data_dir = scratch_data_dir();
    // 140 columns shows the tree; 20 rows leaves 18 for the body (header + footer).
    draw_sized(&mut app, 140, 20);
    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Tab))).expect("tab");
    for _ in 0..25 {
        app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Char('j')))).expect("j");
    }
    assert_eq!(app.tree_cursor, 25);
    let rows = draw_sized(&mut app, 140, 20);
    assert_eq!(app.tree_scroll, 8, "the window slides so row 25 is the last visible row");
    assert!(row(&rows, 1).contains("f08.md"), "first drawn tree row was {:?}", row(&rows, 1));
    assert!(row(&rows, 18).contains("f25.md"), "last drawn tree row was {:?}", row(&rows, 18));
    let tree_pane: Vec<String> = rows[1..=18].iter().map(|r| r.chars().take(28).collect()).collect();
    assert!(!tree_pane.iter().any(|r| r.contains("f00.md")), "tree pane was {tree_pane:#?}");

    // Clicking the third visible row opens the file at scroll + 2, not row 2.
    let click = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 2,
        row: 3,
        modifiers: KeyModifiers::NONE,
    });
    app.handle_event(&click).expect("click");
    assert_eq!(app.tree_cursor, 10);
    assert_eq!(open_path(&app), "f10.md");

    // Moving back up pulls the window with the cursor.
    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Tab))).expect("tab");
    for _ in 0..5 {
        app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Char('k')))).expect("k");
    }
    draw_sized(&mut app, 140, 20);
    assert_eq!((app.tree_cursor, app.tree_scroll), (5, 5));

    // The wheel over the tree scrolls the tree, not the document, and leaves the cursor alone.
    let wheel = Event::Mouse(MouseEvent {
        kind: MouseEventKind::ScrollDown,
        column: 2,
        row: 5,
        modifiers: KeyModifiers::NONE,
    });
    app.handle_event(&wheel).expect("wheel");
    assert_eq!((app.tree_cursor, app.tree_scroll, app.scroll), (5, 8, 0));
    // Wheel scrolling is clamped to the last full window of rows.
    for _ in 0..20 {
        app.handle_event(&wheel).expect("wheel");
    }
    assert_eq!(app.tree_scroll, 12, "30 rows in 18 lines: the window stops at 12");
    let rows = draw_sized(&mut app, 140, 20);
    assert!(row(&rows, 18).contains("f29.md"), "last tree row was {:?}", row(&rows, 18));
    std::fs::remove_dir_all(&root).expect("cleanup");
}

fn key(code: KeyCode, modifiers: KeyModifiers) -> Event {
    Event::Key(KeyEvent::new(code, modifiers))
}

fn click_at(column: u16, row: u16) -> Event {
    Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

#[test]
fn double_clicking_a_block_offers_the_toolbar_for_the_whole_block() {
    let mut app = app(Box::new(Discard));
    draw(&mut app);
    // "first thing" is the second block, on row 4; single click starts a selection, not a toolbar.
    let (col, row) = (5, 4);
    app.handle_event(&click_at(col, row)).expect("first click");
    let rows = draw(&mut app);
    assert!(!rows.iter().any(|r| r.contains("looks good")), "no toolbar after one click");
    app.handle_event(&click_at(col, row)).expect("second click");
    let rows = draw(&mut app);
    assert!(rows.iter().any(|r| r.contains("looks good")), "toolbar after a double-click: {rows:?}");
    // The toolbar acts on the whole block: the 'a' key approves it.
    let placed_before = app.open.store.placed().len();
    app.handle_event(&key(KeyCode::Char('a'), KeyModifiers::NONE)).expect("approve");
    assert_eq!(app.open.store.placed().len(), placed_before + 1);
    let rows = draw(&mut app);
    assert!(rows.iter().any(|r| r.contains("👍")), "rail shows the approval: {rows:?}");
}

#[test]
fn a_comment_can_span_lines_and_enter_saves_it() {
    let mut app = app(Box::new(Discard));
    draw(&mut app);
    let (col, row) = (5, 4);
    app.handle_event(&click_at(col, row)).expect("click");
    app.handle_event(&click_at(col, row)).expect("double click");
    app.handle_event(&key(KeyCode::Char('c'), KeyModifiers::NONE)).expect("open compose");
    for c in "first line".chars() {
        app.handle_event(&key(KeyCode::Char(c), KeyModifiers::NONE)).expect("type");
    }
    // Shift+Enter and Alt+Enter both insert a newline; Ctrl+J too.
    app.handle_event(&key(KeyCode::Enter, KeyModifiers::SHIFT)).expect("shift+enter");
    for c in "second".chars() {
        app.handle_event(&key(KeyCode::Char(c), KeyModifiers::NONE)).expect("type");
    }
    app.handle_event(&key(KeyCode::Enter, KeyModifiers::ALT)).expect("alt+enter");
    for c in "third".chars() {
        app.handle_event(&key(KeyCode::Char(c), KeyModifiers::NONE)).expect("type");
    }
    let rows = draw(&mut app);
    assert!(rows.iter().any(|r| r.contains("first line")), "compose shows line one: {rows:?}");
    assert!(rows.iter().any(|r| r.contains("second")), "compose shows line two");
    assert!(rows.iter().any(|r| r.contains("alt+enter new line")), "hint shows the fallback key");
    app.handle_event(&key(KeyCode::Enter, KeyModifiers::NONE)).expect("save");
    let placed = app.open.store.placed();
    assert_eq!(placed.last().expect("annotation").annotation.body, "first line\nsecond\nthird");
}

#[test]
fn pasting_into_the_comment_box_keeps_newlines() {
    let mut app = app(Box::new(Discard));
    draw(&mut app);
    app.handle_event(&click_at(5, 4)).expect("click");
    app.handle_event(&click_at(5, 4)).expect("double click");
    app.handle_event(&key(KeyCode::Char('c'), KeyModifiers::NONE)).expect("compose");
    app.handle_event(&Event::Paste("pasted one\r\npasted two".to_owned())).expect("paste");
    app.handle_event(&key(KeyCode::Enter, KeyModifiers::NONE)).expect("save");
    let placed = app.open.store.placed();
    assert_eq!(placed.last().expect("annotation").annotation.body, "pasted one\npasted two");
}

#[test]
fn a_title_too_long_for_the_box_continues_on_its_bottom_border() {
    let mut app = app(Box::new(Discard));
    draw(&mut app);
    app.handle_event(&click_at(5, 4)).expect("click");
    app.handle_event(&click_at(5, 4)).expect("double click");
    app.handle_event(&key(KeyCode::Char('c'), KeyModifiers::NONE)).expect("compose");
    app.handle_event(&Event::Paste("draft".to_owned())).expect("paste");
    let rows = draw(&mut app);
    let title = rows.iter().position(|r| r.contains("enter saves")).expect("title row");
    assert!(row(&rows, title).contains("alt+enter new line"), "{rows:#?}");
    assert!(row(&rows, title + 1).contains("draft"), "{rows:#?}");
    assert!(row(&rows, title + 2).contains("esc cancels"), "{rows:#?}");
}

#[test]
fn up_and_down_move_by_row_for_keys_queued_before_the_box_is_first_drawn() {
    let mut app = app(Box::new(Discard));
    draw(&mut app);
    app.handle_event(&click_at(5, 4)).expect("click");
    app.handle_event(&click_at(5, 4)).expect("double click");
    app.handle_event(&key(KeyCode::Char('c'), KeyModifiers::NONE)).expect("compose");
    app.handle_event(&Event::Paste("word ".repeat(12))).expect("paste");
    app.handle_event(&key(KeyCode::Up, KeyModifiers::NONE)).expect("up");
    assert_eq!(app.compose.wrapped(44).1, 0, "up left the second row");
}

#[test]
fn the_cursor_shows_past_the_last_character_of_a_full_row() {
    let mut app = app(Box::new(Discard));
    draw(&mut app);
    app.handle_event(&click_at(5, 4)).expect("click");
    app.handle_event(&click_at(5, 4)).expect("double click");
    app.handle_event(&key(KeyCode::Char('c'), KeyModifiers::NONE)).expect("compose");
    draw(&mut app);
    let full = "a".repeat(app.geometry.compose_wrap);
    app.handle_event(&Event::Paste(full.clone())).expect("paste");

    let mut terminal = Terminal::new(TestBackend::new(80, 20)).expect("terminal");
    terminal.draw(|frame| app.draw(frame)).expect("draw");
    let cursor = terminal.get_cursor_position().expect("cursor");
    let buffer = terminal.backend().buffer();
    let text_row: String = (0..buffer.area.width)
        .filter_map(|x| buffer.cell((x, cursor.y)))
        .map(|cell| cell.symbol().to_owned())
        .collect();
    let start = text_row.find(&full).expect("the full row is drawn whole");
    let text_start = text_row.get(..start).unwrap_or_default().chars().count();
    assert_eq!(usize::from(cursor.x), text_start + full.len());
}

#[test]
fn a_wide_comment_box_keeps_its_title_on_one_row_and_wraps_to_its_width() {
    let mut app = app(Box::new(Discard));
    app.ui.comment_width = 60;
    let wide = |app: &mut App| crate::app::review_test_support::draw(app, 200, 30);
    wide(&mut app);
    app.handle_event(&click_at(5, 4)).expect("click");
    app.handle_event(&click_at(5, 4)).expect("double click");
    app.handle_event(&key(KeyCode::Char('c'), KeyModifiers::NONE)).expect("compose");
    let screen = wide(&mut app);
    assert_eq!(app.geometry.compose_wrap, 56);
    assert!(screen.lines().any(|r| r.contains("enter saves") && r.contains("esc cancels")), "{screen}");
}

#[test]
fn a_narrow_pane_narrows_the_comment_box_and_its_wrapping_with_it() {
    let mut app = app(Box::new(Discard));
    app.ui.comment_width = 500;
    draw(&mut app);
    app.handle_event(&click_at(5, 4)).expect("click");
    app.handle_event(&click_at(5, 4)).expect("double click");
    app.handle_event(&key(KeyCode::Char('c'), KeyModifiers::NONE)).expect("compose");
    draw(&mut app);
    assert_eq!(app.geometry.compose_wrap, usize::from(app.geometry.doc.width) - 4);
}

#[test]
fn esc_on_a_typed_comment_asks_before_discarding_it() {
    let mut app = app(Box::new(Discard));
    draw(&mut app);
    app.handle_event(&click_at(5, 4)).expect("click");
    app.handle_event(&click_at(5, 4)).expect("double click");
    app.handle_event(&key(KeyCode::Char('c'), KeyModifiers::NONE)).expect("compose");
    app.handle_event(&Event::Paste("draft".to_owned())).expect("paste");

    let press = |app: &mut App, code| app.handle_event(&key(code, KeyModifiers::NONE)).expect("key");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.mode, Mode::Compose);
    let rows = draw(&mut app);
    assert!(rows.iter().any(|r| r.contains("discard comment? y discard")), "{rows:?}");
    assert!(rows.iter().any(|r| r.contains("draft")), "the draft stays visible: {rows:?}");

    // Neither a second Esc nor Enter nor a stray letter loses or changes the draft.
    press(&mut app, KeyCode::Char('x'));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.mode, Mode::Compose);
    assert_eq!(app.compose.value(), "draft");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.mode, Mode::Compose);
    press(&mut app, KeyCode::Char('x'));
    assert_eq!(app.compose.value(), "draftx", "esc returned to editing");

    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(app.mode, Mode::Compose);
    assert_eq!(app.compose.value(), "draftx", "n returned to editing");

    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('y'));
    assert_eq!(app.mode, Mode::Browse);
    assert_eq!(app.open.store.len(), 0, "the draft was discarded, not saved");
}

#[test]
fn esc_closes_at_once_when_there_is_nothing_to_lose() {
    let mut app = app(Box::new(Discard));
    draw(&mut app);
    app.handle_event(&click_at(5, 4)).expect("click");
    app.handle_event(&click_at(5, 4)).expect("double click");
    app.handle_event(&key(KeyCode::Char('c'), KeyModifiers::NONE)).expect("compose");
    app.handle_event(&key(KeyCode::Esc, KeyModifiers::NONE)).expect("esc");
    assert_eq!(app.mode, Mode::Browse);
}

#[test]
fn esc_on_an_edit_asks_only_once_the_body_changed() {
    let mut app = app(Box::new(Discard));
    app.add_block_annotation(0, Kind::Comment, "body".to_owned()).expect("annotation");
    app.edit_selected_annotation();
    assert!(matches!(app.mode, Mode::Edit(_)));
    app.handle_event(&key(KeyCode::Esc, KeyModifiers::NONE)).expect("esc");
    assert_eq!(app.mode, Mode::Browse, "an untouched edit closes at once");

    app.edit_selected_annotation();
    app.handle_event(&key(KeyCode::Char('!'), KeyModifiers::NONE)).expect("type");
    app.handle_event(&key(KeyCode::Esc, KeyModifiers::NONE)).expect("esc");
    assert!(matches!(app.mode, Mode::Edit(_)), "a changed edit asks first");
    let rows = draw(&mut app);
    assert!(rows.iter().any(|r| r.contains("discard edit? y discard")), "{rows:?}");
    app.handle_event(&key(KeyCode::Char('y'), KeyModifiers::NONE)).expect("yes");
    assert_eq!(app.mode, Mode::Browse);
    assert_eq!(app.open.store.placed().first().expect("note").annotation.body, "body");
}

#[test]
fn a_paste_during_the_discard_question_returns_to_editing() {
    let mut app = app(Box::new(Discard));
    draw(&mut app);
    app.handle_event(&click_at(5, 4)).expect("click");
    app.handle_event(&click_at(5, 4)).expect("double click");
    app.handle_event(&key(KeyCode::Char('c'), KeyModifiers::NONE)).expect("compose");
    app.handle_event(&Event::Paste("draft".to_owned())).expect("paste");
    app.handle_event(&key(KeyCode::Esc, KeyModifiers::NONE)).expect("esc");
    app.handle_event(&Event::Paste(" more".to_owned())).expect("paste");
    app.handle_event(&key(KeyCode::Char('y'), KeyModifiers::NONE)).expect("type");
    assert_eq!(app.mode, Mode::Compose);
    assert_eq!(app.compose.value(), "draft morey");
}

#[test]
fn roaming_moves_by_row_so_a_selection_can_start_mid_block() {
    // A paragraph with a hard break (two rows), then a list: in block mode `j` from the top lands on "- one",
    // roaming lands on "second line" of the same block.
    let source = DocumentSource::new(
        "first line\\\nsecond line\n\n- one\n- two\n".to_owned(),
        "doc.md",
        true,
        Provenance::Stdin,
    );
    let mut app = App::open(source, 60, Box::new(Discard)).expect("app opens");
    app.data_dir = scratch_data_dir();
    draw(&mut app);
    let j = key(KeyCode::Char('j'), KeyModifiers::NONE);
    app.handle_event(&j).expect("block j");
    assert_eq!((app.selected, app.cursor.0), (1, 3), "block mode: j skips to the list");
    app.handle_event(&key(KeyCode::Char('g'), KeyModifiers::NONE)).expect("g");

    app.handle_event(&key(KeyCode::Char('i'), KeyModifiers::NONE)).expect("i");
    app.handle_event(&j).expect("roam j");
    assert_eq!((app.selected, app.cursor.0), (0, 1), "roaming: j moves one row, same block");
    app.handle_event(&key(KeyCode::Char('v'), KeyModifiers::NONE)).expect("v");
    app.handle_event(&key(KeyCode::Char('$'), KeyModifiers::NONE)).expect("$");
    app.handle_event(&key(KeyCode::Enter, KeyModifiers::NONE)).expect("enter");
    let pending = app.pending.as_ref().expect("selection finished");
    assert_eq!(app.open.doc.source.get(pending.range.clone()), Some("second line"));

    // Esc clears the selection, a second Esc leaves roaming, and j jumps blocks again.
    app.handle_event(&key(KeyCode::Esc, KeyModifiers::NONE)).expect("clear");
    app.handle_event(&key(KeyCode::Esc, KeyModifiers::NONE)).expect("leave roam");
    app.handle_event(&j).expect("block j");
    assert_eq!(app.selected, 1);
}

/// A paragraph with a hard break (two rows of "alpha beta" text), then a list.
fn two_row_paragraph_app() -> App {
    let source = DocumentSource::new(
        "alpha beta gamma\\\nsecond line\n\n- one\n- two\n".to_owned(),
        "doc.md",
        true,
        Provenance::Stdin,
    );
    let mut app = App::open(source, 60, Box::new(Discard)).expect("app opens");
    app.data_dir = scratch_data_dir();
    draw(&mut app);
    app
}

#[test]
fn dragging_across_a_hanging_row_from_its_indent_selects_only_its_text() {
    let source = DocumentSource::new(
        "- alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron\n".to_owned(),
        "doc.md",
        true,
        Provenance::Stdin,
    );
    let mut app = App::open(source, 60, Box::new(Discard)).expect("app opens");
    app.data_dir = scratch_data_dir();
    draw_sized(&mut app, 60, 20);
    let block = &app.open.layout.blocks[0];
    let row = block.rows.get(1).expect("the item wraps");
    let visible = row.line.to_string();
    assert!(visible.starts_with("  "), "{visible:?}");
    assert_ne!(visible.trim_start(), "");
    let (doc, y) = (app.geometry.doc, app.geometry.doc.y + u16::try_from(block.first_row + 1).expect("row"));
    let end = doc.x + u16::try_from(row.cells.len() - 1).expect("width");
    click(&mut app, MouseEventKind::Down(MouseButton::Left), doc.x, y);
    click(&mut app, MouseEventKind::Drag(MouseButton::Left), end, y);
    click(&mut app, MouseEventKind::Up(MouseButton::Left), end, y);
    assert_eq!(selected_text(&app), Some(visible.trim_start()));
}

fn press_char(app: &mut App, c: char) {
    app.handle_event(&key(KeyCode::Char(c), KeyModifiers::NONE)).expect("key");
}

fn selected_text(app: &App) -> Option<&str> {
    let pending = app.pending.as_ref()?;
    app.open.doc.source.get(pending.range.clone())
}

#[test]
fn e_extends_a_selection_to_each_word_end_including_its_last_character() {
    let mut app = two_row_paragraph_app();
    press_char(&mut app, 'v');
    press_char(&mut app, 'e');
    assert_eq!(app.cursor, (0, 4));
    press_char(&mut app, 'e');
    assert_eq!(app.cursor, (0, 9));
    app.handle_event(&key(KeyCode::Enter, KeyModifiers::NONE)).expect("enter");
    assert_eq!(selected_text(&app), Some("alpha beta"));
}

#[test]
fn word_motions_count_a_wide_character_as_two_columns() {
    let source =
        DocumentSource::new("日本語 テキスト abc def\n".to_owned(), "doc.md", true, Provenance::Stdin);
    let mut app = App::open(source, 60, Box::new(Discard)).expect("app opens");
    app.data_dir = scratch_data_dir();
    draw(&mut app);
    press_char(&mut app, 'i');
    press_char(&mut app, 'w');
    assert_eq!(app.cursor, (0, 7));
    press_char(&mut app, 'e');
    assert_eq!(app.cursor, (0, 14));
    press_char(&mut app, 'w');
    assert_eq!(app.cursor, (0, 16));
    press_char(&mut app, 'b');
    assert_eq!(app.cursor, (0, 7));
}

#[test]
fn a_word_starts_after_an_ideographic_space() {
    let source = DocumentSource::new("a\u{3000}b c\n".to_owned(), "doc.md", true, Provenance::Stdin);
    let mut app = App::open(source, 60, Box::new(Discard)).expect("app opens");
    app.data_dir = scratch_data_dir();
    draw(&mut app);
    press_char(&mut app, 'i');
    press_char(&mut app, 'w');
    assert_eq!(app.cursor, (0, 3));
}

#[test]
fn e_at_the_last_word_end_of_a_row_stays_put() {
    let mut app = two_row_paragraph_app();
    press_char(&mut app, 'i');
    for _ in 0..5 {
        press_char(&mut app, 'e');
    }
    assert_eq!(app.cursor, (0, 15));
}

#[test]
fn shift_v_selects_the_whole_row_whatever_the_column() {
    let mut app = two_row_paragraph_app();
    press_char(&mut app, 'i');
    press_char(&mut app, 'w');
    press_char(&mut app, 'V');
    app.handle_event(&key(KeyCode::Enter, KeyModifiers::NONE)).expect("enter");
    assert_eq!(selected_text(&app), Some("alpha beta gamma"));
}

#[test]
fn line_selection_extends_by_whole_rows_in_either_direction() {
    let mut app = two_row_paragraph_app();
    press_char(&mut app, 'V');
    press_char(&mut app, 'j');
    app.handle_event(&key(KeyCode::Enter, KeyModifiers::NONE)).expect("enter");
    assert_eq!(selected_text(&app), Some("alpha beta gamma\\\nsecond line"));
    assert_eq!(app.pending.as_ref().map(|p| p.at), Some((0, 0)));

    app.handle_event(&key(KeyCode::Esc, KeyModifiers::NONE)).expect("clear");
    press_char(&mut app, 'V');
    press_char(&mut app, 'k');
    press_char(&mut app, 'V');
    assert_eq!(selected_text(&app), Some("alpha beta gamma\\\nsecond line"), "V finishes it too");
    assert_eq!(app.pending.as_ref().map(|p| p.at), Some((0, 0)), "the toolbar anchors at the start");
}

#[test]
fn a_and_d_mark_the_selected_block_directly() {
    let mut app = two_row_paragraph_app();
    press_char(&mut app, 'a');
    press_char(&mut app, 'j');
    press_char(&mut app, 'd');
    let kinds: Vec<Kind> = app.open.store.placed().iter().map(|p| p.annotation.anchor.kind()).collect();
    assert_eq!(kinds, [Kind::LooksGood, Kind::Delete]);
    assert!(app.pending.is_none(), "no toolbar is left waiting");
}

#[test]
fn a_and_d_mark_a_selection_still_being_extended() {
    let mut app = two_row_paragraph_app();
    press_char(&mut app, 'v');
    press_char(&mut app, 'e');
    press_char(&mut app, 'a');
    let placed = app.open.store.placed();
    assert_eq!(placed.len(), 1);
    assert_eq!(placed[0].kind(), Kind::LooksGood);
    assert_eq!(app.open.doc.source.get(placed[0].range.clone()), Some("alpha"));
    drop(placed);
    assert!(app.selection.is_none() && app.pending.is_none(), "nothing is left waiting");

    let mut app = two_row_paragraph_app();
    press_char(&mut app, 'V');
    press_char(&mut app, 'd');
    let placed = app.open.store.placed();
    assert_eq!(placed.len(), 1);
    assert_eq!(placed[0].kind(), Kind::Delete);
    assert_eq!(app.open.doc.source.get(placed[0].range.clone()), Some("alpha beta gamma"));
}

#[test]
fn c_comments_on_a_selection_still_being_extended_and_esc_returns_to_its_toolbar() {
    let mut app = two_row_paragraph_app();
    press_char(&mut app, 'v');
    press_char(&mut app, 'e');
    press_char(&mut app, 'c');
    assert_eq!(app.mode, Mode::Compose);
    assert_eq!(selected_text(&app), Some("alpha"));
    app.handle_event(&key(KeyCode::Esc, KeyModifiers::NONE)).expect("esc");
    assert_eq!(selected_text(&app), Some("alpha"), "the toolbar is back for the selection");
}

#[test]
fn marking_a_selection_that_never_moved_selects_nothing() {
    let mut app = two_row_paragraph_app();
    press_char(&mut app, 'v');
    press_char(&mut app, 'a');
    assert!(app.open.store.placed().is_empty());
    assert!(app.selection.is_none());
    assert_eq!(app.status, None, "the visual hint must not outlive the selection");
}

#[test]
fn the_visual_hint_names_only_the_bound_toolbar_keys() {
    let mut app = two_row_paragraph_app();
    app.keys = toml::from_str("comment = []\n").expect("keys");
    press_char(&mut app, 'v');
    assert!(app.status.as_deref().is_some_and(|s| s.contains(" a/d to act")), "{:?}", app.status);
}

#[test]
fn a_key_that_does_nothing_during_a_mouse_drag_keeps_the_selection() {
    let mut app = two_row_paragraph_app();
    let doc = app.geometry.doc;
    click(&mut app, MouseEventKind::Down(MouseButton::Left), doc.x, doc.y);
    click(&mut app, MouseEventKind::Drag(MouseButton::Left), doc.x + 3, doc.y);
    press_char(&mut app, 'z');
    click(&mut app, MouseEventKind::Up(MouseButton::Left), doc.x + 3, doc.y);
    assert_eq!(selected_text(&app), Some("alph"));
}

#[test]
fn y_copies_a_selection_still_being_extended_and_keeps_it_selected() {
    let mut app = two_row_paragraph_app();
    press_char(&mut app, 'V');
    press_char(&mut app, 'y');
    assert_eq!(app.status.as_deref(), Some("copied"));
    assert_eq!(selected_text(&app), Some("alpha beta gamma"));
    assert!(app.open.store.placed().is_empty());
}

#[test]
fn y_on_a_selection_that_never_moved_copies_nothing() {
    let mut app = two_row_paragraph_app();
    press_char(&mut app, 'v');
    press_char(&mut app, 'y');
    assert!(app.selection.is_none() && app.pending.is_none());
    assert_eq!(app.status, None);
}

#[test]
fn the_visual_hint_names_the_copy_key_only_when_selecting_does_not_copy() {
    let mut app = two_row_paragraph_app();
    press_char(&mut app, 'v');
    assert!(app.status.as_deref().is_some_and(|s| s.contains(" a/c/d to act")), "{:?}", app.status);
    app.handle_event(&key(KeyCode::Esc, KeyModifiers::NONE)).expect("esc");
    app.ui.copy_on_select = false;
    press_char(&mut app, 'v');
    assert!(app.status.as_deref().is_some_and(|s| s.contains(" a/c/d/y to act")), "{:?}", app.status);
}

#[test]
fn ctrl_a_marks_nothing() {
    let mut app = two_row_paragraph_app();
    app.handle_event(&key(KeyCode::Char('a'), KeyModifiers::CONTROL)).expect("ctrl+a");
    assert!(app.open.store.placed().is_empty());
}

#[test]
fn ctrl_d_marks_nothing_on_a_selection_being_extended() {
    let mut app = two_row_paragraph_app();
    press_char(&mut app, 'v');
    press_char(&mut app, 'e');
    app.handle_event(&key(KeyCode::Char('d'), KeyModifiers::CONTROL)).expect("ctrl+d");
    assert!(app.open.store.placed().is_empty());
    assert!(app.selection.is_some(), "the selection keeps growing");
}

#[test]
fn a_mark_bound_to_ctrl_still_fires_on_a_block_and_on_a_selection() {
    let mut app = two_row_paragraph_app();
    app.keys = toml::from_str("looks-good = [\"ctrl+z\"]\n").expect("keys");
    app.handle_event(&key(KeyCode::Char('z'), KeyModifiers::CONTROL)).expect("ctrl+z");
    assert_eq!(app.open.store.len(), 1);

    let mut app = two_row_paragraph_app();
    app.keys = toml::from_str("delete = [\"ctrl+d\"]\n").expect("keys");
    press_char(&mut app, 'v');
    press_char(&mut app, 'e');
    app.handle_event(&key(KeyCode::Char('d'), KeyModifiers::CONTROL)).expect("ctrl+d");
    assert_eq!(app.open.store.len(), 1);
}

#[test]
fn a_motion_bound_to_a_mark_key_still_moves_a_selection() {
    let mut app = two_row_paragraph_app();
    app.keys = toml::from_str("word-end = [\"a\"]\n").expect("keys");
    press_char(&mut app, 'v');
    press_char(&mut app, 'a');
    assert_eq!(app.cursor, (0, 4));
    assert!(app.open.store.placed().is_empty());
    assert!(app.selection.is_some_and(|s| s.dragging), "still extending");
}

#[test]
fn repeating_a_mark_on_a_block_adds_nothing() {
    let mut app = two_row_paragraph_app();
    press_char(&mut app, 'a');
    press_char(&mut app, 'a');
    assert_eq!(app.open.store.len(), 1);
    assert_eq!(app.status.as_deref(), Some("looks good already saved"));
    assert!(app.pending.is_none(), "no toolbar is left waiting");

    app.open.store.resolve_all(&app.open.doc);
    press_char(&mut app, 'a');
    assert_eq!(app.open.store.len(), 1, "a mark reloaded from disk counts too");

    press_char(&mut app, 'd');
    assert_eq!(app.open.store.len(), 2, "the other mark is a different note");
}

#[test]
fn repeating_a_mark_on_the_same_selection_adds_nothing() {
    let mut app = two_row_paragraph_app();
    for _ in 0..2 {
        press_char(&mut app, 'i');
        press_char(&mut app, '0');
        press_char(&mut app, 'v');
        press_char(&mut app, 'e');
        app.handle_event(&key(KeyCode::Enter, KeyModifiers::NONE)).expect("enter");
        press_char(&mut app, 'a');
    }
    assert_eq!(app.open.store.len(), 1);
}

#[test]
fn the_footer_names_no_browse_keys_while_a_text_box_is_open() {
    let mut app = two_row_paragraph_app();
    press_char(&mut app, 'c');
    let screen = draw(&mut app).join("\n");
    assert!(!screen.contains("· d delete") && !screen.contains("esc clear"), "{screen}");
    app.handle_event(&key(KeyCode::Esc, KeyModifiers::NONE)).expect("esc");

    press_char(&mut app, 'a');
    app.handle_event(&key(KeyCode::Tab, KeyModifiers::NONE)).expect("tab");
    let screen = draw(&mut app).join("\n");
    assert!(screen.contains("e edit"), "the rail names its keys: {screen}");
    press_char(&mut app, 'e');
    let screen = draw(&mut app).join("\n");
    assert!(!screen.contains("e edit"), "{screen}");
}

#[test]
fn a_footer_too_long_for_one_row_flows_upward_and_loses_nothing() {
    let mut app = two_row_paragraph_app();
    let rows = draw_sized(&mut app, 140, 20);
    assert_eq!(20 - app.geometry.doc.bottom(), 1, "one row while it fits: {rows:#?}");

    let rows = draw_sized(&mut app, 60, 20);
    let height = 20 - app.geometry.doc.bottom();
    assert!(height > 1, "{rows:#?}");
    let footer: Vec<String> = rows.iter().skip(usize::from(20 - height)).cloned().collect();
    let text = footer.join("\n");
    for expected in ["i move", "v select", "q quit"] {
        assert!(text.contains(expected), "{expected} missing from {text}");
    }
    assert!(
        footer.last().is_some_and(|last| last.trim_start().starts_with("doc.md · 0 annotations · block 1/")),
        "{text}"
    );
}

#[test]
fn a_footer_that_grows_keeps_the_marked_block_in_view() {
    let mut app = long_app();
    let mut footer_grew = false;
    for block in 0..app.open.doc.blocks.len() {
        app.status = None;
        draw_sized(&mut app, 127, 11);
        app.select_block(block);
        draw_sized(&mut app, 127, 11);
        let rendered = &app.open.layout.blocks[block];
        let last = rendered.first_row + rendered.rows.len() - 1;
        let before = app.geometry.doc.height;
        let shown_before = last < app.scroll + usize::from(before);
        press_char(&mut app, 'a');
        draw_sized(&mut app, 127, 11);
        footer_grew |= app.geometry.doc.height < before;
        if shown_before {
            let shown = last < app.scroll + usize::from(app.geometry.doc.height);
            assert!(shown, "block {block}: row {last} left the view at scroll {}", app.scroll);
        }
    }
    assert!(footer_grew, "the status never grew the footer, so this tested nothing");
}

#[test]
fn a_footer_that_grows_leaves_a_block_the_reader_scrolled_away_from() {
    let mut app = long_app();
    draw_sized(&mut app, 127, 11);
    app.scroll_by(6);
    let scroll = app.scroll;
    let before = app.geometry.doc.height;
    app.set_status("a status long enough to push the key hints up onto a row of their own".to_owned());
    draw_sized(&mut app, 127, 11);
    assert!(app.geometry.doc.height < before, "the status grew the footer");
    assert_eq!(app.scroll, scroll);
}

#[test]
fn a_footer_that_grows_keeps_the_toolbar_on_screen() {
    let mut app = long_app();
    draw_sized(&mut app, 127, 11);
    app.select_block(4);
    press_char(&mut app, 'v');
    press_char(&mut app, 'e');
    app.handle_event(&key(KeyCode::Enter, KeyModifiers::NONE)).expect("enter");
    draw_sized(&mut app, 127, 11);
    assert!(app.geometry.toolbar.is_some());
    app.set_status("a status long enough to push the key hints up onto a row of their own".to_owned());
    draw_sized(&mut app, 127, 11);
    assert!(app.geometry.toolbar.is_some(), "the selection is still waiting for an action");
}

#[test]
fn a_pane_too_narrow_for_the_document_still_draws() {
    let mut app = two_row_paragraph_app();
    draw_sized(&mut app, 0, 5);
    assert_eq!(app.geometry.doc.width, 0);
}

fn long_app() -> App {
    let text = (1..=12).map(|n| format!("para {n}")).collect::<Vec<_>>().join("\n\n");
    let source = DocumentSource::new(text, "doc.md", true, Provenance::Stdin);
    let mut app = App::open(source, 60, Box::new(Discard)).expect("app opens");
    app.data_dir = scratch_data_dir();
    app
}

#[test]
fn a_resize_that_clears_the_selection_sizes_the_footer_without_it() {
    let mut app = two_row_paragraph_app();
    draw_sized(&mut app, 100, 20);
    press_char(&mut app, 'v');
    press_char(&mut app, 'e');
    app.handle_event(&key(KeyCode::Enter, KeyModifiers::NONE)).expect("enter");
    draw_sized(&mut app, 100, 20);
    assert!(app.pending.is_some());
    draw_sized(&mut app, 60, 20);
    assert!(app.pending.is_none(), "the reflow cleared it");
    let height = app.geometry.doc.height;
    draw_sized(&mut app, 60, 20);
    assert_eq!(app.geometry.doc.height, height);
}

#[test]
fn the_footer_stops_at_three_rows() {
    let mut app = two_row_paragraph_app();
    draw_sized(&mut app, 24, 20);
    assert_eq!(20 - app.geometry.doc.bottom(), 3);
}

#[test]
fn esc_from_a_block_comment_returns_to_the_block_not_to_a_toolbar() {
    let mut app = two_row_paragraph_app();
    press_char(&mut app, 'c');
    assert_eq!(app.mode, Mode::Compose);
    app.handle_event(&key(KeyCode::Esc, KeyModifiers::NONE)).expect("esc");
    assert_eq!(app.mode, Mode::Browse);
    assert!(app.pending.is_none());
    let rows = draw(&mut app);
    assert!(!rows.iter().any(|r| r.contains("looks good (a)")), "{rows:#?}");
}

#[test]
fn discarding_a_block_comment_returns_to_the_block_not_to_a_toolbar() {
    let mut app = two_row_paragraph_app();
    press_char(&mut app, 'c');
    press_char(&mut app, 'x');
    app.handle_event(&key(KeyCode::Esc, KeyModifiers::NONE)).expect("esc");
    press_char(&mut app, 'y');
    assert!(app.pending.is_none());
}

#[test]
fn esc_from_a_comment_on_a_selection_or_double_click_keeps_its_toolbar() {
    let mut app = two_row_paragraph_app();
    press_char(&mut app, 'v');
    press_char(&mut app, 'e');
    app.handle_event(&key(KeyCode::Enter, KeyModifiers::NONE)).expect("enter");
    press_char(&mut app, 'c');
    app.handle_event(&key(KeyCode::Esc, KeyModifiers::NONE)).expect("esc");
    assert!(app.pending.is_some(), "a keyboard selection goes back to its toolbar");

    let mut app = two_row_paragraph_app();
    app.handle_event(&click_at(5, 1)).expect("click");
    app.handle_event(&click_at(5, 1)).expect("double click");
    assert!(app.pending.is_some(), "the double click offered the toolbar");
    press_char(&mut app, 'c');
    app.handle_event(&key(KeyCode::Esc, KeyModifiers::NONE)).expect("esc");
    assert!(app.pending.is_some(), "a double-clicked block goes back to its toolbar");
}

#[test]
fn a_document_key_wins_over_looks_good_and_delete_on_a_block() {
    let mut app = two_row_paragraph_app();
    app.keys = toml::from_str("looks-good = [\"j\"]\n").expect("a config from before a was live on blocks");
    press_char(&mut app, 'j');
    assert_eq!(app.selected, 1, "j still moves down");
    assert!(app.open.store.placed().is_empty(), "and marks nothing");
}

#[test]
fn a_block_key_ends_roaming() {
    let mut app = app(Box::new(Discard));
    draw(&mut app);
    app.handle_event(&key(KeyCode::Char('i'), KeyModifiers::NONE)).expect("i");
    assert!(app.roam);
    app.handle_event(&key(KeyCode::Char('G'), KeyModifiers::NONE)).expect("G");
    assert!(!app.roam, "jumping to a block puts the cursor back on its first row");
    assert_eq!(app.cursor, (app.open.layout.blocks[app.selected].first_row, 0));
}

#[test]
fn a_column_move_in_block_mode_starts_roaming_so_the_cursor_is_drawn() {
    // Before roaming existed, h/l moved the cursor in block mode with nothing on screen,
    // and v then anchored at a column the user never saw.
    let mut app = app(Box::new(Discard));
    draw(&mut app);
    assert!(!app.roam);
    app.handle_event(&key(KeyCode::Char('l'), KeyModifiers::NONE)).expect("l");
    assert!(app.roam, "l in block mode enters roaming");
    assert_eq!(app.cursor, (0, 1), "and moves the cursor by one column");
    app.handle_event(&key(KeyCode::Right, KeyModifiers::NONE)).expect("right");
    assert_eq!(app.cursor, (0, 2));
    app.handle_event(&key(KeyCode::Char('v'), KeyModifiers::NONE)).expect("v");
    assert_eq!(app.selection.map(|s| s.anchor()), Some((0, 2)), "v anchors where the cursor is shown");
}

/// A folder whose only Markdown lives beside a hidden folder and a `.git` full of it.
fn folder_with_hidden() -> PathBuf {
    let root = std::env::temp_dir().join(format!("plannotator-tui-hidden-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".agents/drafts")).expect("mkdir");
    std::fs::create_dir_all(root.join(".git")).expect("mkdir");
    std::fs::write(root.join("plan.md"), "# Plan\n\nfirst thing\n").expect("write");
    std::fs::write(root.join(".agents/drafts/draft.md"), "# Draft\n\nnotes\n").expect("write");
    std::fs::write(root.join(".git/COMMIT_EDITMSG.md"), "# Commit\n").expect("write");
    root
}

#[test]
fn dot_in_the_tree_shows_hidden_folders_but_never_the_skipped_ones() {
    let root = folder_with_hidden();
    let mut app = App::open_folder(&root, 100, Box::new(Discard)).expect("folder opens");
    app.data_dir = scratch_data_dir();
    draw_sized(&mut app, 140, 20);
    let names = |app: &App| -> Vec<String> {
        app.tree.as_ref().expect("tree").rows.iter().map(|r| r.name.clone()).collect()
    };
    assert_eq!(names(&app), ["plan.md"], "hidden folders stay out of the default view");

    app.handle_event(&key(KeyCode::Tab, KeyModifiers::NONE)).expect("tab");
    app.handle_event(&key(KeyCode::Char('.'), KeyModifiers::NONE)).expect("dot");
    assert_eq!(names(&app), ["plan.md", ".agents"], "the toggle lists .agents, never .git");
    assert_eq!(app.status.as_deref(), Some("hidden entries shown"));

    // The hidden folder opens like any other: expand down to its Markdown and read it.
    app.handle_event(&key(KeyCode::Char('j'), KeyModifiers::NONE)).expect("j");
    app.handle_event(&key(KeyCode::Enter, KeyModifiers::NONE)).expect("expand .agents");
    app.handle_event(&key(KeyCode::Char('j'), KeyModifiers::NONE)).expect("j");
    app.handle_event(&key(KeyCode::Enter, KeyModifiers::NONE)).expect("expand drafts");
    app.handle_event(&key(KeyCode::Char('j'), KeyModifiers::NONE)).expect("j");
    app.handle_event(&key(KeyCode::Enter, KeyModifiers::NONE)).expect("open draft");
    assert_eq!(open_path(&app), "draft.md");

    // Hiding again leaves the default view, with the document it opened still open.
    app.handle_event(&key(KeyCode::Tab, KeyModifiers::NONE)).expect("tab");
    app.handle_event(&key(KeyCode::Char('.'), KeyModifiers::NONE)).expect("dot");
    assert_eq!(names(&app), ["plan.md"]);
    assert_eq!(app.status.as_deref(), Some("hidden entries hidden"));
    assert_eq!(open_path(&app), "draft.md", "hiding a folder does not close its open file");
    std::fs::remove_dir_all(&root).expect("cleanup");
}

/// `app`, on a document of `paragraphs` one-line paragraphs.
fn paragraphs_app(paragraphs: usize) -> App {
    let source = DocumentSource::new("paragraph\n\n".repeat(paragraphs), "long.md", true, Provenance::Stdin);
    let mut app = App::open(source, 60, Box::new(Discard)).expect("app opens");
    app.data_dir = scratch_data_dir();
    app
}

/// The first document row on screen, and the row of the selected block.
fn view_and_selection(app: &App) -> (usize, usize) {
    (app.scroll, app.open.layout.blocks[app.selected].first_row)
}

#[test]
fn paging_down_takes_the_selection_along_so_the_next_block_key_continues_on_screen() {
    // ctrl+d once moved only the view: the selection stayed above it, and the next j
    // scrolled the view back to where paging started.
    let mut app = paragraphs_app(40);
    draw(&mut app);
    app.handle_event(&key(KeyCode::Char('d'), KeyModifiers::CONTROL)).expect("ctrl+d");
    let (scroll, selected) = view_and_selection(&app);
    assert!(scroll > 0, "the view pages down");
    assert!(selected >= scroll, "the selection is on screen, not above it");

    app.handle_event(&key(KeyCode::Char('j'), KeyModifiers::NONE)).expect("j");
    assert!(app.scroll >= scroll, "j continues from the paged view instead of jumping back");
}

#[test]
fn paging_up_takes_the_selection_along() {
    let mut app = paragraphs_app(40);
    draw(&mut app);
    app.handle_event(&key(KeyCode::Char('G'), KeyModifiers::NONE)).expect("G");
    app.handle_event(&key(KeyCode::Char('u'), KeyModifiers::CONTROL)).expect("ctrl+u");
    let height = usize::from(app.geometry.doc.height);
    let (scroll, selected) = view_and_selection(&app);
    assert!(selected < scroll + height, "the selection is on screen, not below it");
}

#[test]
fn paging_a_document_that_cannot_scroll_selects_the_edge_block() {
    // Eight paragraphs fit on screen, so the view cannot move and half a page from the
    // top lands mid-document. Like vim, the page key goes to the end instead.
    let mut app = paragraphs_app(8);
    draw(&mut app);
    app.handle_event(&key(KeyCode::Char('d'), KeyModifiers::CONTROL)).expect("ctrl+d");
    assert_eq!(app.selected, app.open.doc.blocks.len() - 1, "ctrl+d selects the last block");
    app.handle_event(&key(KeyCode::Char('u'), KeyModifiers::CONTROL)).expect("ctrl+u");
    assert_eq!(app.selected, 0, "ctrl+u selects the first block");
}

#[test]
fn paging_through_a_block_taller_than_the_screen_selects_that_block() {
    // A code block taller than the view starts above it after one page; it is still the
    // block on screen, so paging selects it instead of leaving the selection behind.
    let code = "line\n".repeat(100);
    let source = DocumentSource::new(
        format!("intro\n\n```\n{code}```\n\nafter\n"),
        "tall.md",
        true,
        Provenance::Stdin,
    );
    let mut app = App::open(source, 60, Box::new(Discard)).expect("app opens");
    app.data_dir = scratch_data_dir();
    draw(&mut app);
    for _ in 0..6 {
        app.handle_event(&key(KeyCode::Char('d'), KeyModifiers::CONTROL)).expect("ctrl+d");
    }
    assert_eq!(app.selected, 1, "the tall code block is selected");
    let scroll = app.scroll;
    app.handle_event(&key(KeyCode::Char('j'), KeyModifiers::NONE)).expect("j");
    assert_eq!(app.selected, 2, "j continues to the block after the code");
    assert!(app.scroll >= scroll, "j moves on from the paged view instead of jumping back");
}

#[test]
fn paging_a_one_row_pane_keeps_the_selection() {
    let mut app = paragraphs_app(40);
    draw_sized(&mut app, 80, 3);
    app.handle_event(&key(KeyCode::Char('G'), KeyModifiers::NONE)).expect("G");
    let selected = app.selected;
    app.handle_event(&key(KeyCode::Char('d'), KeyModifiers::CONTROL)).expect("ctrl+d");
    assert_eq!(app.selected, selected, "a page of zero rows does not jump to the top");
}

/// A reply review over `candidates()` that records what it sends, isolated like `app`.
fn recorded_message_app() -> (App, super::review_test_support::RecordingDelivery) {
    let delivery = super::review_test_support::RecordingDelivery::default();
    let app = message_app(None, Box::new(delivery.clone()));
    (app, delivery)
}

fn keys(app: &mut App, codes: &[KeyCode]) {
    for code in codes {
        app.handle_event(&Event::Key(KeyEvent::from(*code))).expect("key");
    }
}

/// Annotate the newest reply, then open the middle one from the picker.
fn note_newest_then_open_middle(app: &mut App) {
    keys(app, &[KeyCode::Esc]);
    app.add_block_annotation(0, Kind::Comment, "on the newest".to_owned()).expect("annotate");
    keys(app, &[KeyCode::Char('p'), KeyCode::Char('j'), KeyCode::Enter]);
    assert_eq!(app.open.doc.source, "# Second\n\nmiddle message\n");
}

#[test]
fn notes_on_every_reply_are_sent_together_each_under_its_own_reply() {
    let (mut app, delivery) = recorded_message_app();
    note_newest_then_open_middle(&mut app);
    app.add_block_annotation(1, Kind::Comment, "on the middle".to_owned()).expect("annotate");
    assert_eq!(app.send_count(), 2, "both replies' notes are waiting");

    keys(&mut app, &[KeyCode::Char('E')]);
    let calls = delivery.calls.borrow();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0],
        "# Annotations on claude · message 1 of 3 (\"Third\")\n\n\
         ## Annotation 1 (line 1)\nComment on: \"# Third\"\n> on the newest\n\n\
         \n# Annotations on claude · message 2 of 3 (\"Second\")\n\n\
         ## Annotation 1 (line 3)\nComment on: \"middle message\"\n> on the middle\n\n"
    );
    assert_eq!(app.send_state, SendState::Sent);
    assert!(!app.has_unsent(), "every reply's notes were delivered");
    let status = app.status.clone().expect("status");
    assert!(status.starts_with("sent 2 annotation(s) across 2 replies"), "{status}");

    let index = app.data_dir.join("feedback").join(&app.project).join("index.jsonl");
    let text = std::fs::read_to_string(&index).expect("archived");
    let record: serde_json::Value = serde_json::from_str(text.trim()).expect("one json record");
    assert_eq!(record["surface"], "annotate-last");
    assert_eq!(record["feedback"], calls[0].as_str());
    assert_eq!(record["annotations"].as_array().expect("annotations").len(), 2);
    drop(calls);

    keys(&mut app, &[KeyCode::Char('p'), KeyCode::Char('k'), KeyCode::Enter]);
    assert!(app.open.store.all_delivered(), "the newest reply's note was marked sent too");
    keys(&mut app, &[KeyCode::Char('S')]);
    assert!(app.quit, "nothing left to send, so S closes");
    assert_eq!(delivery.calls.borrow().len(), 1, "and does not send again");
}

#[test]
fn quitting_with_notes_only_on_a_reply_that_is_not_open_asks_first() {
    let (mut app, delivery) = recorded_message_app();
    note_newest_then_open_middle(&mut app);
    assert!(app.has_unsent(), "the newest reply's note is unsent");
    keys(&mut app, &[KeyCode::Char('q')]);
    assert_eq!(app.mode, Mode::ConfirmQuit);
    assert!(!app.quit);
    keys(&mut app, &[KeyCode::Char('y')]);
    assert!(app.quit);
    let calls = delivery.calls.borrow();
    assert_eq!(calls.len(), 1, "y sends the note on the reply that is not open");
    assert!(calls[0].contains("on the newest"), "{}", calls[0]);
}

/// One reply with notes sends exactly what a review that never used the picker sends,
/// whichever reply happens to be open.
#[test]
fn a_single_annotated_reply_sends_the_same_body_as_before() {
    let expected = "# Annotations on claude · last message\n\n\
                    ## Annotation 1 (line 1)\nComment on: \"# Third\"\n> on the newest\n\n";
    let (mut app, delivery) = recorded_message_app();
    keys(&mut app, &[KeyCode::Esc]);
    app.add_block_annotation(0, Kind::Comment, "on the newest".to_owned()).expect("annotate");
    keys(&mut app, &[KeyCode::Char('E')]);
    assert_eq!(delivery.calls.borrow().as_slice(), [expected]);

    let (mut app, delivery) = recorded_message_app();
    note_newest_then_open_middle(&mut app);
    keys(&mut app, &[KeyCode::Char('E')]);
    assert_eq!(delivery.calls.borrow().as_slice(), [expected]);
    assert_eq!(app.status.as_deref(), Some("sent 1 annotation(s) → test agent"));
}

#[test]
fn a_reply_already_sent_is_not_sent_again_from_another_reply() {
    let (mut app, delivery) = recorded_message_app();
    keys(&mut app, &[KeyCode::Esc]);
    app.add_block_annotation(0, Kind::Comment, "on the newest".to_owned()).expect("annotate");
    keys(&mut app, &[KeyCode::Char('E')]);
    keys(&mut app, &[KeyCode::Char('p'), KeyCode::Char('j'), KeyCode::Enter]);
    app.add_block_annotation(1, Kind::Comment, "on the middle".to_owned()).expect("annotate");
    keys(&mut app, &[KeyCode::Char('E')]);
    let calls = delivery.calls.borrow();
    assert_eq!(calls.len(), 2);
    assert!(calls[1].contains("on the middle"), "{}", calls[1]);
    assert!(!calls[1].contains("on the newest"), "the newest reply was sent already: {}", calls[1]);
}

/// `[keys]` drives the app and its hints: the rebound key moves, the key it replaced does not.
#[test]
fn rebound_movement_keys_move_and_the_footer_names_them() {
    let mut app = app(Box::new(Discard));
    app.keys =
        toml::from_str("left = [\"j\"]\ndown = [\"k\"]\nup = [\"l\"]\nright = [\";\"]\n").expect("keys");
    keys(&mut app, &[KeyCode::Char('j')]);
    assert_eq!(app.selected, 0, "j is left now, and a column move starts the cursor");
    keys(&mut app, &[KeyCode::Esc, KeyCode::Char('k')]);
    assert_eq!(app.selected, 1);
    app.roam = true;
    let screen = draw(&mut app).join("\n");
    assert!(screen.contains("jkl; move"), "{screen}");
}

/// An unbound action leaves no bare label behind in the footer.
#[test]
fn an_unbound_action_drops_out_of_the_footer() {
    let mut app = app(Box::new(Discard));
    app.keys = toml::from_str("quit = []\n").expect("keys");
    let screen = draw(&mut app).join("\n");
    assert!(screen.contains("S send+quit "), "{screen}");
    assert!(!screen.contains("quit · ") && !screen.contains(" · quit"), "{screen}");
}

/// A ctrl binding whose letter is also a plain binding earlier in the context still runs.
#[test]
fn a_ctrl_binding_beats_the_plain_key_it_shares_a_letter_with() {
    let mut app = app(Box::new(Discard));
    app.keys = toml::from_str("bottom = [\"ctrl+k\"]\n").expect("keys");
    app.handle_event(&Event::Key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL))).expect("key");
    assert_eq!(app.selected, 1, "ctrl+k goes to the last block instead of up");
}

/// Without a file tree `quick-open` has nothing to search, so ctrl+p keeps meaning `p`.
#[test]
fn ctrl_p_in_a_reply_review_still_picks_another_reply() {
    let mut app = message_app(None, Box::new(Discard));
    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Esc))).expect("esc");
    app.handle_event(&Event::Key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL))).expect("ctrl+p");
    assert_eq!(app.mode, Mode::Pick);
}
