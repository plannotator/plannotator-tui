//! The variables that say where an agent keeps its transcripts. A review pane starts in its
//! terminal server's environment (Rex's, Herdr's, hc's), not the agent's, so a launcher passes
//! these on to a pane that reads the agent's transcripts: the values the agent process was
//! started with where the system shows them, else the launcher's own.

/// Every variable `last` reads to find an agent's transcripts (`last/roots.rs`). `XDG_DATA_HOME`
/// is left out: it also moves this program's own data.
pub(crate) const VARS: [&str; 13] = [
    "CLAUDE_CONFIG_DIR",
    "CODEX_HOME",
    "COPILOT_HOME",
    "FACTORY_CONFIG_DIR",
    "PI_CODING_AGENT_DIR",
    "PI_CODING_AGENT_SESSION_DIR",
    "ANTIGRAVITY_CLI_HOME",
    "ANTIGRAVITY_APP_DATA_DIR",
    "GROK_HOME",
    "DEVIN_SESSIONS_DIR",
    "CHISEL_SESSION_DB",
    "HERMES_HOME",
    "OPENCODE_DB",
];

/// `NAME=value` for the pane's environment: the homes agent process `pid` was started with,
/// else this launcher's.
pub(crate) fn for_agent(pid: Option<u32>) -> Vec<String> {
    let agent = pid.and_then(started_with);
    assignments(agent.as_deref(), |name| std::env::var(name).ok())
}

/// `NAME=value` for each of [`VARS`]: the agent's value when its environment is known, else
/// `own`'s. A home the agent goes without but `own` sets is passed on empty, which `last` reads
/// as unset: that agent keeps its transcripts in the default place.
fn assignments(agent: Option<&[(String, String)]>, own: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let own = |name: &str| own(name).filter(|value| !value.is_empty());
    VARS.iter()
        .filter_map(|name| match agent {
            None => own(name).map(|value| format!("{name}={value}")),
            Some(agent) => match agent.iter().find(|(key, _)| key == name) {
                Some((_, value)) => Some(format!("{name}={value}")),
                None => own(name).map(|_| format!("{name}=")),
            },
        })
        .collect()
}

/// The homes process `pid` was started with (later changes to its environment don't show), or
/// `None` when its environment can't be read.
#[cfg(target_os = "linux")]
fn started_with(pid: u32) -> Option<Vec<(String, String)>> {
    from_environ(&std::fs::read(format!("/proc/{pid}/environ")).ok()?)
}

