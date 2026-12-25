//! `change-comment` in documents and replies: a comment on the whole of it, which every path
//! that counts, sends, keeps or clears notes includes.

#![allow(clippy::expect_used, clippy::indexing_slicing, reason = "tests assert by panicking")]

use plannotator_tui_schema::Kind;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};

use super::review_test_support::{
    RecordingDelivery, click, draw, file_app, folder_app, press, reopen, reply_app,
};
use super::step_tests::{reply_review, three};
use super::{App, Focus, Mode, Open, read_file};
use crate::gate::Gate;
use crate::store::{Location, Store};

fn key(app: &mut App, code: KeyCode) {
    app.handle_event(&Event::Key(KeyEvent::from(code))).expect("key");
}

fn type_and_save(app: &mut App, text: &str) {
    app.handle_event(&Event::Paste(text.to_owned())).expect("paste");
    key(app, KeyCode::Enter);
}

fn comment_on_all(app: &mut App, text: &str) {
    press(app, 'M');
    assert_eq!(app.mode, Mode::ComposeGlobal);
    type_and_save(app, text);
    assert_eq!(app.mode, Mode::Browse);
}

fn row_of(screen: &str, needle: &str) -> usize {
    screen.lines().position(|row| row.contains(needle)).expect("on screen")
}

