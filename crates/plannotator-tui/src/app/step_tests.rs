//! `older-message` and `newer-message`: stepping through the agent's replies without the
//! picker in the way.

#![allow(clippy::expect_used, reason = "tests assert by panicking")]

use std::sync::atomic::{AtomicUsize, Ordering};

use plannotator_tui_hosts::{Message, Reply, Role};
use plannotator_tui_schema::Kind;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};

use super::{App, Focus, Mode};
use crate::delivery::Discard;

fn reply(id: &str, text: &str, minute: u32) -> Reply {
    Reply {
        message: Message {
            id: id.to_owned(),
            role: Role::Assistant,
            text: text.to_owned(),
            at: Some(format!("2026-08-28T12:{minute:02}:00.000Z")),
        },
        prompt: None,
    }
}

/// A reply review over `replies` (newest first), past the picker, isolated from the
/// developer's data.
pub(super) fn reply_review(replies: Vec<Reply>) -> App {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let mut app =
        App::open_message("claude", "/tmp/transcript.jsonl", None, replies, 80, Box::new(Discard), true)
            .expect("opens");
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    app.data_dir = std::env::temp_dir().join(format!("plannotator-tui-step-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&app.data_dir);
    app
}

pub(super) fn three() -> Vec<Reply> {
    vec![
        reply("m3", "# Third\n\nnewest message\n", 41),
        reply("m2", "# Second\n\nmiddle message\n", 38),
        reply("m1", "# First\n\noldest message\n", 30),
    ]
}

fn key(app: &mut App, c: char) {
    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Char(c)))).expect("key");
}

#[test]
fn brackets_step_to_the_older_and_newer_reply_without_the_picker() {
    let mut app = reply_review(three());
    assert_eq!(app.open.doc.source, "# Third\n\nnewest message\n");

    key(&mut app, '[');
    assert_eq!(app.mode, Mode::Browse, "no picker in the way");
    assert_eq!(app.open.doc.source, "# Second\n\nmiddle message\n");
    assert_eq!(app.status.as_deref(), Some("message 2 of 3"));

    key(&mut app, '[');
    assert_eq!(app.open.doc.source, "# First\n\noldest message\n");

    key(&mut app, ']');
    assert_eq!(app.open.doc.source, "# Second\n\nmiddle message\n");
    assert_eq!(app.status.as_deref(), Some("message 2 of 3"));
}

#[test]
fn stepping_past_either_end_stays_put_and_says_which_end() {
    let mut app = reply_review(three());
    key(&mut app, ']');
    assert_eq!(app.open.doc.source, "# Third\n\nnewest message\n");
    assert_eq!(app.status.as_deref(), Some("message 1 of 3 is the newest"));

    key(&mut app, '[');
    key(&mut app, '[');
    key(&mut app, '[');
    assert_eq!(app.open.doc.source, "# First\n\noldest message\n");
    assert_eq!(app.status.as_deref(), Some("message 3 of 3 is the oldest"));
}

#[test]
fn notes_on_a_reply_are_still_there_after_stepping_away_and_back() {
    let mut app = reply_review(three());
    app.add_block_annotation(0, Kind::Comment, "keep me".to_owned()).expect("annotate");

    key(&mut app, '[');
    assert!(app.open.store.placed().is_empty(), "the older reply has its own notes");
    key(&mut app, ']');

    assert_eq!(app.open.doc.source, "# Third\n\nnewest message\n");
    assert_eq!(app.open.store.placed().len(), 1, "a reply review only holds annotations in memory");
}

#[test]
fn stepping_from_the_notes_to_a_reply_without_any_gives_the_keys_back_to_the_reply() {
    let mut app = reply_review(three());
    app.add_block_annotation(0, Kind::Comment, "keep me".to_owned()).expect("annotate");
    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Tab))).expect("tab");
    assert_eq!(app.focus, Focus::Rail, "tab moves to the notes");

    key(&mut app, '[');
    assert_eq!(app.focus, Focus::Document, "the older reply has no notes to stay on");
    key(&mut app, 'j');
    assert_eq!(app.selected, 1, "j moves down the reply, not down an empty rail");
}

#[test]
fn the_picker_opens_on_the_reply_stepped_to() {
    let mut app = reply_review(three());
    key(&mut app, '[');
    key(&mut app, 'p');
    assert_eq!(app.mode, Mode::Pick);
    assert_eq!(app.pick_cursor, 1);

    app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Esc))).expect("esc");
    assert_eq!(app.open.doc.source, "# Second\n\nmiddle message\n", "esc keeps the reply stepped to");
}

#[test]
fn a_single_reply_has_nowhere_to_step() {
    let mut app = reply_review(vec![reply("m1", "# Only\n\nthe one reply\n", 30)]);
    key(&mut app, '[');
    assert_eq!(app.open.doc.source, "# Only\n\nthe one reply\n");
    assert_eq!(app.mode, Mode::Browse);
}