/// The homes process `pid` was started with, as `ps -E` shows them. `ps` reads them with
/// `sysctl(KERN_PROCARGS2)`, which this crate cannot call without `unsafe`. macOS shows another
/// process's environment only to its owner, and never that of Apple's own programs; an agent is
/// not one. The system's `ps`, not one earlier on `PATH` that prints something else.
#[cfg(target_os = "macos")]
fn started_with(pid: u32) -> Option<Vec<(String, String)>> {
    let command = |flags: &[&str]| {
        let output = crate::program_resume::child("/bin/ps")
            .args(flags)
            .args(["-ww", "-o", "command=", "-p", &pid.to_string()])
            // In the C locale `ps` escapes every byte outside ASCII.
            .env("LC_ALL", "en_US.UTF-8")
            .output()
            .ok()?;
        output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
    };
    from_ps(&command(&["-E"])?, &command(&[])?)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn started_with(_pid: u32) -> Option<Vec<(String, String)>> {
    None
}

/// The homes in a `/proc/<pid>/environ`: `NAME=value` entries, each ended by a NUL.
#[cfg_attr(not(target_os = "linux"), allow(dead_code, reason = "Linux reads /proc"))]
fn from_environ(environ: &[u8]) -> Option<Vec<(String, String)>> {
    let entries: Vec<&[u8]> = environ.split(|byte| *byte == 0).filter(|entry| !entry.is_empty()).collect();
    homes_in(&entries)
}

/// The homes in `ps -E -o command=` output, given `ps -o command=` for the same process: the
/// arguments, then the environment, every one followed by a space. An entry starts at a word
/// shaped `NAME=`, so a value holding a space before such a word would be cut there. No path
/// an agent home names is likely to.
#[cfg_attr(not(target_os = "macos"), allow(dead_code, reason = "macOS asks ps"))]
fn from_ps(with_environment: &str, arguments: &str) -> Option<Vec<(String, String)>> {
    let line = |text: &str| text.strip_suffix('\n').unwrap_or(text).to_owned();
    let (with_environment, arguments) = (line(with_environment), line(arguments));
    let environment = with_environment.strip_prefix(&arguments)?.strip_prefix(' ')?;
    let mut entries: Vec<String> = Vec::new();
    for word in environment.split(' ') {
        match entries.last_mut() {
            Some(entry) if !starts_entry(word) => {
                entry.push(' ');
                entry.push_str(word);
            }
            _ => entries.push(word.to_owned()),
        }
    }
    homes_in(&entries.iter().map(String::as_bytes).collect::<Vec<_>>())
}

fn starts_entry(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// The homes set to something among `NAME=value` `entries`. Not one `NAME=value` entry (`ps`
/// printing only spaces, or a process title written over the environment), a home set twice or
/// to bytes that are not text: the environment says nothing for certain, so `None`.
fn homes_in(entries: &[&[u8]]) -> Option<Vec<(String, String)>> {
    if !entries.iter().any(|entry| starts_entry(&String::from_utf8_lossy(entry))) {
        return None;
    }
    let mut homes = Vec::new();
    for name in VARS {
        let mut values =
            entries.iter().filter_map(|entry| entry.strip_prefix(name.as_bytes())?.strip_prefix(b"="));
        let Some(value) = values.next() else { continue };
        if values.next().is_some() {
            return None;
        }
        let value = std::str::from_utf8(value).ok()?;
        if !value.is_empty() {
            homes.push((name.to_owned(), value.to_owned()));
        }
    }
    Some(homes)
}

#[cfg(test)]
#[allow(clippy::expect_used, reason = "tests assert by panicking")]
mod tests {
    use super::*;

    fn lookup<'a>(pairs: &'a [(&str, &str)]) -> impl Fn(&str) -> Option<String> + 'a {
        |name| pairs.iter().find(|(key, _)| *key == name).map(|(_, value)| (*value).to_owned())
    }

    fn homes(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
    }

    #[test]
    fn the_launchers_agent_homes_are_passed_on_and_nothing_else() {
        let own = [
            ("CLAUDE_CONFIG_DIR", "/Users/me/.config/claude"),
            ("PI_CODING_AGENT_SESSION_DIR", "/p/pi sessions ü"),
            ("CODEX_HOME", ""),
            ("XDG_DATA_HOME", "/x"),
            ("PATH", "/bin"),
        ];
        assert_eq!(
            assignments(None, lookup(&own)),
            ["CLAUDE_CONFIG_DIR=/Users/me/.config/claude", "PI_CODING_AGENT_SESSION_DIR=/p/pi sessions ü"],
            "an empty value is no home, and other variables stay the server's"
        );
    }

    #[test]
    fn the_agents_own_homes_beat_the_launchers_and_one_it_goes_without_is_cleared() {
        let own = [("CLAUDE_CONFIG_DIR", "/Users/me/.claude-work"), ("CODEX_HOME", "/Users/me/.codex-work")];
        let agent = homes(&[("CLAUDE_CONFIG_DIR", "/Users/me/.config/claude"), ("HERMES_HOME", "/h")]);
        assert_eq!(
            assignments(Some(&agent), lookup(&own)),
            ["CLAUDE_CONFIG_DIR=/Users/me/.config/claude", "CODEX_HOME=", "HERMES_HOME=/h"],
            "the agent's environment is the truth wherever it is known"
        );
    }

    #[test]
    fn a_proc_environ_yields_the_homes_set_in_it() {
        let environ = b"PATH=/usr/bin\0CLAUDE_CONFIG_DIR=/home/me/.config/claude\0CODEX_HOME=\0\
            PI_CODING_AGENT_DIR=/home/me/pi \xc3\xbc\0NOT_CLAUDE_CONFIG_DIR=/x\0";
        assert_eq!(
            from_environ(environ),
            Some(homes(&[
                ("CLAUDE_CONFIG_DIR", "/home/me/.config/claude"),
                ("PI_CODING_AGENT_DIR", "/home/me/pi ü")
            ]))
        );
        assert_eq!(from_environ(b"PATH=/usr/bin\0"), Some(Vec::new()), "read, and no homes in it");
        assert_eq!(from_environ(b""), None, "an empty environment was not read");
        assert_eq!(from_environ(b"python3: worker\0\0\0"), None, "a title written over it is no environment");
        assert_eq!(from_environ(b"CODEX_HOME=/a\0CODEX_HOME=/b\0"), None, "a home set twice is not trusted");
        assert_eq!(from_environ(b"CODEX_HOME=/\xff\0"), None, "a home that is not text is not trusted");
    }

    /// `ps -E -ww -o command=` and `ps -ww -o command=` for a Claude Code started with
    /// `CLAUDE_CONFIG_DIR` under Application Support, as macOS 26 prints them.
    const PS_ARGUMENTS: &str = "claude -p say CLAUDE_CONFIG_DIR=/not/an/entry\n";
    const PS_ENVIRONMENT: &str = "claude -p say CLAUDE_CONFIG_DIR=/not/an/entry TERM=xterm-256color \
        CLAUDE_CONFIG_DIR=/Users/me/Library/Application Support/claude ü HOME=/Users/me _=/usr/bin/claude\n";

    #[test]
    fn ps_output_yields_the_homes_in_the_environment_and_none_from_the_arguments() {
        assert_eq!(
            from_ps(PS_ENVIRONMENT, PS_ARGUMENTS),
            Some(homes(&[("CLAUDE_CONFIG_DIR", "/Users/me/Library/Application Support/claude ü")]))
        );
        assert_eq!(from_ps(PS_ARGUMENTS, PS_ARGUMENTS), None, "a hidden environment was not read");
        assert_eq!(from_ps("claude  \n", "claude \n"), None, "nothing but spaces is no environment");
        assert_eq!(
            from_ps(PS_ENVIRONMENT, "claude -p other\n"),
            None,
            "the process changed between the reads"
        );
        let cut = "claude CODEX_HOME=/a b CODEX_HOME=/c\n";
        assert_eq!(from_ps(cut, "claude\n"), None, "a home that shows up twice is not trusted");
    }

    /// Set in the child [`the_homes_a_child_was_started_with_are_read`] starts.
    const CHILD_VAR: &str = "PLANNOTATOR_TUI_TEST_AGENT_HOMES_CHILD";

    /// Stands in for an agent when this test binary runs as that child; a no-op otherwise.
    #[test]
    fn as_an_agent_waits_to_be_read() {
        if std::env::var_os(CHILD_VAR).is_some() {
            std::thread::sleep(std::time::Duration::from_mins(1));
        }
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn the_homes_a_child_was_started_with_are_read() {
        // Some macOS build sandboxes forbid executing the system ps: then nothing is read.
        #[cfg(target_os = "macos")]
        if std::process::Command::new("/bin/ps")
            .args(["-p", &std::process::id().to_string()])
            .output()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
        {
            assert!(started_with(std::process::id()).is_none(), "ps cannot run, so nothing is read");
            return;
        }

        let mut child = std::process::Command::new(std::env::current_exe().expect("test binary"))
            .args(["--exact", "agent_homes::tests::as_an_agent_waits_to_be_read"])
            .env(CHILD_VAR, "1")
            .env("CLAUDE_CONFIG_DIR", "/p/claude profile ü")
            .env_remove("CODEX_HOME")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawns");
        // Until the child has exec'd, its environment reads as empty or as ours: wait for its own.
        let expected = ("CLAUDE_CONFIG_DIR".to_owned(), "/p/claude profile ü".to_owned());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let read = loop {
            let read = started_with(child.id());
            if read.as_ref().is_some_and(|read| read.contains(&expected))
                || std::time::Instant::now() > deadline
            {
                break read;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        child.kill().expect("kill");
        child.wait().expect("wait");
        let read = read.expect("the environment of our own child is readable");
        assert!(
            read.contains(&("CLAUDE_CONFIG_DIR".to_owned(), "/p/claude profile ü".to_owned())),
            "{read:?}"
        );
        assert!(!read.iter().any(|(name, _)| name == "CODEX_HOME"), "{read:?}");
    }
}
