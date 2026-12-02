//! Approve under `--gate`: what the agent hears, what the archive records, where it goes
//! with no agent named, and that only a gated review offers it.

use plannotator_tui_review::REVIEW_SUFFIX;
use ratatui::crossterm::event::{MouseButton, MouseEventKind};

use super::mouse_flow::mouse;
use super::*;
use crate::delivery::{Clipboard, test_clipboard};
use crate::herdr::agents::{HerdrAgents, fake_herdr};
use crate::program_status::{Reporter, Status};
use crate::review::Mode;
use crate::review::approve::review_approval_message;
use crate::ui::agent_picker::{AgentFinder, Reach};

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

/// As `review --gate` opens with nothing naming a target: the clipboard to fall back on, and
/// `herdr` (when given) the only agents within reach.
fn unnamed(fixture: &Fixture, herdr: Option<HerdrAgents>) -> Screen {
    let mut screen = gated(fixture);
    screen.delivery = Box::new(Clipboard);
    screen.clipboard = true;
    let root = screen.real_root();
    let finder =
        AgentFinder { pi_root: Some(fixture.dir.join("registry")), herdr, rex: None, ask_on_send: true };
    screen.reach = Reach::start_with(finder, root.clone(), None);
    screen.reach.find(&root);
    screen
}

#[test]
fn a_code_review_approval_is_the_browsers_code_review_wording() {
    assert_eq!(review_approval_message(" \n"), APPROVED);
    assert_eq!(
        review_approval_message("# Code Review Feedback\n\n## a.rs:3\n\nn\n"),
        "# Code Review — Approved with Notes\n\nCode review completed — the changes are approved. The notes \
         below are non-blocking guidance, not a request for another revision.\n\n# Code Review Feedback\n\n\
         ## a.rs:3\n\nn\n\nDo not revise or reopen the reviewed changes solely because of these notes unless \
         the user explicitly requests it. Carry them into subsequent work where applicable."
    );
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
    keys(&mut screen, "A");
    assert_eq!(fixture.sent(), [APPROVED], "a second press approves nothing more");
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
    let delivered = fixture.sent();
    let [send, approval] = delivered.as_slice() else { panic!("a send, then the approval: {delivered:?}") };
    assert!(send.ends_with(REVIEW_SUFFIX), "a send still asks to discuss first: {send}");
    assert!(approval.starts_with("# Code Review — Approved with Notes\n\n"), "{approval}");
    assert!(approval.contains("argv may be empty") && !approval.contains("sent before"), "{approval}");
    let directory = format!("Review directory: {}\n\n# Code Review Feedback", screen.root().display());
    assert!(approval.contains(&directory), "{approval}");
    assert!(!approval.contains(REVIEW_SUFFIX.trim()), "an approval never says to hold off: {approval}");
    assert!(screen.quit);
    let line = archived(&fixture);
    assert_eq!(
        (line["decision"].as_str(), line["annotations"].as_array().map(Vec::len)),
        (Some("approved-with-notes"), Some(1))
    );
    let feedback = line["feedback"].as_str().unwrap_or_default();
    assert!(feedback.contains("argv may be empty") && !feedback.contains(REVIEW_SUFFIX.trim()), "{feedback}");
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

#[test]
fn with_no_agent_named_or_in_reach_the_approval_is_for_whoever_ran_the_review_and_nothing_is_copied() {
    let fixture = Fixture::new("approve-caller");
    let mut screen = unnamed(&fixture, None);
    note(&mut screen, 14, "argv may be empty");
    keys(&mut screen, "AA");
    assert!(screen.quit, "the review ends");
    assert_eq!(test_clipboard::copied(), [] as [String; 0], "a gate never copies");
    let approval = screen.take_for_caller().expect("the approval, for stdout");
    assert!(approval.starts_with("# Code Review — Approved with Notes\n\n"), "{approval}");
    assert!(approval.contains("argv may be empty") && !approval.contains(REVIEW_SUFFIX.trim()), "{approval}");
    assert_eq!(archived(&fixture)["decision"], "approved-with-notes");
    assert!(fixture.open().store.pending().is_empty(), "the note went with the approval");
}

#[test]
fn with_an_agent_in_reach_approve_asks_which_first_as_send_does() {
    let fixture = Fixture::new("approve-pick");
    let fake = fixture.dir.join("fake herdr");
    let bin = fake_herdr(
        &fake,
        &serde_json::json!({"result": {"type": "agent_list", "agents": [
            {"agent": "codex", "agent_status": "idle", "workspace_id": "w1", "tab_id": "w1:t2", "pane_id": "w1:p4", "cwd": "/elsewhere"},
        ]}}),
    );
    let mut screen = unnamed(&fixture, Some(HerdrAgents { bin, own_pane: None }));
    keys(&mut screen, "A");
    assert_eq!(screen.mode, Mode::PickTarget);
    let rows = frame(&mut screen, 120, 40);
    assert!(rows.iter().any(|r| r.contains("No agent: tell whoever ran the review")), "{}", rows.join("\n"));
    press(&mut screen, KeyCode::Esc);
    assert_eq!((screen.quit, screen.status.as_deref()), (false, Some("not approved")));

    keys(&mut screen, "A");
    press(&mut screen, KeyCode::Enter);
    assert!(screen.quit);
    let prompts = read(&fake.join("prompts"));
    assert!(prompts.starts_with(&format!("w1:p4\n{APPROVED}\n")), "{prompts}");
    assert_eq!(screen.take_for_caller(), None);
    assert_eq!(test_clipboard::copied(), [] as [String; 0]);
}

#[test]
fn a_gated_review_waits_on_approval_and_approving_ends_it_with_the_mark_cleared() {
    let fixture = Fixture::new("approve-status");
    let plain = fixture.open();
    let Status::Blocked(review) = plain.program_status() else { panic!("an open review waits") };
    let mut screen = gated(&fixture);
    let Status::Blocked(approve) = screen.program_status() else { panic!("a gated review waits") };
    assert!(review.starts_with("Review "), "{review}");
    assert_eq!(approve, review.replacen("Review", "Approve", 1));

    // As the event loop does: report while open, then the reporter's end once it quits.
    let mut status = Reporter::default();
    status.report(screen.program_status());
    keys(&mut screen, "A");
    assert_eq!(fixture.sent(), [APPROVED]);
    assert!(screen.wants_quit(), "the approval ends the review");
    assert_eq!(status.ending(false), Some(Status::Clear), "the approval clears the mark");
}

#[test]
fn an_approval_printed_for_whoever_ran_the_review_also_clears_the_mark() {
    let fixture = Fixture::new("approve-status-caller");
    let mut screen = unnamed(&fixture, None);
    let mut status = Reporter::default();
    status.report(screen.program_status());
    keys(&mut screen, "AA");
    assert!(screen.wants_quit(), "the review ends");
    assert!(screen.take_for_caller().is_some(), "the approval goes to stdout");
    assert_eq!(status.ending(false), Some(Status::Clear));
}
