//! Select the exact-session or fallback discovery path and read its assistant messages.

use std::fmt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use plannotator_tui_hosts::{Host, HostError, Reply, detect_host, pair_prompts, sniff};
use plannotator_tui_schema::{DocumentSource, Provenance};

use super::fallback::Discovery;
use super::roots::Roots;
use super::{LastOptions, exact, fallback, readers};

pub(crate) struct Located {
    pub(crate) host: Host,
    /// The transcript file (Claude) or the newest thread file (Codex); for the label.
    pub(crate) transcript: PathBuf,
    /// The host-assigned session id: the one the transcript's name carries, else a valid
    /// supplied one for hosts without such names. Never a path.
    pub(crate) session_id: Option<String>,
    /// Assistant messages, newest first, at most `options.pick`, each with the prompt it
    /// answers.
    pub(crate) replies: Vec<Reply>,
    /// How the transcript was chosen; the UI says so when nothing identified it exactly.
    pub(crate) discovery: Discovery,
    /// The Claude Code profile a guessed transcript came from, when it is not the configured
    /// one; the UI names it.
    pub(crate) profile: Option<PathBuf>,
}

/// The session is known exactly and has no reply yet: its transcript is not written yet
/// (Pi names a new session's file at once and writes it with the first message), or it holds
/// no assistant text yet (only the prompt, or a first turn of tool calls). Every other failure
/// is an ordinary error.
#[derive(Debug)]
pub(crate) struct NoReplyYet {
    pub(crate) host: Host,
    transcript: PathBuf,
    written: bool,
}

impl fmt::Display for NoReplyYet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = self.transcript.display();
        if self.written {
            write!(f, "transcript {path} has no assistant messages yet")
        } else {
            write!(f, "transcript {path} does not exist yet")
        }
    }
}

impl std::error::Error for NoReplyYet {}

impl NoReplyYet {
    /// A known session whose transcript is not there yet.
    pub(super) fn unwritten(host: Host, transcript: &Path) -> Self {
        Self { host, transcript: transcript.to_path_buf(), written: false }
    }

    /// The page's status line: what is missing first, so a long path cuts the path and not
    /// the reason, and the home folder as `~`.
    pub(crate) fn status(&self) -> String {
        let path = home_relative(&self.transcript);
        if self.written { format!("no reply yet in {path}") } else { format!("not written yet: {path}") }
    }
}

/// `path` with the home directory written `~`, for a status line.
pub(crate) fn home_relative(path: &Path) -> String {
    let path = path.display().to_string();
    let home = std::env::var("HOME").ok().filter(|home| !home.is_empty());
    match home.as_deref().and_then(|home| path.strip_prefix(home)) {
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        Some(_) | None => path,
    }
}

pub(crate) fn locate(options: &LastOptions) -> Result<Located> {
    let session = options.session.as_deref().map(expand_home);
    // A transcript named for a named host that is not there yet is a session that has not
    // written anything. Without a host name nothing says whose session it would be, and
    // Hermes, OpenCode and Devin name a database every session shares, so those stay errors.
    if let Some(path) = &session
        && host_named(options)
        && matches!(path.try_exists(), Ok(false))
        && let Ok(host) = host_for(options)
        && !matches!(host, Host::Hermes | Host::OpenCode | Host::Devin)
    {
        return Err(NoReplyYet::unwritten(host, path).into());
    }
    let host = match &session {
        // A path without a host name: Herdr hands us the exact transcript for agents it
        // integrates, whatever their format. Its first lines say which reader applies.
        Some(path) if !host_named(options) => sniff(&head(path)?).map_or_else(|| host_for(options), Ok)?,
        _ => host_for(options)?,
    };
    let pick = options.pick.max(1);
    let roots = Roots::from_env();
    let (transcript, messages, discovery) = if let Some(path) = session {
        // An id given next to a path is validated like any other before a reader sees it.
        let supplied =
            options.session_id.as_deref().map(plannotator_tui_hosts::validate_session_id).transpose()?;
        let (transcript, messages) = readers::explicit(host, &path, supplied, options.pid, pick)?;
        (transcript, messages, Discovery::Exact)
    } else if let Some(id) = options.session_id.as_deref() {
        // Validation precedes cwd lookup and every resolver filesystem access.
        let id = plannotator_tui_hosts::validate_session_id(id)?;
        let cwd = agent_cwd()?;
        let exact = exact::resolve(host, id, &cwd, &roots)?;
        let (transcript, messages) = readers::exact(host, id, exact, options.pid, pick)?;
        (transcript, messages, Discovery::Exact)
    } else {
        let cwd = agent_cwd()?;
        fallback::read(host, options, &cwd, &roots, pick)?
    };
    let replies = pair_prompts(messages);
    if replies.is_empty() {
        if discovery == Discovery::Exact {
            return Err(NoReplyYet { host, transcript, written: true }.into());
        }
        bail!("transcript {} has no assistant messages yet", transcript.display());
    }
    let session_id = session_id_for(host, &transcript, options.session_id.as_deref());
    let profile = guessed_in_listed_profile(host, discovery, &transcript, &roots.claude_config);
    Ok(Located { host, transcript, session_id, replies, discovery, profile })
}

