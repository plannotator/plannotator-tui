//! Approve, under `--gate`: tell the agent the change is approved and end the review. Notes
//! not yet sent ride along as approval notes, which Plannotator calls approving with notes.
//! Send keeps its meaning: the review stays open across sends, since the diff it shows moves
//! as the agent works (decision 18).

use plannotator_tui_review::CodeAnnotation;

use super::Screen;
use super::send::{MAX_SEND_BYTES, record};
use crate::delivery::DeliveryError;
use crate::gate;
use crate::keys::Action;
use crate::ui::send_button::SendState;

impl Screen {
    /// Approve and end the review. A refused delivery keeps it open, as a refused send does.
    pub(super) fn approve(&mut self) {
        if !self.gate {
            return;
        }
        let notes: Vec<&CodeAnnotation> = self.store.pending();
        let feedback = if notes.is_empty() { String::new() } else { self.feedback(&notes) };
        if feedback.len() > MAX_SEND_BYTES {
            self.status = Some(format!(
                "the notes are {} KiB, over the {} KiB one approval carries; send some first",
                feedback.len().div_ceil(1024),
                MAX_SEND_BYTES / 1024
            ));
            return;
        }
        let ids: Vec<String> = notes.iter().map(|n| n.id.clone()).collect();
        let records = notes.iter().map(|n| record(n)).collect();
        let target = self.delivery.describe();
        let retry =
            self.keys.labelled(Action::Approve, "retry").unwrap_or_else(|| "click to retry".to_owned());
        match self.delivery.deliver(&gate::review_approval_message(&feedback)) {
            Ok(()) => {
                let decision = if ids.is_empty() { "lgtm" } else { "approved-with-notes" };
                self.archive(&feedback, records, ids.len(), decision);
                // The notes reached the agent with the approval, so they count as sent. The
                // review is ending; a record that cannot say so only re-offers them next time.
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
        let key = match self.keys.hint(Action::Approve) {
            key if key.is_empty() => String::new(),
            key => format!(" ({key})"),
        };
        Some(format!("Approve{notes}{key}"))
    }
}
