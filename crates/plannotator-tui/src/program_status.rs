//! Program Status (OSC 7501): tell the terminal the review is waiting on the person, so a
//! terminal that shows it can mark the tab while the review is out of sight. Rex does; a
//! terminal that does not know the sequence ignores it, as it does any unknown OSC.
//!
//! Spec: <https://www.superlogical.com/rex/docs/build/program-status>. Every report replaces
//! the last one whole, so each carries `app`. The terminal drops `blocked` itself when the
//! process exits; `done` and `error` outlive it until the person looks.

use std::io::{IsTerminal as _, Write as _};

/// The program identifier every report carries.
const APP: &str = "plannotator";

/// The longest `msg` the spec allows, decoded.
const MSG_MAX: usize = 2048;

/// What the review is doing, as the terminal hears it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Status {
    /// A review is on screen, waiting on the person: the line says what for.
    Blocked(String),
    /// The review ended with feedback delivered or an approval.
    Done(String),
    /// The review ended without sending anything.
    Idle,
    /// The review failed.
    Error(String),
}

impl Status {
    /// The whole OSC 7501 report, terminated by ST.
    pub(crate) fn sequence(&self) -> String {
        let body = match self {
            Self::Blocked(msg) => format!("state=blocked:kind=permission:app={APP}:msg={}", encode(msg)),
            Self::Done(msg) => format!("state=done:app={APP}:msg={}", encode(msg)),
            Self::Idle => format!("state=idle:app={APP}"),
            Self::Error(msg) => format!("state=error:app={APP}:msg={}", encode(msg)),
        };
        format!("\x1b]7501;{body}\x1b\\")
    }
}

/// Reports a status when it changes. The event loops ask every pass; the terminal hears
/// only the changes.
#[derive(Debug, Default)]
pub(crate) struct Reporter {
    last: Option<Status>,
}

impl Reporter {
    pub(crate) fn report(&mut self, status: Status) {
        if self.last.as_ref() != Some(&status) {
            write(&status);
            self.last = Some(status);
        }
    }
}

/// Write `status` to the terminal the app draws on. Callers write between frames, so the
/// sequence never lands inside one. Nothing is written off a terminal, or in tests.
fn write(status: &Status) {
    let mut out = std::io::stdout().lock();
    if cfg!(test) || !out.is_terminal() {
        return;
    }
    let _ = out.write_all(status.sequence().as_bytes());
    let _ = out.flush();
}

/// `msg` as the spec wants it: one line with no control characters, at most [`MSG_MAX`]
/// bytes, in base64. A terminal refuses a whole report over either rule.
fn encode(msg: &str) -> String {
    let mut line = String::with_capacity(msg.len().min(MSG_MAX));
    for ch in msg.chars().map(|c| if c.is_control() { ' ' } else { c }) {
        if line.len() + ch.len_utf8() > MSG_MAX {
            break;
        }
        line.push(ch);
    }
    crate::base64::encode(line.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_waiting_review_reports_blocked_on_permission_with_its_line_in_base64() {
        assert_eq!(
            Status::Blocked("Review plan.md".into()).sequence(),
            "\x1b]7501;state=blocked:kind=permission:app=plannotator:msg=UmV2aWV3IHBsYW4ubWQ=\x1b\\"
        );
        assert_eq!(Status::Idle.sequence(), "\x1b]7501;state=idle:app=plannotator\x1b\\");
    }

    #[test]
    fn the_line_is_one_line_within_the_spec_limit() {
        // A newline or tab would make the terminal discard the report.
        assert_eq!(encode("a\nb\tc"), crate::base64::encode(b"a b c"));
        // Cut on a character boundary, never past the limit.
        let long = "é".repeat(MSG_MAX);
        assert_eq!(encode(&long), crate::base64::encode("é".repeat(MSG_MAX / 2).as_bytes()));
    }
}
