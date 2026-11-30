//! Marking commits in the change picker and reviewing them as one range, against real
//! repositories (the review tests' fixture), drawn on a `TestBackend`.
#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::panic, reason = "tests assert by panicking")]

use plannotator_tui_review::Scope;
use ratatui::crossterm::event::KeyCode;

use super::shown::Shown;
use super::tests::{commit, draw, keys, picking, position, press, row_with, settle, until_open};
use crate::review::tests::{Fixture, at, type_and_save};

/// The fixture with three commits on top of `init`, newest first in the picker:
/// `change b` (rows[3]), `add b` (rows[4]), `app after` (rows[5]), then `init`. `b.txt` is
/// added in one and changed in a later one. Returns the three ids, oldest first.
fn three_commits(tag: &str) -> (Fixture, [String; 3]) {
    let fixture = Fixture::new(tag);
    commit(&fixture, "app after");
    fixture.write("b.txt", "first\n");
    commit(&fixture, "add b");
    fixture.write("b.txt", "first\nsecond\n");
    commit(&fixture, "change b");
    let sha = |rev: &str| {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(fixture.repo())
            .args(["rev-parse", rev])
            .output()
            .expect("git");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    let shas = [sha("HEAD~2"), sha("HEAD~1"), sha("HEAD")];
    (fixture, shas)
}

fn short(sha: &str) -> &str {
    sha.get(..7).expect("sha")
}

fn space(shown: &mut Shown) {
    press(shown, KeyCode::Char(' '));
}

/// The cursor on the row whose text holds `subject`, from the top.
fn go_to(shown: &mut Shown, rows: &[String], subject: &str) {
    let top = position(rows, "Uncommitted");
    keys(shown, "g");
    keys(shown, &"j".repeat(position(rows, subject) - top));
}

fn footer_has(rows: &[String], text: &str) -> bool {
    rows.iter().any(|r| r.contains(text))
}

#[test]
fn space_marks_and_unmarks_a_commit_and_the_rows_between_two_marks_show_as_the_range() {
    let (fixture, [oldest, _, newest]) = three_commits("pick-range-marks");
    let mut shown = picking(&fixture);
    let rows = settle(&mut shown, 120, 20);
    assert!(!rows.iter().any(|r| r.contains('●')), "nothing marked yet:\n{}", rows.join("\n"));

    go_to(&mut shown, &rows, "change b");
    space(&mut shown);
    let rows = draw(&mut shown, 120, 20);
    assert!(row_with(&rows, "change b").contains("● "), "{}", rows.join("\n"));
    let one = format!(
        "Commit {} marked · enter reviews it · space on another commit marks a range",
        short(&newest)
    );
    assert!(footer_has(&rows, &one), "{}", rows.join("\n"));

    keys(&mut shown, "jj"); // `app after`
    space(&mut shown);
    let rows = draw(&mut shown, 120, 20);
    assert!(row_with(&rows, "change b").contains("● "), "{}", rows.join("\n"));
    assert!(row_with(&rows, "add b").contains("│ "), "the row between is in the range:\n{}", rows.join("\n"));
    assert!(row_with(&rows, "app after").contains("● "), "{}", rows.join("\n"));
    assert!(!row_with(&rows, "init").contains('│'), "{}", rows.join("\n"));
    let range = format!(
        "3 commits {}..{} · enter reviews them as one · esc clears the marks",
        short(&oldest),
        short(&newest)
    );
    assert!(footer_has(&rows, &range), "{}", rows.join("\n"));

    // `r` keeps the marks.
    keys(&mut shown, "r");
    let rows = settle(&mut shown, 120, 20);
    assert!(footer_has(&rows, &range), "{}", rows.join("\n"));

    // Unmarking the oldest leaves the newest marked alone; unmarking it too, nothing.
    space(&mut shown);
    let rows = draw(&mut shown, 120, 20);
    assert!(footer_has(&rows, &one), "{}", rows.join("\n"));
    assert!(!row_with(&rows, "add b").contains('│'), "{}", rows.join("\n"));
    go_to(&mut shown, &rows, "change b");
    space(&mut shown);
    let rows = draw(&mut shown, 120, 20);
    assert!(!rows.iter().any(|r| r.contains("marked") || r.contains('●')), "{}", rows.join("\n"));
    assert!(row_with(&rows, "change b").starts_with("▸ "), "the mark column went with the marks");
}

#[test]
fn space_on_a_row_that_is_not_a_commit_says_why_and_esc_clears_the_marks_first() {
    let (fixture, _) = three_commits("pick-range-not-commit");
    let mut shown = picking(&fixture);
    let rows = settle(&mut shown, 120, 20);
    keys(&mut shown, "g"); // Uncommitted
    space(&mut shown);
    let rows_after = draw(&mut shown, 120, 20);
    assert!(
        footer_has(&rows_after, "only commits can be marked; Uncommitted is not one"),
        "{}",
        rows_after.join("\n")
    );
    assert!(shown.picker_mut().expect("picking").marks.is_empty());

    go_to(&mut shown, &rows, "add b");
    space(&mut shown);
    assert!(!shown.picker_mut().expect("picking").marks.is_empty());
    press(&mut shown, KeyCode::Esc);
    let rows = draw(&mut shown, 120, 20);
    assert!(shown.picker_mut().expect("still picking").marks.is_empty(), "esc cleared the marks");
    assert!(!rows.iter().any(|r| r.contains('●') || r.contains("q quits")), "{}", rows.join("\n"));
    press(&mut shown, KeyCode::Esc);
    let rows = draw(&mut shown, 120, 20);
    assert!(footer_has(&rows, "q quits"), "then esc does what it did: {}", rows.join("\n"));
}

#[test]
fn enter_opens_the_cursor_row_with_no_mark_the_marked_commit_with_one_and_the_range_with_two() {
    let (fixture, [oldest, middle, newest]) = three_commits("pick-range-enter");
    let mut shown = picking(&fixture);
    let rows = settle(&mut shown, 120, 20);

    // No mark: the row under the cursor, as before.
    go_to(&mut shown, &rows, "add b");
    press(&mut shown, KeyCode::Enter);
    until_open(&mut shown);
    assert_eq!(shown.screen().expect("opened").capture.scope, Scope::Commit { sha: middle });

    // One mark: that commit, wherever the cursor is.
    keys(&mut shown, "p");
    let rows = settle(&mut shown, 120, 30);
    go_to(&mut shown, &rows, "app after");
    space(&mut shown);
    keys(&mut shown, "g");
    press(&mut shown, KeyCode::Enter);
    until_open(&mut shown);
    assert_eq!(shown.screen().expect("opened").capture.scope, Scope::Commit { sha: oldest.clone() });

    // Two marks, newest first or oldest first: the same range.
    let range = Scope::Range { from: oldest.clone(), to: newest.clone() };
    keys(&mut shown, "p");
    let rows = settle(&mut shown, 120, 30);
    go_to(&mut shown, &rows, "change b");
    space(&mut shown);
    keys(&mut shown, "jj");
    space(&mut shown);
    let picker = shown.picker_mut().expect("picking");
    assert_eq!(picker.marks.range(&picker.rows).map(|(scope, _)| scope), Some(range.clone()));
    press(&mut shown, KeyCode::Esc);
    space(&mut shown); // `app after` first
    keys(&mut shown, "kk");
    space(&mut shown); // then `change b`
    let picker = shown.picker_mut().expect("picking");
    assert_eq!(picker.marks.range(&picker.rows).map(|(scope, _)| scope), Some(range.clone()));
    press(&mut shown, KeyCode::Enter);
    until_open(&mut shown);
    let screen = shown.screen_mut().expect("the range's review");
    assert_eq!(screen.capture.scope, range);
    assert_eq!(screen.capture.commits, Some(3));
    let frame = crate::review::tests::frame(screen, 120, 30);
    let header = format!("3 commits {}..{}", short(&oldest), short(&newest));
    assert!(frame.iter().any(|r| r.contains(&header)), "the header names it:\n{}", frame.join("\n"));
    let files: Vec<&str> = screen.capture.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(files, ["app.py", "b.txt"]);
    // What the agent gets names the range too.
    crate::review::tests::settle(screen);
    at(screen, 1);
    crate::review::tests::keys(screen, "c");
    type_and_save(screen, "why sys?");
    let notes: Vec<_> = screen.store.annotations().iter().collect();
    let feedback = screen.feedback(&notes);
    let names = format!("Commits `{}` through `{}` (3 commits", short(&oldest), short(&newest));
    assert!(feedback.contains(&names), "{feedback}");
}

#[test]
fn notes_on_a_range_come_back_when_it_is_reopened_or_reloaded_and_stay_off_its_commits() {
    let (fixture, [oldest, _, newest]) = three_commits("pick-range-notes");
    let mut shown = picking(&fixture);
    let rows = settle(&mut shown, 120, 30);
    let open_range = |shown: &mut Shown, rows: &[String]| {
        go_to(shown, rows, "change b");
        space(shown);
        keys(shown, "jj");
        space(shown);
        press(shown, KeyCode::Enter);
        until_open(shown);
    };
    open_range(&mut shown, &rows);
    {
        let screen = shown.screen_mut().expect("the range's review");
        crate::review::tests::settle(screen);
        at(screen, 1);
        crate::review::tests::keys(screen, "c");
        type_and_save(screen, "one note for the range");
        assert_eq!(screen.store.annotations().len(), 1);
        // `r` reads the range again and keeps the note.
        crate::review::tests::keys(screen, "r");
        assert!(screen.status.as_deref().is_some_and(|s| s.starts_with("reloaded")), "{:?}", screen.status);
        assert_eq!(screen.capture.scope, Scope::Range { from: oldest.clone(), to: newest.clone() });
        assert_eq!(screen.store.annotations().len(), 1);
    }

    // The newest commit alone is a review of its own, without the range's note.
    keys(&mut shown, "p");
    let rows = settle(&mut shown, 120, 30);
    go_to(&mut shown, &rows, "change b");
    press(&mut shown, KeyCode::Enter);
    until_open(&mut shown);
    let screen = shown.screen_mut().expect("the commit's review");
    assert_eq!(screen.capture.scope, Scope::Commit { sha: newest.clone() });
    assert_eq!(screen.store.annotations().len(), 0, "the range's note is not on its commit");
    let frame = crate::review::tests::frame(screen, 120, 30);
    let kept = format!("1 unsent note kept on 3 commits {}..{}", short(&oldest), short(&newest));
    assert!(frame.iter().any(|r| r.contains(&kept)), "{}", frame.join("\n"));

    // The same range again: its note is back.
    keys(&mut shown, "p");
    let rows = settle(&mut shown, 120, 30);
    open_range(&mut shown, &rows);
    let screen = shown.screen().expect("the range again");
    assert_eq!(screen.capture.scope, Scope::Range { from: oldest, to: newest });
    let notes: Vec<Option<&str>> = screen.store.annotations().iter().map(|n| n.text.as_deref()).collect();
    assert_eq!(notes, [Some("one note for the range")]);
}