#[test]
fn the_export_is_unchanged_without_one_and_ends_with_it_otherwise() {
    let (root, mut app, delivery) = reply_app("global-export");
    app.add_quote_annotation("two", Kind::Comment, "why two?".into()).expect("note");
    let inline =
        "# Annotations on agent reply\n\n## Annotation 1 (line 3)\nComment on: \"two\"\n> why two?\n\n";
    assert_eq!(app.feedback(), inline);
    comment_on_all(&mut app, "Revise it.\n# Not a heading");
    comment_on_all(&mut app, "Then wait.");
    let both = format!("{inline}## Global comments\n> Revise it.\n> # Not a heading\n\n> Then wait.\n\n");
    assert_eq!(app.feedback(), both);
    press(&mut app, 'E');
    assert_eq!(*delivery.calls.borrow(), [both]);
    assert_eq!(app.status.as_deref(), Some("sent 3 annotation(s) → test agent"));
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn e_and_s_send_one_on_its_own_and_the_archive_counts_it() {
    let alone = "# Annotations on agent reply\n\n## Global comments\n> Looks right, go on.\n\n";
    for send in ['E', 'S'] {
        let (root, mut app, delivery) = reply_app("global-alone");
        comment_on_all(&mut app, "Looks right, go on.");
        press(&mut app, send);
        assert_eq!(*delivery.calls.borrow(), [alone]);
        assert_eq!(app.quit, send == 'S');
        let index = app.data_dir.join("feedback").join(&app.project).join("index.jsonl");
        let line = std::fs::read_to_string(index).expect("history");
        let record: serde_json::Value = serde_json::from_str(line.trim()).expect("JSON");
        assert_eq!(record["annotations"][0]["text"], "Looks right, go on.");
        assert_eq!(record["annotations"][0]["scope"], "general");
        std::fs::remove_dir_all(root).expect("cleanup");
    }
}

#[test]
fn an_empty_or_cancelled_comment_adds_nothing() {
    let (root, mut app, _) = file_app("global-empty");
    press(&mut app, 'M');
    key(&mut app, KeyCode::Enter);
    press(&mut app, 'M');
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.mode, Mode::Browse);
    assert_eq!(app.open.store.len(), 0);
    assert_eq!(app.feedback(), "No annotations.");
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn each_reply_keeps_its_own_when_stepping_and_both_are_sent() {
    let mut app = reply_review(three());
    let delivery = RecordingDelivery::default();
    app.delivery = Box::new(delivery.clone());
    comment_on_all(&mut app, "on the third");
    press(&mut app, '[');
    assert_eq!(app.open.store.len(), 0, "the older reply starts without one");
    comment_on_all(&mut app, "on the second");
    press(&mut app, ']');
    let bodies: Vec<_> = app.open.store.globals().iter().map(|note| note.body.clone()).collect();
    assert_eq!(bodies, ["on the third"]);
    assert_eq!(app.send_count(), 2, "both replies count");
    press(&mut app, 'E');
    assert_eq!(
        *delivery.calls.borrow(),
        ["# Annotations on claude · message 1 of 3 (\"Third\")\n\n## Global comments\n> on the third\n\n\n\
          # Annotations on claude · message 2 of 3 (\"Second\")\n\n## Global comments\n> on the second\n\n"]
    );
    let _ = std::fs::remove_dir_all(&app.data_dir);
}

#[test]
fn each_file_of_a_folder_keeps_its_own_across_a_reopen_and_e_sends_them_all() {
    let (root, mut app, delivery) = folder_app("global-folder");
    let (a, b) = (root.join("docs/a.md"), root.join("docs/b.md"));
    std::fs::write(&b, "beta\n").expect("second file");
    comment_on_all(&mut app, "on a");
    app.open_file_path(&b).expect("open b");
    assert_eq!(app.open.store.len(), 0);
    comment_on_all(&mut app, "on b");
    app.open_file_path(&a).expect("back to a");
    assert_eq!(app.open.store.globals()[0].body, "on a");
    assert_eq!(app.send_count(), 2);
    let text = "# Annotations on a.md\n\n## Global comments\n> on a\n\n\n\
                # Annotations on b.md\n\n## Global comments\n> on b\n\n\n";
    assert_eq!(app.folder_feedback().expect("export"), text);
    press(&mut app, 'E');
    assert_eq!(*delivery.calls.borrow(), [text]);
    assert_eq!(app.send_count(), 0);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn a_saved_one_survives_reopening_even_when_the_text_changes_and_can_be_finished_and_restored() {
    let (root, mut app, _) = file_app("global-saved");
    comment_on_all(&mut app, "keep me");
    let path = root.join("docs/a.md");
    std::fs::write(&path, "# Rewritten\n").expect("edit");
    reopen(&mut app);
    assert_eq!(app.open.store.globals()[0].body, "keep me");
    assert_eq!(app.open.store.orphans(), 0, "no text to lose");
    assert_eq!(app.send_count(), 1);
    press(&mut app, 'E');
    press(&mut app, 'F');
    assert_eq!(app.open.store.len(), 0, "sent, so finished");
    press(&mut app, 'H');
    let screen = draw(&mut app, 100, 24);
    assert!(screen.contains("whole document") && screen.contains("keep me"), "{screen}");
    key(&mut app, KeyCode::Enter);
    app.open = Open::new(read_file(&path).expect("read"), 100, &app.data_dir, &app.project).expect("reopen");
    assert_eq!(app.open.store.globals()[0].body, "keep me");
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn a_record_saved_before_global_comments_loads_and_keeps_its_shape() {
    let (root, mut app, _) = file_app("global-old-record");
    app.add_quote_annotation("one", Kind::Comment, "old note".into()).expect("note");
    let record = Location::for_file(&app.data_dir, &app.project, &root.join("docs/a.md")).record;
    let before = std::fs::read_to_string(&record).expect("record");
    assert!(!before.contains("\"global\""), "a note on text does not name the field: {before}");
    reopen(&mut app);
    assert_eq!((app.open.store.placed().len(), app.open.store.globals().len()), (1, 0));
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn the_rail_shows_it_apart_and_edits_and_removes_it_like_any_note() {
    let (root, mut app, _) = file_app("global-rail");
    app.add_quote_annotation("one", Kind::Comment, "inline note".into()).expect("note");
    comment_on_all(&mut app, "for all of it");
    let screen = draw(&mut app, 120, 24);
    let (heading, all, inline) =
        (row_of(&screen, "Whole document"), row_of(&screen, "for all of it"), row_of(&screen, "inline note"));
    assert!(heading < all && all < inline, "{screen}");
    assert!(screen.contains("2 annotations"), "{screen}");

    key(&mut app, KeyCode::Tab);
    assert_eq!(app.focus, Focus::Rail);
    press(&mut app, 'e');
    app.handle_event(&Event::Paste(", please".into())).expect("paste");
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.open.store.globals()[0].body, "for all of it, please");
    press(&mut app, 'j');
    press(&mut app, 'e');
    assert_eq!(app.compose.value(), "inline note", "down goes on to the notes on the text");
    key(&mut app, KeyCode::Esc);

    draw(&mut app, 120, 24);
    let bubble = app.geometry.bubbles[0].0;
    click(&mut app, bubble);
    press(&mut app, 'x');
    assert_eq!(app.open.store.globals().len(), 0);
    let screen = draw(&mut app, 120, 24);
    assert!(screen.contains("inline note") && !screen.contains("Whole document"), "{screen}");
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn a_rail_too_short_for_all_of_them_keeps_the_selected_one_and_the_inline_notes_in_view() {
    let (root, mut app, _) = file_app("global-many");
    app.add_quote_annotation("one", Kind::Comment, "inline note".into()).expect("note");
    for n in 1..=5 {
        comment_on_all(&mut app, &format!("whole {n}"));
    }
    let screen = draw(&mut app, 120, 16);
    assert!(screen.contains("whole 5"), "the newest is selected:\n{screen}");
    assert!(screen.contains("of 5"), "the heading says some are not shown:\n{screen}");
    assert!(screen.contains("inline note"), "{screen}");
    key(&mut app, KeyCode::Tab);
    for _ in 0..4 {
        press(&mut app, 'k');
    }
    assert!(draw(&mut app, 120, 16).contains("whole 1"), "moving up shows the first");
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn quitting_asks_about_it_and_clear_all_counts_and_clears_it() {
    let (root, mut app, _) = reply_app("global-quit");
    comment_on_all(&mut app, "unsent");
    press(&mut app, 'q');
    assert_eq!(app.mode, Mode::ConfirmQuit);
    key(&mut app, KeyCode::Esc);
    press(&mut app, 'x');
    assert_eq!(app.open.store.len(), 1, "clearing a block leaves it");
    press(&mut app, 'X');
    assert_eq!(app.mode, Mode::ConfirmClearAll);
    assert!(draw(&mut app, 120, 24).contains("clear all 1 annotation(s)"), "the question counts it");
    press(&mut app, 'y');
    assert_eq!(app.open.store.len(), 0);
    press(&mut app, 'q');
    assert!(app.quit, "nothing left to ask about");
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn an_approval_carries_it() {
    let (root, mut app, delivery) = file_app("global-approve");
    app.gate = Gate::Approve;
    comment_on_all(&mut app, "ship it after lunch");
    assert_eq!(app.approve_label(), "Approve with 1 note (A)");
    press(&mut app, 'A');
    let sent = delivery.calls.borrow().join("");
    assert!(sent.contains("## Global comments\n> ship it after lunch\n"), "{sent}");
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn the_box_names_what_it_is_on_and_stays_off_a_waiting_selection() {
    let (root, mut app, _) = reply_app("global-title");
    app.select_quote_for_snapshot("one").expect("select");
    press(&mut app, 'M');
    let screen = draw(&mut app, 100, 24);
    assert!(screen.contains("comment on the whole reply"), "{screen}");
    assert!(row_of(&screen, "comment on the whole reply") > row_of(&screen, "two"), "{screen}");
    type_and_save(&mut app, "all of it");
    assert_eq!(app.open.store.placed().len(), 0, "not on the selection");
    assert_eq!(app.open.store.globals().len(), 1);

    let (file_root, mut app, _) = file_app("global-title-file");
    app.ui.comment_width = 38;
    press(&mut app, 'M');
    let screen = draw(&mut app, 100, 24);
    assert!(screen.contains("comment on the whole document"), "{screen}");
    assert!(screen.contains("esc cancels"), "the narrowest box still names its keys:\n{screen}");
    std::fs::remove_dir_all(root).expect("cleanup");
    std::fs::remove_dir_all(file_root).expect("cleanup");
}

#[test]
fn counts_on_disk_include_it() {
    let (root, mut app, _) = file_app("global-count");
    comment_on_all(&mut app, "one of one");
    let location = Location::for_file(&app.data_dir, &app.project, &root.join("docs/a.md"));
    assert_eq!(Store::count_at(&location), 1);
    std::fs::remove_dir_all(root).expect("cleanup");
}