/// The Claude Code profile (`<profile>/projects/<folder>/<session>.jsonl`) a guessed transcript
/// was found in, when it is not `configured`, the one searched first.
fn guessed_in_listed_profile(
    host: Host,
    discovery: Discovery,
    transcript: &Path,
    configured: &Path,
) -> Option<PathBuf> {
    if host != Host::ClaudeCode || discovery == Discovery::Exact {
        return None;
    }
    let profile = transcript.parent()?.parent()?.parent()?;
    (profile != configured).then(|| profile.to_path_buf())
}

/// The id to record for a transcript. A transcript whose name carries its own id is the
/// authority, so an id supplied next to a path cannot label the file as another session.
/// Only hosts without such names (pi, omp, Hermes, `OpenCode`, Devin) take the supplied id, and only
/// when it is shaped like one; anything else is left unknown rather than recorded wrong.
fn session_id_for(host: Host, transcript: &Path, supplied: Option<&str>) -> Option<String> {
    plannotator_tui_hosts::session_id_of(host, transcript).or_else(|| {
        supplied.and_then(|id| plannotator_tui_hosts::validate_session_id(id).ok()).map(str::to_owned)
    })
}

/// Was a host named explicitly, by flag or by the launcher?
fn host_named(options: &LastOptions) -> bool {
    options.host.as_deref().is_some_and(|host| !host.trim().is_empty())
        || std::env::var("PLANNOTATOR_TUI_HOST").is_ok_and(|host| !host.trim().is_empty())
}

/// The first 64 KiB of a transcript, enough for `sniff`.
fn head(path: &Path) -> Result<String> {
    use std::io::Read as _;
    let mut file = std::fs::File::open(path).with_context(|| format!("reading {}", path.display()))?;
    let mut bytes = vec![0u8; 64 * 1024];
    let count = file.read(&mut bytes).with_context(|| format!("reading {}", path.display()))?;
    bytes.truncate(count);
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// `~/x` as Herdr reports some session paths.
fn expand_home(path: &Path) -> PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix("~/")) {
        Some(rest) => Roots::from_env().home.join(rest),
        None => path.to_path_buf(),
    }
}

fn host_for(options: &LastOptions) -> Result<Host> {
    let override_host = options.host.clone();
    let lookup = |key: &str| match key {
        "PLANNOTATOR_TUI_HOST" => override_host.clone().or_else(|| std::env::var(key).ok()),
        _ => std::env::var(key).ok(),
    };
    match detect_host(lookup) {
        Ok(host) => Ok(host),
        Err(HostError::Unsupported(name)) => {
            let supported: Vec<&str> = Host::ALL.iter().map(|host| host.label()).collect();
            bail!("{name} is not supported yet; supported hosts: {} (or use --stdin)", supported.join(", "))
        }
        Err(err) => Err(err.into()),
    }
}

/// The agent pane's cwd when the Herdr launcher set it, else our own.
fn agent_cwd() -> Result<PathBuf> {
    match std::env::var_os("PLANNOTATOR_TUI_CWD") {
        Some(dir) => Ok(PathBuf::from(dir)),
        None => std::env::current_dir().context("current directory"),
    }
}

