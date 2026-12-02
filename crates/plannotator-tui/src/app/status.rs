//! What the document review tells the terminal about itself ([`crate::program_status`]).

use super::App;
use crate::gate::Gate;
use crate::program_status::Status;

impl App {
    /// While the review is open: waiting on the person, for the document on screen. Its end
    /// clears the mark, whatever was sent ([`crate::program_status::Reporter`]).
    pub(crate) fn program_status(&self) -> Status {
        let name = &self.open.source.name;
        Status::Blocked(match self.gate {
            Gate::Approve => format!("Approve {name}"),
            Gate::Off | Gate::Decision => format!("Review {name}"),
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::app::review_test_support::file_app;
    use crate::gate::Gate;
    use crate::program_status::Status;

    #[test]
    fn an_open_review_waits_on_the_person_and_a_gated_one_on_approval() {
        let (root, mut app, _delivery) = file_app("status-open");
        assert_eq!(app.program_status(), Status::Blocked("Review a.md".into()));
        app.gate = Gate::Decision;
        assert_eq!(app.program_status(), Status::Blocked("Review a.md".into()));
        app.gate = Gate::Approve;
        assert_eq!(app.program_status(), Status::Blocked("Approve a.md".into()));
        let _ = std::fs::remove_dir_all(root);
    }
}
