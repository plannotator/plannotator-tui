//! Program Resume (OSC 7577): tell the terminal the command that brings this screen back,
//! so a terminal that restarts can rerun it in the same pane. Rex does; a terminal that does
//! not know the sequence ignores it, as it does any unknown OSC.
//!
//! Spec: <https://www.superlogical.com/rex/docs/build/program-resume>. Each report is signed
//! with the token the terminal put in this process's environment, and only the mac goes out.
//! The clear is sent only when the person ends the review: a hang-up, a signal or a panic
//! is the restart resume exists for (decision 21).

use std::io::{IsTerminal as _, Write as _};
use std::path::PathBuf;

use sha2::Digest as _;

/// The variable the terminal sets to turn reporting on. No program this one starts inherits
/// it ([`child`]), so none can report as this one.
pub(crate) use plannotator_tui_review::children::RESUME_TOKEN_VAR as TOKEN_VAR;

/// A command for a child process, run without [`TOKEN_VAR`]. Every program this one starts is
/// made with it; the review crate makes git and gh with the same function.
pub(crate) use plannotator_tui_review::children::command as child;

/// The longest whole sequence a terminal must accept; a longer one is ignored.
const SEQUENCE_MAX: usize = 2048;

/// The most argv elements a terminal must accept.
const ARGV_MAX: usize = 64;

/// The secret that signs every report. Never written anywhere.
pub(crate) struct Token(String);

impl Token {
    /// [`TOKEN_VAR`], when it is 22 to 64 of `A-Za-z0-9_-`. Anything else turns reporting off.
    pub(crate) fn from_lookup(env: impl Fn(&str) -> Option<String>) -> Option<Self> {
        let value = env(TOKEN_VAR)?;
        let valid = (22..=64).contains(&value.len())
            && value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
        valid.then_some(Self(value))
    }
}

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Token(..)")
    }
}

/// What brings the screen back: a program and its arguments, run in `cwd`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Command {
    pub(crate) argv: Vec<String>,
    pub(crate) cwd: Option<PathBuf>,
}

impl Command {
    /// This program again with `args`, in the current directory. `None` when its own path
    /// is unknown or not UTF-8.
    pub(crate) fn this_program(args: impl IntoIterator<Item = String>) -> Option<Self> {
        let exe = std::env::current_exe().ok()?;
        let program = match bare_name(&exe, std::env::var_os("PATH").as_deref()) {
            Some(name) => name,
            None => exe.into_os_string().into_string().ok()?,
        };
        Some(Self { argv: std::iter::once(program).chain(args).collect(), cwd: std::env::current_dir().ok() })
    }

    /// The `argv` and `cwd` pairs, or `None` when the spec forbids the command: no
    /// elements or too many, a control character, or a first element that is neither an
    /// absolute path nor a bare name. A `cwd` that cannot be sent is left out.
    fn pairs(&self) -> Option<String> {
        let first = self.argv.first()?;
        let named = first.starts_with('/') || !first.contains('/');
        if !named
            || first.is_empty()
            || self.argv.len() > ARGV_MAX
            || self.argv.iter().any(|a| has_control(a))
        {
            return None;
        }
        let argv: Vec<String> = self.argv.iter().map(|a| crate::base64::encode(a.as_bytes())).collect();
        let mut pairs = format!("argv={}", argv.join(","));
        let cwd =
            self.cwd.as_ref().and_then(|c| c.to_str()).filter(|c| c.starts_with('/') && !has_control(c));
        if let Some(cwd) = cwd {
            pairs.push_str(":cwd=");
            pairs.push_str(&crate::base64::encode(cwd.as_bytes()));
        }
        Some(pairs)
    }
}

/// `exe`'s file name when `PATH` finds this same file by it. A trust rule names a program by
/// that name, and a path would tie the rule to one install.
fn bare_name(exe: &std::path::Path, path: Option<&std::ffi::OsStr>) -> Option<String> {
    let name = exe.file_name()?.to_str()?;
    let found =
        std::env::split_paths(path?).map(|dir| dir.join(name)).find(|candidate| candidate.is_file())?;
    (found.canonicalize().ok()? == exe.canonicalize().ok()?).then(|| name.to_owned())
}

