//! Scrolling the document while a text box is open: the box stays where it is, and what is
//! written lands where it was started.

#![allow(clippy::expect_used, clippy::panic, reason = "tests assert by panicking")]

use std::path::PathBuf;

use plannotator_tui_schema::Kind;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};

use super::review_test_support::{click, draw, file_app, folder_app, press, reopen};
use super::{App, Focus, Mode};

const SIZE: (u16, u16) = (100, 20);

fn long(root: &std::path::Path, app: &mut App) {
    let text: String = (1..=60).map(|n| ["paragraph ", &n.to_string(), ".\n\n"].concat()).collect();
    std::fs::write(root.join("docs/a.md"), text).expect("document");
    reopen(app);
}

fn long_app(tag: &str) -> (PathBuf, App) {
    let (root, mut app, _) = file_app(tag);
    long(&root, &mut app);
    (root, app)
}

fn key(app: &mut App, code: KeyCode) {
    app.handle_event(&Event::Key(KeyEvent::from(code))).expect("key");
}

fn paste(app: &mut App, text: &str) {
    app.handle_event(&Event::Paste(text.to_owned())).expect("paste");
}

fn wheel(app: &mut App, kind: MouseEventKind, column: u16) {
    let mouse = MouseEvent { kind, column, row: 8, modifiers: KeyModifiers::NONE };
    app.handle_event(&Event::Mouse(mouse)).expect("wheel");
}

/// Where the box's title is on screen.
fn box_at(app: &mut App, title: &str) -> (usize, usize) {
    let screen = draw(app, SIZE.0, SIZE.1);
    let found = screen.lines().enumerate().find_map(|(row, line)| Some((row, line.find(title)?)));
    let (row, byte) = found.unwrap_or_else(|| panic!("no {title:?} box in\n{screen}"));
    let line = screen.lines().nth(row).unwrap_or_default();
    (row, line.get(..byte).unwrap_or_default().chars().count())
}

/// Scroll far down and part of the way back; the box must not move at any step.
fn scroll_away(app: &mut App, title: &str) {
    let at = box_at(app, title);
    let before = app.scroll;
    for _ in 0..12 {
        wheel(app, MouseEventKind::ScrollDown, 10);
        assert_eq!(box_at(app, title), at, "the box stays at scroll {}", app.scroll);
    }
    assert_eq!(app.scroll, before + 36);
    wheel(app, MouseEventKind::ScrollUp, 10);
    assert_eq!(app.scroll, before + 33);
    assert_eq!(box_at(app, title), at);
}

#[test]
fn the_wheel_scrolls_under_the_comment_box_and_the_comment_lands_on_the_selection() {
    let (root, mut app) = long_app("writing-comment");
    draw(&mut app, SIZE.0, SIZE.1);
    app.select_quote_for_snapshot("paragraph 5").expect("select");
    press(&mut app, 'c');
    paste(&mut app, "before after");
    for _ in 0.." after".len() {
        key(&mut app, KeyCode::Left);
    }
    scroll_away(&mut app, "comment \u{b7}");
    assert_eq!((&app.mode, app.focus), (&Mode::Compose, Focus::Document));
    paste(&mut app, " and");
    key(&mut app, KeyCode::Enter);
    let placed = app.open.store.placed();
    let note = placed.first().expect("saved");
    assert_eq!(note.annotation.body, "before and after", "the draft and its cursor survive");
    assert_eq!(app.open.doc.source.get(note.range.clone()), Some("paragraph 5"));
    drop(placed);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_wheel_scrolls_under_the_other_boxes_too_and_clicks_do_nothing() {
    let (root, mut app) = long_app("writing-others");
    app.add_quote_annotation("paragraph 4", Kind::Comment, "a note".into()).expect("note");
    draw(&mut app, SIZE.0, SIZE.1);
    press(&mut app, 'M');
    scroll_away(&mut app, "comment on the whole");
    key(&mut app, KeyCode::Esc);

    for (open, title) in [('e', "edit \u{b7}"), ('I', "image path")] {
        app.scroll = 0;
        app.focus = Focus::Rail;
        draw(&mut app, SIZE.0, SIZE.1);
        press(&mut app, open);
        scroll_away(&mut app, title);
        let doc = app.geometry.doc;
        click(&mut app, doc);
        assert!(app.selection.is_none() && app.writing(), "a click is ignored");
        assert_eq!(app.focus, Focus::Rail);
        key(&mut app, KeyCode::Esc);
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_next_box_opens_at_its_own_text_after_one_was_scrolled_under() {
    let (root, mut app) = long_app("writing-next");
    draw(&mut app, SIZE.0, SIZE.1);
    app.select_quote_for_snapshot("paragraph 5").expect("select");
    press(&mut app, 'c');
    wheel(&mut app, MouseEventKind::ScrollDown, 10);
    key(&mut app, KeyCode::Esc);
    let screen = draw(&mut app, SIZE.0, SIZE.1);
    let row = |needle: &str| screen.lines().position(|line| line.contains(needle)).expect("on screen");
    assert_eq!(row("looks good (") + 1, row("paragraph 5."), "the toolbar is back at the text:\n{screen}");
    app.select_quote_for_snapshot("paragraph 9").expect("select");
    press(&mut app, 'c');
    let (title, _) = box_at(&mut app, "comment \u{b7}");
    let screen = draw(&mut app, SIZE.0, SIZE.1);
    let text = screen.lines().position(|line| line.contains("paragraph 9.")).expect("on screen");
    assert_eq!(title + 3, text, "{screen}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn page_keys_scroll_under_the_box_by_half_a_page() {
    let (root, mut app) = long_app("writing-page");
    draw(&mut app, SIZE.0, SIZE.1);
    press(&mut app, 'c');
    paste(&mut app, "draft");
    let at = box_at(&mut app, "comment \u{b7}");
    let half = usize::from(app.geometry.doc.height / 2);
    key(&mut app, KeyCode::PageDown);
    assert_eq!((app.scroll, app.selected), (half, 0));
    assert_eq!(box_at(&mut app, "comment \u{b7}"), at);
    key(&mut app, KeyCode::PageUp);
    assert_eq!((app.scroll, app.compose.value().as_str()), (0, "draft"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn over_the_tree_the_wheel_scrolls_the_tree() {
    let (root, mut app, _) = folder_app("writing-tree");
    long(&root, &mut app);
    for n in 0..40 {
        std::fs::write(root.join(format!("docs/file{n:02}.md")), "x\n").expect("file");
    }
    app.tree = Some(crate::tree::Tree::scan(&root.join("docs")).expect("tree"));
    app.tree_visible = Some(true);
    draw(&mut app, 140, SIZE.1);
    press(&mut app, 'c');
    draw(&mut app, 140, SIZE.1);
    wheel(&mut app, MouseEventKind::ScrollDown, 5);
    assert_eq!((app.tree_scroll, app.scroll), (3, 0));
    assert_eq!(app.mode, Mode::Compose);
    let _ = std::fs::remove_dir_all(&root);
}
