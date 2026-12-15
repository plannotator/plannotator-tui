//! `plannotator-tui last`: annotate an agent's most recent message (docs/spec-last-message.md).
//!
//! The modules here isolate home-directory, process-table, and transcript access from the
//! ordinary app over a transient document that is never written to disk.

#![allow(clippy::print_stdout, clippy::print_stderr, reason = "`--print` is a stdout contract")]

mod exact;
mod fallback;
mod locate;
mod readers;
mod roots;

use std::io::Read as _;
use std::path::PathBuf;

use anyhow::{Context, Result};
use plannotator_tui_hosts::Message;
use plannotator_tui_schema::{DocumentSource, Provenance};

use self::fallback::Discovery;
use crate::app::App;
use crate::cli;

/// Put the terminal back on stdin once the piped document has been read from it.
///
/// crossterm reads keys from stdin when stdin is a terminal and otherwise registers
/// `/dev/tty` with mio, which kqueue on macOS refuses. Its keyboard-protocol query then
/// retries the failed poll forever: the screen stays blank at full CPU and no key arrives.
/// The terminal's own device (`/dev/ttys003`, named by the screen we draw on) is accepted,
/// so that goes on stdin and every reader takes the ordinary path.
#[cfg(unix)]
fn keys_from_terminal() -> Result<()> {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt as _;

    let screen = [rustix::stdio::stdout(), rustix::stdio::stderr()]
        .into_iter()
        .find_map(|fd| rustix::termios::ttyname(fd, Vec::new()).ok());
    let path = screen.as_ref().map_or(OsStr::new("/dev/tty"), |name| OsStr::from_bytes(name.as_bytes()));
    let tty = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .with_context(|| format!("opening the terminal ({}) to read keys", path.to_string_lossy()))?;
    rustix::stdio::dup2_stdin(&tty).context("reading keys from the terminal")?;
    Ok(())
}

/// What `last` was asked to open. Every field optional; detection fills the gaps.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct LastOptions {
    /// `claude` | `codex`; else detected from the environment.
    pub(crate) host: Option<String>,
    /// The agent process to start the transcript search from.
    pub(crate) pid: Option<u32>,
    /// An explicit transcript; skips detection. Its format is sniffed when no host is named.
    pub(crate) session: Option<PathBuf>,
    /// An exact host-specific session id; takes precedence over pid and cwd discovery.
    pub(crate) session_id: Option<String>,
    /// Read the document from stdin instead of a transcript.
    pub(crate) stdin: bool,
    /// Print the newest message and exit instead of opening the UI.
    pub(crate) print: bool,
    /// How many recent messages the picker offers.
    pub(crate) pick: usize,
    /// Open the newest message straight away; the picker waits behind `p`.
    pub(crate) newest: bool,
}

pub(crate) fn run(options: &LastOptions) -> Result<()> {
    if options.stdin {
        let mut text = String::new();
        std::io::stdin().read_to_string(&mut text).context("reading stdin")?;
        if options.print {
            print!("{text}");
            return Ok(());
        }
        #[cfg(unix)]
        keys_from_terminal()?;
        let source = DocumentSource::new(text, "stdin · message", true, Provenance::Stdin);
        return cli::run_ui(|width| App::open(source, width, cli::delivery(true)));
    }
    let located = match locate::locate(options) {
        Ok(located) => located,
        // The delivery contract: a script or hook must never be aborted by us.
        Err(err) if options.print => {
            eprintln!("plannotator-tui last: {err:#}");
            return Ok(());
        }
        // Inside Herdr we can still show what the agent printed, whatever it is.
        Err(err) => {
            let herdr = crate::herdr::context::HerdrEnv::from_env();
            let screen = locate::screen_fallback(&herdr);
            // Inside Herdr, a session known exactly with no reply yet says so, the screen a key away.
            if let Some(empty) = err.downcast_ref::<locate::NoReplyYet>()
                && herdr.in_herdr
            {
                let host = empty.host.label();
                let reason = empty.status();
                let keys = crate::config::Config::load().unwrap_or_default().keys;
                return cli::run_ui(|width| {
                    App::open_no_reply(host, reason, screen, &keys, width, cli::delivery(true))
                });
            }
            let Some(screen) = screen else {
                return Err(err);
            };
            let note = format!("{err:#} — showing the pane's recent output instead");
            return cli::run_ui(|width| {
                let mut app = App::open(screen, width, cli::delivery(true))?;
                app.set_status(note.clone());
                Ok(app)
            });
        }
    };
    if options.print {
        if let Some(newest) = located.replies.first() {
            println!("{}", newest.message.text);
        }
        return Ok(());
    }
    let label = located.host.label();
    let transcript = located.transcript.display().to_string();
    let session_id = located.session_id;
    let replies = located.replies;
    let profile = located.profile.as_deref().map(locate::home_relative);
    let note = discovery_note(
        located.discovery,
        crate::herdr::context::HerdrEnv::from_env().in_herdr,
        profile.as_deref(),
    );
    let newest = options.newest;
    cli::run_ui(|width| {
        let mut app = App::open_message(
            label,
            &transcript,
            session_id.as_deref(),
            replies,
            width,
            cli::delivery(true),
            newest,
        )?;
        if let Some(note) = note {
            app.set_status(note);
        }
        Ok(app)
    })
}

