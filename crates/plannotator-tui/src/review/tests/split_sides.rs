//! In a split diff the cursor stays on the side a new or a deleted file has lines on, where
//! its bar is drawn, however it gets there.

use diffs_rs::engine::DiffRowKind;
use plannotator_tui_review::Side;
use ratatui::crossterm::event::{MouseButton, MouseEventKind};

use super::mouse_flow::mouse;
use super::*;

const BAR: char = '\u{258e}';

/// `app.py` changed, `gone.txt` deleted and `fresh.txt` new.
fn one_sided(tag: &str) -> Fixture {
    let fixture = Fixture::new(tag);
    fixture.write("gone.txt", "gone one\ngone two\n");
    fixture.git(&["add", "gone.txt"]);
    fixture.git(&["-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "-qm", "gone"]);
    std::fs::remove_file(fixture.repo().join("gone.txt")).expect("delete");
    fixture.write("fresh.txt", "fresh one\nfresh two\n");
    fixture
}

fn on(screen: &Screen) -> Option<(String, Side, u32)> {
    let lines = screen.diff.cursor().expect("cursor")?;
    Some((lines.path, lines.side, lines.first))
}

/// `n` until the cursor is in `path`, then `j` onto its first line.
fn into(screen: &mut Screen, path: &str) {
    let file = |screen: &Screen| {
        let row = screen.diff.cursor_row().expect("cursor");
        (screen.diff.paths()[row.file].clone(), row.kind)
    };
    for _ in 0..4 {
        if file(screen).0 == path {
            break;
        }
        keys(screen, "n");
    }
    for _ in 0..3 {
        if file(screen).1 == DiffRowKind::Code {
            break;
        }
        keys(screen, "j");
    }
    assert_eq!(file(screen), (path.to_owned(), DiffRowKind::Code), "{:?}", screen.diff.paths());
}

/// The old (left) and the new (right) pane of the drawn row showing `text`.
fn panes(screen: &Screen, rows: &[String], text: &str) -> (String, String) {
    let row = diff_side(screen, row_with(rows, text));
    let (old, new) = row.split_once('\u{2502}').expect("two panes");
    (old.to_owned(), new.to_owned())
}

#[test]
fn in_a_split_diff_the_cursor_stays_on_the_side_a_new_or_a_deleted_file_has_lines_on() {
    let fixture = one_sided("split-sides");
    let mut screen = fixture.open();
    let (cols, rows) = (160, 40);
    frame(&mut screen, cols, rows);
    assert!(screen.diff.split());

    // From the old side of the changed file into the new one.
    screen.diff.reveal("app.py", Side::Old, 1).expect("old line 1");
    into(&mut screen, "fresh.txt");
    let shown = frame(&mut screen, cols, rows);
    assert_eq!(on(&screen), Some(("fresh.txt".into(), Side::New, 1)), "{shown:#?}");
    let (old, new) = panes(&screen, &shown, "fresh one");
    assert!(new.starts_with(BAR) && !old.starts_with(BAR), "the bar on the new side: {shown:#?}");
    // `h` has no old side to go to.
    keys(&mut screen, "h");
    assert_eq!(on(&screen), Some(("fresh.txt".into(), Side::New, 1)), "h stays");
    assert_eq!(screen.status.as_deref(), Some("this file has no old side"));
    // A click on the empty old pane is a click on the row's new line.
    let y = shown.iter().position(|r| r.contains("fresh two")).expect("its row") as u16;
    let at = (screen.geometry.diff.x + 4, y);
    mouse(&mut screen, MouseEventKind::Down(MouseButton::Left), at);
    mouse(&mut screen, MouseEventKind::Up(MouseButton::Left), at);
    let shown = frame(&mut screen, cols, rows);
    assert_eq!(on(&screen), Some(("fresh.txt".into(), Side::New, 2)), "{shown:#?}");
    assert!(panes(&screen, &shown, "fresh two").1.starts_with(BAR), "{shown:#?}");

    // The mirror: from the new side into the deleted file, onto its old side.
    screen.diff.reveal("app.py", Side::New, 1).expect("new line 1");
    into(&mut screen, "gone.txt");
    let shown = frame(&mut screen, cols, rows);
    assert_eq!(on(&screen), Some(("gone.txt".into(), Side::Old, 1)), "{shown:#?}");
    let (old, new) = panes(&screen, &shown, "gone one");
    assert!(old.starts_with(BAR) && !new.starts_with(BAR), "the bar on the old side: {shown:#?}");
    keys(&mut screen, "l");
    assert_eq!(on(&screen), Some(("gone.txt".into(), Side::Old, 1)), "l stays");
    assert_eq!(screen.status.as_deref(), Some("this file has no new side"));

    // A changed file is as it was: `h` goes to the old side of an added line, empty there.
    screen.diff.reveal("app.py", Side::New, 1).expect("the added import");
    keys(&mut screen, "h");
    let row = screen.diff.cursor_row().expect("cursor");
    assert_eq!((row.side, row.new_line), (diffs_rs::engine::Side::Old, Some(1)), "{row:?}");
}

#[test]
fn a_changed_file_with_only_added_lines_is_not_taken_for_a_new_one() {
    let fixture = Fixture::new("split-sides-added-only");
    fixture.git(&["config", "diff.context", "0"]);
    fixture.write("more.txt", "a\nb\n");
    fixture.git(&["add", "more.txt"]);
    fixture.git(&["-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "-qm", "more"]);
    fixture.write("more.txt", "a\nx\nb\n");
    let mut screen = fixture.open();
    frame(&mut screen, 160, 40);
    assert!(screen.diff.split());
    // Its one hunk, `@@ -1,0 +2 @@`, has no old lines; the file still has an old side.
    screen.diff.reveal("more.txt", Side::New, 2).expect("the added line");
    keys(&mut screen, "h");
    let row = screen.diff.cursor_row().expect("cursor");
    assert_eq!(
        (row.path.as_str(), row.side),
        ("more.txt", diffs_rs::engine::Side::Old),
        "{:?}",
        screen.status
    );
}

#[test]
fn a_layout_change_or_a_resize_to_split_puts_the_cursor_on_a_new_files_side_before_any_move() {
    let fixture = one_sided("split-sides-layout");
    let mut screen = fixture.open();
    let side = |screen: &Screen| {
        let row = screen.diff.cursor_row().expect("cursor");
        (screen.diff.paths()[row.file].clone(), row.kind, row.side)
    };
    let fresh = |side| ("fresh.txt".to_owned(), DiffRowKind::Header, side);
    // Unified, from the old side of the changed file onto the new file's heading.
    frame(&mut screen, 100, 40);
    screen.diff.reveal("app.py", Side::Old, 1).expect("old line 1");
    keys(&mut screen, "n");
    assert_eq!(side(&screen), fresh(diffs_rs::engine::Side::Old), "unified keeps the side");
    // Wide enough for split.
    frame(&mut screen, 160, 40);
    assert_eq!(side(&screen), fresh(diffs_rs::engine::Side::New), "resized to split");

    // The same with `u`.
    keys(&mut screen, "u");
    frame(&mut screen, 160, 40);
    assert!(!screen.diff.split());
    screen.diff.reveal("app.py", Side::Old, 1).expect("old line 1");
    keys(&mut screen, "n");
    assert_eq!(side(&screen), fresh(diffs_rs::engine::Side::Old));
    keys(&mut screen, "u");
    frame(&mut screen, 160, 40);
    assert_eq!(side(&screen), fresh(diffs_rs::engine::Side::New), "u to split");
}