/// The agent pane's recent output as a document, when Herdr and a target pane are known.
/// Lossy (no markdown structure survives a terminal), so only a fallback.
pub(crate) fn screen_fallback(env: &crate::herdr::context::HerdrEnv) -> Option<DocumentSource> {
    let target = env.delivery_target()?;
    if !env.in_herdr {
        return None;
    }
    let output = crate::program_resume::child(&env.bin)
        .args(["agent", "read", &target.pane, "--source", "recent-unwrapped", "--format", "text"])
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    let text = String::from_utf8_lossy(&output.stdout).trim_end().to_owned();
    if text.is_empty() {
        return None;
    }
    let host = env.host.clone().or(target.agent).unwrap_or_else(|| "agent".to_owned());
    Some(DocumentSource::new(
        text,
        format!("{host} · screen"),
        true,
        Provenance::AgentMessage { host, session: None, message_id: None },
    ))
}

#[cfg(test)]
#[allow(clippy::expect_used, reason = "tests assert by panicking")]
mod tests {
    use super::*;

    /// One user turn and one assistant turn, the shape `claude::parse_messages` reads.
    fn transcript(dir: &Path) -> PathBuf {
        let path = dir.join("session.jsonl");
        std::fs::write(
            &path,
            concat!(
                r#"{"parentUuid":null,"isSidechain":false,"type":"user","#,
                r#""message":{"role":"user","content":"prompt"},"uuid":"u1","#,
                r#""timestamp":"2026-08-28T10:00:00.000Z"}"#,
                "\n",
                r#"{"parentUuid":"u1","isSidechain":false,"type":"assistant","#,
                r#""message":{"role":"assistant","content":[{"type":"text","text":"reply"}]},"#,
                r#""uuid":"s1","timestamp":"2026-08-28T10:01:00.000Z"}"#,
                "\n",
            ),
        )
        .expect("transcript");
        path
    }

