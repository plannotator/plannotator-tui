//! Approve, under `--gate`: tell the agent the change is approved and end the review. Notes
//! not yet sent ride along as approval notes, which Plannotator calls approving with notes.
//! Send keeps its meaning: the review stays open across sends, since the diff it shows moves
//! as the agent works (decision 18).
//!
//! Approve goes where Send goes, and asks which agent first as Send does. With only the
//! clipboard to fall back on it copies nothing: the approval is for whoever ran the review,
//! printed on stdout once the screen is restored.

use plannotator_tui_review::CodeAnnotation;

use super::send::{MAX_SEND_BYTES, PickThen, record};
use super::{Mode, Screen};
use crate::delivery::{Caller, Delivery as _, DeliveryError};
use crate::keys::Action;
use crate::ui::send_button::SendState;

/// Plannotator's code review approval, byte for byte (`DEFAULT_REVIEW_APPROVED_PROMPT`).
const REVIEW_APPROVED: &str = "# Code Review\n\nCode review completed — no changes requested.";

/// Plannotator's code review `approvedWithNotes` prompt.
const REVIEW_APPROVED_WITH_NOTES: &str = "# Code Review — Approved with Notes\n\nCode review completed — the \
changes are approved. The notes below are non-blocking guidance, not a request for another revision.\n\n\
{feedback}\n\nDo not revise or reopen the reviewed changes solely because of these notes unless the user \
explicitly requests it. Carry them into subsequent work where applicable.";

/// What approving a code review tells the agent: Plannotator's code review approval, or its
/// approved-with-notes message when notes ride along (`composeReviewApprovedMessage`).
pub(super) fn review_approval_message(feedback: &str) -> String {
    let feedback = feedback.trim();
    if feedback.is_empty() {
        return REVIEW_APPROVED.to_owned();
    }
    REVIEW_APPROVED_WITH_NOTES.replace("{feedback}", feedback)
}

impl Screen {
    /// Approve and end the review. Notes left unsent on a review this session switched away
    /// from are named first, and the person confirms, as quitting asks.
    pub(super) fn approve(&mut self) {
        // A second press queued behind the first finds the review already ending.
        if !self.gate || self.quit {
            return;
        }
        self.count_unsent_elsewhere();
        if !self.switched.unsent.is_empty() || !self.switched.gone.is_empty() {
            self.mode = Mode::ConfirmApprove;
            self.told_of_gone();
            return;
        }
        self.approve_asking();
    }

    /// Approve, asking which agent first when nothing named a target and one is within
    /// reach, as Send does.
    pub(super) fn approve_asking(&mut self) {
        if !self.ask_first(PickThen::Approve) {
            self.deliver_approval();
        }
    }

    /// Deliver the approval to the target now set. A refused delivery keeps the review open,
    /// as a refused send does, and copies nothing.
    pub(super) fn deliver_approval(&mut self) {
        if self.quit {
            return;
        }
        let notes: Vec<&CodeAnnotation> = self.store.pending();
        // The notes as an approval carries them: without the suffix that asks the agent to
        // discuss them before changing code.
        let feedback = if notes.is_empty() { String::new() } else { self.approval_notes(&notes) };
        let message = review_approval_message(&feedback);
        if message.len() > MAX_SEND_BYTES {
            self.status = Some(format!(
                "the approval is {} KiB, over the {} KiB one approval carries; send some notes first",
                message.len().div_ceil(1024),
                MAX_SEND_BYTES / 1024
            ));
            return;
        }
        let ids: Vec<String> = notes.iter().map(|n| n.id.clone()).collect();
        let records = notes.iter().map(|n| record(n)).collect();
        let decision = if ids.is_empty() { "lgtm" } else { "approved-with-notes" };
        // A gate never copies: with no agent to tell, the approval goes to whoever ran the
        // review, as a gated document review's decision does.
        if self.delivery.is_fallback() {
            self.archive(&feedback, records, ids.len(), decision);
            let _ = self.store.record_delivery(&Caller.describe(), &ids);
            self.for_caller = Some(message);
            self.quit = true;
            return;
        }
        let target = self.delivery.describe();
        let retry = self.approve_hint();
        let retry = if retry.is_empty() { "click to retry".to_owned() } else { format!("{retry} retry") };
        match self.delivery.deliver(&message) {
            Ok(()) => {
                self.archive(&feedback, records, ids.len(), decision);
                // The notes reached the agent with the approval, so they count as sent. The
                // review is ending. A record that cannot say so only re-offers them next time.
                let _ = self.store.record_delivery(&target, &ids);
                self.quit = true;
            }
            Err(DeliveryError::Blocked(msg)) => {
                self.status = Some(format!("{target} is at a dialog · {retry}"));
                self.send_state = SendState::Blocked(msg);
            }
            Err(DeliveryError::Unavailable(msg)) => {
                self.status = Some(format!("no agent to send the approval to ({msg}) · {retry}"));
            }
            Err(DeliveryError::Failed(err)) => {
                self.status = Some(format!("approve failed: {err:#} · {retry}"));
            }
        }
    }

    /// The approval for whoever ran the review, once it has ended: `review --gate` prints it.
    pub(super) fn take_for_caller(&mut self) -> Option<String> {
        self.for_caller.take()
    }

    /// Approve's key in this review: its first that no code review action takes, so a key
    /// given to approve never takes one from them (decision 18). Empty when there is none.
    pub(super) fn approve_hint(&self) -> String {
        self.keys.approve_hint_in_review()
    }

    /// `Approve (A)`, or `Approve with 2 notes (A)` when unsent notes would ride along; `None`
    /// without `--gate`.
    pub(super) fn approve_label(&self) -> Option<String> {
        if !self.gate {
            return None;
        }
        let notes = match self.store.pending().len() {
            0 => String::new(),
            1 => " with 1 note".to_owned(),
            n => format!(" with {n} notes"),
        };
        let key = match self.approve_hint() {
            key if key.is_empty() => String::new(),
            key => format!(" ({key})"),
        };
        Some(format!("Approve{notes}{key}"))
    }

    /// The approve prompt, while notes wait on reviews this session left:
    /// ` approve? 1 unsent note on Commit 2efc81b, not in this approval (esc go to it) · y
    /// approve · n cancel`.
    pub(super) fn approve_question(&self) -> String {
        let label = |action, text| self.keys.labelled(action, text);
        let go = label(Action::Back, "go to it").map(|go| format!(" ({go})")).unwrap_or_default();
        let parts = [
            self.unsent_elsewhere_text().map(|unsent| format!("{unsent}, not in this approval{go}")),
            self.gone_text(),
            label(Action::Yes, "approve"),
            label(Action::No, "cancel"),
        ];
        format!(" approve? {}", parts.into_iter().flatten().collect::<Vec<_>>().join(" \u{b7} "))
    }
}
