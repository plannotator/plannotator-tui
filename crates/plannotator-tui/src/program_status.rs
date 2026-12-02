//! Program Status (OSC 7501): tell the terminal the review is waiting on the person, so a
//! terminal that shows it can mark the tab while the review is out of sight. Rex does; a
//! terminal that does not know the sequence ignores it, as it does any unknown OSC.
//!
//! Spec: <https://www.superlogical.com/rex/docs/build/program-status>. Every report replaces
//! the last one whole, so each carries `id` and `app`. The reports go to a record of their
//! own, [`ID`], beside the root record a program running the review (Pi) may keep for
//! itself. When the review ends it clears that record, and only that one: the terminal drops
//! `blocked` itself only when the process at the prompt exits, which under Pi it does not
//! (decision 19). A failure stays as `error` for the person to see.

use std::io::{IsTerminal as _, Write as _};

/// The program identifier every report carries.
const APP: &str = "plannotator";

/// The record every report addresses, and the only one the review ever clears. A clear with
/// no id would clear every record on the terminal, the host program's too.
const ID: &str = "plannotator";

/// The longest `msg` the spec allows, decoded.
const MSG_MAX: usize = 2048;

/// What the review is doing, as the terminal hears it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Status {
    /// A review is on screen, waiting on the person: the line says what for.
    Blocked(String),
    /// The review failed.
    Error(String),
    /// The review ended: its record goes, whatever it sent.
    Clear,
}

impl Status {
    /// The whole OSC 7501 report, terminated by ST.
    pub(crate) fn sequence(&self) -> String {
        let body = match self {
            Self::Blocked(msg) => {
                format!("state=blocked:kind=permission:id={ID}:app={APP}:msg={}", encode(msg))
            }
            Self::Error(msg) => format!("state=error:id={ID}:app={APP}:msg={}", encode(msg)),
            Self::Clear => format!("state=clear:id={ID}"),
        };
        format!("\x1b]7501;{body}\x1b\\")
    }
}

/// Reports a status when it changes. The event loops ask every pass; the terminal hears
/// only the changes. Dropped, it reports the end: on a normal end and on a panic alike, once
/// the loop is left.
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

    /// What the end reports, after `last`: a waiting review clears its record, or, if the
    /// loop is unwinding, reports the failure. Nothing when nothing was reported (the picker
    /// alone) or the failure already was.
    pub(crate) fn ending(&self, panicking: bool) -> Option<Status> {
        match self.last {
            Some(Status::Blocked(_)) if panicking => Some(Status::Error("the review panicked".to_owned())),
            Some(Status::Blocked(_)) => Some(Status::Clear),
            Some(Status::Error(_) | Status::Clear) | None => None,
        }
    }
}

impl Drop for Reporter {
    fn drop(&mut self) {
        if let Some(status) = self.ending(std::thread::panicking()) {
            self.report(status);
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
            "\x1b]7501;state=blocked:kind=permission:id=plannotator:app=plannotator:msg=UmV2aWV3IHBsYW4ubWQ=\x1b\\"
        );
        assert_eq!(
            Status::Error("boom".into()).sequence(),
            "\x1b]7501;state=error:id=plannotator:app=plannotator:msg=Ym9vbQ==\x1b\\"
        );
    }

    #[test]
    fn every_report_names_the_plannotator_record_and_the_clear_never_goes_without_it() {
        for status in [Status::Blocked("x".into()), Status::Error("x".into()), Status::Clear] {
            let sequence = status.sequence();
            let body = sequence.strip_prefix("\x1b]7501;").and_then(|s| s.strip_suffix("\x1b\\"));
            let body = body.unwrap_or_default();
            assert!(body.split(':').any(|pair| pair == "id=plannotator"), "{sequence:?}");
        }
        assert_eq!(Status::Clear.sequence(), "\x1b]7501;state=clear:id=plannotator\x1b\\");
        // The spec's grammar for one segment: 1 to 32 of `A-Za-z0-9_.+-`.
        assert!((1..=32).contains(&ID.len()));
        assert!(ID.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.+-".contains(&b)));
    }

    #[test]
    fn the_end_clears_a_waiting_review_and_leaves_alone_what_it_never_marked() {
        let mut waiting = Reporter::default();
        waiting.report(Status::Blocked("Review a.md".into()));
        assert_eq!(waiting.ending(false), Some(Status::Clear));
        assert_eq!(waiting.ending(true), Some(Status::Error("the review panicked".into())));
        // The picker alone reports nothing, so its end reports nothing either.
        assert_eq!(Reporter::default().ending(false), None);
        // A failure already reported stays for the person to see.
        let mut failed = Reporter::default();
        failed.report(Status::Blocked("Review a.md".into()));
        failed.report(Status::Error("the terminal stopped sending input".into()));
        assert_eq!(failed.ending(false), None);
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