    #[test]
    fn a_transcript_without_an_id_in_its_name_keeps_a_valid_supplied_id() {
        let dir = std::env::temp_dir().join(format!("plannotator locate keep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let options = LastOptions {
            host: Some("claude".to_owned()),
            session: Some(transcript(&dir)),
            session_id: Some("given-by-herdr".to_owned()),
            pick: 25,
            ..LastOptions::default()
        };
        let located = locate(&options).expect("the named transcript is read");
        assert_eq!(located.session_id.as_deref(), Some("given-by-herdr"));
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn a_transcript_named_on_the_command_line_is_never_reported_as_a_guess() {
        let dir = std::env::temp_dir().join(format!("plannotator locate ü-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let options = LastOptions {
            host: Some("claude".to_owned()),
            session: Some(transcript(&dir)),
            pick: 25,
            ..LastOptions::default()
        };

        let located = locate(&options).expect("the named transcript is read");

        assert_eq!(located.discovery, Discovery::Exact);
        assert_eq!(located.replies.first().map(|r| r.message.text.as_str()), Some("reply"));
        assert_eq!(located.replies.first().and_then(|r| r.prompt.as_deref()), Some("prompt"));
        assert_eq!(located.session_id, None, "`session.jsonl` is not a session id");
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn the_transcript_name_is_the_authority_over_a_supplied_id() {
        let dir = std::env::temp_dir().join(format!("plannotator locate id-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let id = "01a04583-a848-7b21-a890-f3ed0c9fef05";
        let named = dir.join(format!("{id}.jsonl"));
        std::fs::copy(transcript(&dir), &named).expect("copy");
        let options = LastOptions {
            host: Some("claude".to_owned()),
            session: Some(named),
            pick: 25,
            ..LastOptions::default()
        };

        let located = locate(&options).expect("the named transcript is read");
        assert_eq!(located.session_id.as_deref(), Some(id));

        // An id that contradicts the file's own name must not relabel the file.
        let other = LastOptions {
            session_id: Some("22222222-2222-4222-8222-222222222222".to_owned()),
            ..options.clone()
        };
        let located = locate(&other).expect("the named transcript is read");
        assert_eq!(located.session_id.as_deref(), Some(id));

        // A path-shaped id is rejected before any reader runs.
        let bogus = LastOptions { session_id: Some("/etc/passwd".to_owned()), ..options };
        let err = locate(&bogus).err().expect("a path is not a session id");
        assert!(err.to_string().contains("invalid session id"), "{err:#}");
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    /// A Pi session header and `entries`, as Pi writes them after `/new`.
    fn pi_session(dir: &Path, name: &str, entries: &[&str]) -> PathBuf {
        let header = r#"{"type":"session","version":3,"id":"01a04968-90e4-745a-a8d3-6903d935f391","timestamp":"2026-08-28T17:26:24.740Z","cwd":"/work/project"}"#;
        let path = dir.join(name);
        let lines: Vec<&str> = std::iter::once(header).chain(entries.iter().copied()).collect();
        std::fs::write(&path, lines.join("\n") + "\n").expect("transcript");
        path
    }

    fn pi_options(session: PathBuf) -> LastOptions {
        LastOptions {
            host: Some("pi".to_owned()),
            session: Some(session),
            pick: 25,
            ..LastOptions::default()
        }
    }

    fn no_reply_yet(options: &LastOptions) -> Option<Host> {
        let err = locate(options).err().expect("there is no reply to open");
        err.downcast_ref::<NoReplyYet>().map(|empty| empty.host)
    }

    #[test]
    fn a_named_transcript_not_written_yet_is_a_session_with_no_reply_yet() {
        let dir = std::env::temp_dir().join(format!("plannotator locate unwritten-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let options = pi_options(dir.join("2026-08-28T17-26-24-740Z_01a04968.jsonl"));
        assert_eq!(no_reply_yet(&options), Some(Host::Pi));
        let err = locate(&options).err().expect("no reply");
        assert!(err.to_string().ends_with("does not exist yet"), "{err:#}");
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn a_pi_session_with_only_a_prompt_or_a_tool_only_turn_has_no_reply_yet() {
        let dir = std::env::temp_dir().join(format!("plannotator locate no-reply-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let prompt = r#"{"type":"message","id":"u1","parentId":null,"timestamp":"2026-08-28T17:26:30.080Z","message":{"role":"user","content":[{"type":"text","text":"prompt"}]}}"#;
        let tools = r#"{"type":"message","id":"a1","parentId":"u1","timestamp":"2026-08-28T17:26:34.184Z","message":{"role":"assistant","content":[{"type":"toolCall","id":"call_1","name":"bash","arguments":{"command":"ls"}}]}}"#;
        let result = r#"{"type":"message","id":"r1","parentId":"a1","timestamp":"2026-08-28T17:26:34.584Z","message":{"role":"toolResult","toolCallId":"call_1","toolName":"bash","content":[{"type":"text","text":"out"}]}}"#;

        let only_prompt = pi_session(&dir, "prompt.jsonl", &[prompt]);
        assert_eq!(no_reply_yet(&pi_options(only_prompt)), Some(Host::Pi));
        let tool_turn = pi_session(&dir, "tools.jsonl", &[prompt, tools, result]);
        let err = locate(&pi_options(tool_turn.clone())).err().expect("no reply");
        assert!(err.downcast_ref::<NoReplyYet>().is_some(), "{err:#}");
        assert_eq!(
            err.to_string(),
            format!("transcript {} has no assistant messages yet", tool_turn.display()),
            "an empty transcript keeps the wording it had before the page"
        );
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn a_new_codex_session_has_no_reply_yet_but_a_later_turn_without_one_is_an_error() {
        let dir = std::env::temp_dir().join(format!("plannotator locate codex-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let meta = r#"{"type":"session_meta","payload":{"id":"t1","cwd":"/work/project"}}"#;
        let started = r#"{"type":"event_msg","payload":{"type":"task_started"}}"#;
        let prompt = r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"prompt"}]}}"#;
        let reply = r#"{"type":"response_item","payload":{"type":"message","role":"assistant","id":"m1","content":[{"type":"output_text","text":"reply"}]}}"#;
        let complete = r#"{"type":"event_msg","payload":{"type":"task_complete"}}"#;
        let tool =
            r#"{"type":"response_item","payload":{"type":"function_call","name":"shell","arguments":"{}"}}"#;
        let rollout = |name: &str, lines: &[&str]| {
            let path = dir.join(name);
            std::fs::write(&path, lines.join("\n") + "\n").expect("rollout");
            LastOptions {
                host: Some("codex".to_owned()),
                session: Some(path),
                pick: 25,
                ..LastOptions::default()
            }
        };

        let new = rollout("new.jsonl", &[meta, started, prompt]);
        assert_eq!(no_reply_yet(&new), Some(Host::Codex));
        // Turn 1 answered, turn 2 only a tool call so far: the reader sees the active turn only,
        // but the session has replied, so this is not the page's case.
        let second =
            rollout("second.jsonl", &[meta, started, prompt, reply, complete, started, prompt, tool]);
        assert_eq!(no_reply_yet(&second), None);
        let err = locate(&second).err().expect("no reply in this turn");
        assert!(err.to_string().ends_with("has no assistant messages yet"), "{err:#}");
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn a_pi_branch_without_a_reply_in_a_session_that_replied_is_an_error() {
        let dir = std::env::temp_dir().join(format!("plannotator locate pi-branch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let prompt = r#"{"type":"message","id":"u1","parentId":null,"timestamp":"2026-08-28T17:26:30.080Z","message":{"role":"user","content":[{"type":"text","text":"prompt"}]}}"#;
        let reply = r#"{"type":"message","id":"a1","parentId":"u1","timestamp":"2026-08-28T17:26:34.184Z","message":{"role":"assistant","content":[{"type":"text","text":"reply"}]}}"#;
        // Rewound to before the first reply and asked again: a new branch from the root.
        let again = r#"{"type":"message","id":"u2","parentId":null,"timestamp":"2026-08-28T17:27:00.000Z","message":{"role":"user","content":[{"type":"text","text":"again"}]}}"#;
        let path = pi_session(&dir, "rewound.jsonl", &[prompt, reply, again]);
        assert_eq!(no_reply_yet(&pi_options(path)), None);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn a_transcript_that_cannot_be_read_is_still_an_error() {
        let dir = std::env::temp_dir().join(format!("plannotator locate unreadable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        // A directory where the transcript should be: there, but not readable as one.
        assert_eq!(no_reply_yet(&pi_options(dir.clone())), None);
        let garbled = dir.join("garbled.jsonl");
        std::fs::write(&garbled, b"{\"type\":\"session\"}\n\xff\xfe\n").expect("transcript");
        assert_eq!(no_reply_yet(&pi_options(garbled)), None);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn only_a_claude_guess_from_a_listed_profile_names_its_profile() {
        let configured = Path::new("/Users/me/.claude");
        let listed = Path::new("/Users/me/.config/claude/projects/-w/0c0c.jsonl");
        let named = guessed_in_listed_profile(Host::ClaudeCode, Discovery::Folder, listed, configured);
        assert_eq!(named.as_deref(), Some(Path::new("/Users/me/.config/claude")));
        let exact = guessed_in_listed_profile(Host::ClaudeCode, Discovery::Exact, listed, configured);
        assert_eq!(exact, None, "the agent's own session is no guess");
        let own = Path::new("/Users/me/.claude/projects/-w/0c0c.jsonl");
        let default = guessed_in_listed_profile(Host::ClaudeCode, Discovery::Folder, own, configured);
        assert_eq!(default, None, "the configured profile goes without saying");
    }

    #[test]
    fn the_page_status_says_what_is_missing_before_the_path() {
        let transcript = PathBuf::from("/nowhere/sessions/new.jsonl");
        let missing = NoReplyYet { host: Host::Pi, transcript: transcript.clone(), written: false };
        assert_eq!(missing.status(), "not written yet: /nowhere/sessions/new.jsonl");
        let empty = NoReplyYet { host: Host::Pi, transcript, written: true };
        assert_eq!(empty.status(), "no reply yet in /nowhere/sessions/new.jsonl");
    }
}