/// What to say about a transcript nobody identified exactly, and `None` when one did. A guess
/// from a profile other than the configured one names that profile.
///
/// Inside Herdr the missing session id is the fact worth reporting: Herdr reports one only
/// for sessions that started after its integration was installed, so a session older than
/// the integration lands here even though the integration is present.
fn discovery_note(discovery: Discovery, in_herdr: bool, profile: Option<&str>) -> Option<String> {
    let shown = match discovery {
        Discovery::Exact => return None,
        Discovery::Folder => "showing the newest transcript for this folder",
        Discovery::Session => "showing the newest session",
    };
    let shown = profile.map_or_else(|| shown.to_owned(), |profile| format!("{shown} in {profile}"));
    Some(if in_herdr { format!("no session id from Herdr, {shown}") } else { shown })
}

/// A message as a document: transient, provenance names the host, the host-assigned
/// session id when one is known (never the transcript path; the app keeps that
/// separately), and the message.
pub(crate) fn message_source(host: &str, session_id: Option<&str>, message: &Message) -> DocumentSource {
    DocumentSource::new(
        message.text.clone(),
        format!("{host} · last message"),
        true,
        Provenance::AgentMessage {
            host: host.to_owned(),
            session: session_id.map(str::to_owned),
            message_id: Some(message.id.clone()),
        },
    )
}

#[cfg(test)]
#[allow(clippy::expect_used, reason = "tests assert by panicking")]
mod tests {
    use super::*;

    #[test]
    fn an_exactly_identified_transcript_is_never_annotated() {
        assert_eq!(discovery_note(Discovery::Exact, true, None), None);
        assert_eq!(discovery_note(Discovery::Exact, false, None), None);
    }

    #[test]
    fn inside_herdr_a_guessed_transcript_names_the_missing_session_id() {
        let note = discovery_note(Discovery::Folder, true, None).expect("a guess is reported");
        assert_eq!(note, "no session id from Herdr, showing the newest transcript for this folder");
        let note = discovery_note(Discovery::Session, true, None).expect("a guess is reported");
        assert_eq!(note, "no session id from Herdr, showing the newest session");
    }

    #[test]
    fn outside_herdr_a_guessed_transcript_says_what_was_shown_without_naming_herdr() {
        let note = discovery_note(Discovery::Folder, false, None).expect("a guess is reported");
        assert_eq!(note, "showing the newest transcript for this folder");
        assert!(!note.contains("Herdr"));
        assert_eq!(
            discovery_note(Discovery::Session, false, None).as_deref(),
            Some("showing the newest session")
        );
    }

    #[test]
    fn a_guess_from_a_listed_claude_profile_names_the_profile() {
        let note = discovery_note(Discovery::Folder, false, Some("~/.config/claude"));
        assert_eq!(
            note.as_deref(),
            Some("showing the newest transcript for this folder in ~/.config/claude")
        );
        let note = discovery_note(Discovery::Folder, true, Some("~/.config/claude"));
        assert_eq!(
            note.as_deref(),
            Some(
                "no session id from Herdr, showing the newest transcript for this folder in ~/.config/claude"
            )
        );
        assert_eq!(discovery_note(Discovery::Exact, false, Some("~/.config/claude")), None);
    }
}
