//! What the code review tells the terminal about itself ([`crate::program_status`]).

use super::Screen;
use crate::program_status::Status;

impl Screen {
    /// While the review is open: waiting on the person, for the changes on screen; under
    /// `--gate`, on their approval. Its end clears the mark, whatever was sent or approved
    /// ([`crate::program_status::Reporter`]).
    pub(crate) fn program_status(&self) -> Status {
        let files = self.capture.files.len();
        let plural = if files == 1 { "" } else { "s" };
        let verb = if self.gate { "Approve" } else { "Review" };
        Status::Blocked(format!("{verb} {files} file{plural} \u{b7} {}", self.scope_title()))
    }
}
