//! Approve under `--gate`: what the agent hears, what the archive records, and that only a
//! gated review offers it.

use ratatui::crossterm::event::{MouseButton, MouseEventKind};

use super::mouse_flow::mouse;
use super::*;

const APPROVED: &str = "# Code Review\n\nCode review completed — no changes requested.";

fn gated(fixture: &Fixture) -> Screen {
    let mut screen = fixture.open();
    screen.gate = true;
    screen
}

fn note(screen: &mut Screen, line: u32, text: &str) {
    at(screen, line);
    keys(screen, "c");
    type_and_save(screen, text);
}

fn archived(fixture: &Fixture) -> serde_json::Value {
    let index = fixture.data().join("feedback").join("repo").join("index.jsonl");
    let last = read(&index).lines().last().map(str::to_owned).expect("an archived line");
    serde_json::from_str(&last).expect("JSON")
}

#[test]
fn approving_with_no_notes_tells_the_agent_and_ends_the_review() {
    let fixture = Fixture::new("approve-bare");
    let mut screen = gated(&fixture);
    assert_eq!(screen.approve_label().as_deref(), Some("Approve (A)"));
    keys(&mut screen, "A");
    assert_eq!(fixture.sent(), [APPROVED]);
    assert!(screen.quit, "the review ends");
    assert_eq!(archived(&fixture)["decision"], "lgtm");
}

#[test]
fn unsent_notes_ride_along_as_approval_notes_and_count_as_sent() {
    let fixture = Fixture::new("approve-notes");
    let mut screen = gated(&fixture);
    note(&mut screen, 9, "sent before");
    keys(&mut screen, "E");
    note(&mut screen, 14, "argv may be empty");
    assert_eq!(screen.approve_label().as_deref(), Some("Approve with 1 note (A)"));
    keys(&mut screen, "A");
    let sent = fixture.sent();
    let approval = sent.last().expect("the approval");
    assert!(approval.starts_with("# Code Review — Approved with Notes\n\n"), "{approval}");
    assert!(approval.contains("argv may be empty") && !approval.contains("sent before"), "{approval}");
    assert!(screen.quit);
    let line = archived(&fixture);
    assert_eq!(
        (line["decision"].as_str(), line["annotations"].as_array().map(Vec::len)),
        (Some("approved-with-notes"), Some(1))
    );
    assert!(fixture.open().store.pending().is_empty(), "the approval delivered the note");
}

#[test]
fn a_refused_approval_keeps_the_review_open() {
    let fixture = Fixture::new("approve-blocked");
    fixture.agent.outcome.set(Outcome::Blocked);
    let mut screen = gated(&fixture);
    keys(&mut screen, "A");
    assert!(!screen.quit);
    let status = screen.status.clone().unwrap_or_default();
    assert!(status.contains("at a dialog") && status.contains("A retry"), "{status}");
}

#[test]
fn the_header_button_approves_and_only_a_gated_review_has_it() {
    let fixture = Fixture::new("approve-button");
    let mut plain = fixture.open();
    let rows = frame(&mut plain, 140, 24);
    assert!(!rows[0].contains("Approve"), "{}", rows[0]);
    assert_eq!(plain.approve_label(), None);
    keys(&mut plain, "A");
    assert!(fixture.sent().is_empty() && !plain.quit, "A does nothing without --gate");

    let mut screen = gated(&fixture);
    let rows = frame(&mut screen, 140, 24);
    let header = &rows[0];
    let approve = header.find(" Approve (A) ").expect("the button");
    assert!(approve < header.find(" Send ").expect("send"), "Approve sits before Send: {header}");
    let button = screen.geometry.approve_button.expect("drawn");
    mouse(&mut screen, MouseEventKind::Down(MouseButton::Left), (button.x + 1, button.y));
    assert_eq!(fixture.sent(), [APPROVED]);
    assert!(screen.quit);
}