fn has_control(s: &str) -> bool {
    s.chars().any(char::is_control)
}

/// The whole OSC 7577 report, terminated by ST: `report`, or the clear when it is `None`
/// or a command the terminal would refuse, so a stale record never outlives it.
pub(crate) fn sequence(report: Option<&Command>, pid: u32, time: u64, token: &Token) -> String {
    report
        .and_then(|command| report_sequence(command, pid, time, token))
        .unwrap_or_else(|| signed(pid, time, "clear=1", token))
}

/// The report of `command`, or `None` when the terminal would refuse it.
fn report_sequence(command: &Command, pid: u32, time: u64, token: &Token) -> Option<String> {
    Some(signed(pid, time, &command.pairs()?, token)).filter(|s| s.len() <= SEQUENCE_MAX)
}

fn signed(pid: u32, time: u64, pairs: &str, token: &Token) -> String {
    let body = format!("pid={pid}:time={time}:{pairs}");
    let mac = mac(&body, token);
    format!("\x1b]7577;{body}:mac={mac}\x1b\\")
}

/// Lowercase hex of `sha256(body + ":" + token)`.
fn mac(body: &str, token: &Token) -> String {
    let mut hasher = sha2::Sha256::new();
    hasher.update(body.as_bytes());
    hasher.update(b":");
    hasher.update(token.0.as_bytes());
    hasher.finalize().iter().fold(String::with_capacity(64), |mut hex, b| {
        use std::fmt::Write as _;
        let _ = write!(hex, "{b:02x}");
        hex
    })
}

/// Reports the resume command when it changes. The event loops ask every pass; the terminal
/// hears only the changes. Each method returns the sequence it sent. There is no `Drop`:
/// only [`Reporter::ended`] clears, so a panic leaves the record for the restart.
#[derive(Debug, Default)]
pub(crate) struct Reporter {
    token: Option<Token>,
    last: Option<Command>,
    sent: bool,
}

impl Reporter {
    pub(crate) fn from_env() -> Self {
        Self::with_token(Token::from_lookup(|key| std::env::var(key).ok()))
    }

    fn with_token(token: Option<Token>) -> Self {
        Self { token, last: None, sent: false }
    }

    /// Report `command` if it differs from the last one. `None` clears a record already
    /// sent, and is otherwise silent.
    pub(crate) fn report(&mut self, command: Option<&Command>) -> Option<String> {
        match command {
            Some(command) if self.last.as_ref() != Some(command) => {
                self.last = Some(command.clone());
                self.send(Some(command))
            }
            Some(_) => None,
            None => self.ended(),
        }
    }

    /// A child held the terminal and has given it back: the next report goes out again.
    pub(crate) fn regained(&mut self) {
        self.last = None;
    }

    /// The person ended the review: clear the record, if one was sent.
    pub(crate) fn ended(&mut self) -> Option<String> {
        self.last = None;
        if !self.sent {
            return None;
        }
        self.send(None)
    }

    fn send(&mut self, command: Option<&Command>) -> Option<String> {
        let token = self.token.as_ref()?;
        let time =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let pid = std::process::id();
        let report = command.and_then(|command| report_sequence(command, pid, time, token));
        // A command the terminal would refuse goes out as the clear, and leaves nothing to clear.
        self.sent = report.is_some();
        let sequence = report.unwrap_or_else(|| sequence(None, pid, time, token));
        write(&sequence);
        Some(sequence)
    }
}

/// Write `sequence` to the terminal the app draws on. Callers write between frames, so the
/// sequence never lands inside one. Nothing is written off a terminal, or in tests.
fn write(sequence: &str) {
    let mut out = std::io::stdout().lock();
    if cfg!(test) || !out.is_terminal() {
        return;
    }
    let _ = out.write_all(sequence.as_bytes());
    let _ = out.flush();
}

#[cfg(test)]
mod tests;
