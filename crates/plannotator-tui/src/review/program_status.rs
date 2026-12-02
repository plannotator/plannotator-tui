//! What the code review tells the terminal about itself ([`crate::program_status`]).

use super::Screen;
use crate::program_status::Status;
use crate::ui::send_button::LastSend;

impl Screen {
    /// While the review is open: waiting on the person, for the changes on screen.
    pub(crate) fn program_status(&self) -> Status {
        let files = self.capture.files.len();
        let plural = if files == 1 { "" } else { "s" };
        Status::Blocked(format!("Review {files} file{plural} \u{b7} {}", self.scope_title()))
    }

    /// Once the review ends: done when the agent had feedback this session, idle otherwise.
    pub(crate) fn ending_status(&self) -> Status {
        match self.last_send {
            LastSend::None => Status::Idle,
            LastSend::Agent | LastSend::Clipboard => {
                Status::Done(format!("Sent feedback on {}", self.scope_title()))
            }
        }
    }
}
