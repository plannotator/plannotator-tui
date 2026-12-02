//! What the document review tells the terminal about itself ([`crate::program_status`]).

use super::App;
use crate::gate::{Decision, Gate};
use crate::program_status::Status;
use crate::ui::send_button::LastSend;

impl App {
    /// While the review is open: waiting on the person, for the document on screen.
    pub(crate) fn program_status(&self) -> Status {
        let name = &self.open.source.name;
        Status::Blocked(match self.gate {
            Gate::Approve => format!("Approve {name}"),
            Gate::Off | Gate::Decision => format!("Review {name}"),
        })
    }

    /// Once the review ends: done when the agent had feedback or an approval this session,
    /// idle when it was closed with nothing sent.
    pub(crate) fn ending_status(&self, decision: Option<&Decision>) -> Status {
        let name = &self.open.source.name;
        match decision {
            Some(decision) if decision.is_approved() => Status::Done(format!("Approved {name}")),
            Some(Decision::Annotated { .. }) => Status::Done(format!("Sent feedback on {name}")),
            _ if self.last_send != LastSend::None => Status::Done(format!("Sent feedback on {name}")),
            _ => Status::Idle,
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, reason = "tests assert by panicking")]
mod tests {
    use plannotator_tui_schema::Kind;

    use crate::app::review_test_support::{file_app, press};
    use crate::gate::Gate;
    use crate::program_status::Status;

    #[test]
    fn the_review_reads_as_done_only_once_the_agent_has_something() {
        let (root, mut app, _delivery) = file_app("status-quit");
        assert_eq!(app.program_status(), Status::Blocked("Review a.md".into()));
        press(&mut app, 'q');
        assert_eq!(app.ending_status(None), Status::Idle, "closed with nothing sent");

        let (sent, mut app, _delivery) = file_app("status-send");
        app.add_quote_annotation("one", Kind::Comment, "fix".into()).expect("note");
        press(&mut app, 'E');
        assert_eq!(app.ending_status(None), Status::Done("Sent feedback on a.md".into()));

        let (gated, mut app, _delivery) = file_app("status-approve");
        app.gate = Gate::Approve;
        assert_eq!(app.program_status(), Status::Blocked("Approve a.md".into()));
        press(&mut app, 'A');
        let decision = app.take_decision();
        assert_eq!(app.ending_status(decision.as_ref()), Status::Done("Approved a.md".into()));
        for dir in [root, sent, gated] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}
