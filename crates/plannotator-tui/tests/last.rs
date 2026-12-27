//! `plannotator-tui last` through the real binary against the hosts crate's fixtures.

#![allow(clippy::expect_used, reason = "tests assert by panicking")]

use std::path::{Path, PathBuf};
use std::process::Command;

use plannotator_tui_hosts::{Role, claude, codex, copilot, droid, omp, pi};

const NAMED_CODEX_ID: &str = "11111111-1111-4111-8111-111111111111";
const NEWER_CODEX_ID: &str = "22222222-2222-4222-8222-222222222222";

/// The binary, kept away from the person's own Pi link registry: a test that needs one
/// names its own.
fn bin() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_plannotator-tui"));
    command.env("PLANNOTATOR_TUI_SESSIONS_DIR", std::env::temp_dir().join("plannotator last no registry"));
    command
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../plannotator-tui-hosts/tests/fixtures")
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("plannotator last {tag} ü-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn codex_rollout(home: &Path, day: &str, time: &str, id: &str, text: &str) {
    let file =
        home.join("sessions/2026/08").join(day).join(format!("rollout-2026-08-{day}T{time}-{id}.jsonl"));
    std::fs::create_dir_all(file.parent().expect("parent")).expect("sessions");
    std::fs::write(
        file,
        format!(
            "{{\"timestamp\":\"2026-08-{day}T{time}Z\",\"type\":\"event_msg\",\"payload\":{{\"type\":\"task_started\"}}}}\n{{\"timestamp\":\"2026-08-{day}T{time}Z\",\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"role\":\"assistant\",\"id\":\"m-{id}\",\"content\":[{{\"type\":\"output_text\",\"text\":\"{text}\"}}]}}}}\n"
        ),
    )
    .expect("rollout");
}

#[test]
fn print_writes_the_newest_assistant_message_of_a_claude_transcript() {
    let transcript = fixtures().join("claude-code.jsonl");
    let text = std::fs::read_to_string(&transcript).expect("fixture");
    let expected = claude::parse_messages(&text, 25)
        .into_iter()
        .find(|m| m.role == Role::Assistant)
        .expect("fixture has an assistant message")
        .text;
    let out = bin().args(["last", "--session"]).arg(&transcript).arg("--print").output().expect("runs");
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), expected.trim_end());
}

#[test]
fn print_reads_a_codex_thread_from_a_sessions_root() {
    let root = fixtures().join("codex");
    let files = codex::find_transcripts(&root, None);
    let contents: Vec<String> = files.iter().map(|p| std::fs::read_to_string(p).expect("file")).collect();
    let expected = codex::parse_messages(&contents, 25)
        .into_iter()
        .find(|m| m.role == Role::Assistant)
        .expect("fixture has an assistant message")
        .text;
    let out = bin()
        .args(["last", "--host", "codex", "--session"])
        .arg(&root)
        .arg("--print")
        .output()
        .expect("runs");
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), expected.trim_end());
}

#[test]
fn herdr_reported_codex_id_beats_a_newer_unrelated_rollout() {
    let root = temp_dir("codex id");
    let home = root.join("codex home");
    codex_rollout(&home, "30", "10-00-00", NAMED_CODEX_ID, "NAMED SESSION");
    codex_rollout(&home, "31", "10-00-00", NEWER_CODEX_ID, "NEWER UNRELATED SESSION");
    let out = bin()
        .env("CODEX_HOME", &home)
        .env_remove("CODEX_THREAD_ID")
        .args(["last", "--host", "codex", "--session-id", NAMED_CODEX_ID, "--print"])
        .output()
        .expect("runs");
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "NAMED SESSION");
    assert!(out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));

    let miss = bin()
        .env("CODEX_HOME", &home)
        .env_remove("CODEX_THREAD_ID")
        .args(["last", "--host", "codex", "--session-id", "missing", "--print"])
        .output()
        .expect("runs");
    assert!(miss.status.success(), "--print keeps its exit-zero contract");
    assert!(miss.stdout.is_empty(), "an exact miss must not print the newer session");
    let stderr = String::from_utf8_lossy(&miss.stderr);
    assert!(stderr.contains("no Codex session missing"), "{stderr}");
    assert!(stderr.contains(&home.join("sessions").display().to_string()), "{stderr}");
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn claude_config_override_is_used_for_an_exact_id() {
    let root = temp_dir("claude override");
    let config = root.join("Claude Config ü");
    let cwd = root.join("work tree");
    let transcript = config.join("projects").join(claude::project_slug(&cwd)).join("claude-exact.jsonl");
    std::fs::create_dir_all(transcript.parent().expect("parent")).expect("project");
    std::fs::copy(fixtures().join("claude-code.jsonl"), &transcript).expect("fixture copy");
    let text = std::fs::read_to_string(&transcript).expect("fixture");
    let expected = claude::parse_messages(&text, 25)
        .into_iter()
        .find(|message| message.role == Role::Assistant)
        .expect("assistant")
        .text;
    std::fs::create_dir_all(&cwd).expect("cwd");
    let out = bin()
        .current_dir(&cwd)
        .env("CLAUDE_CONFIG_DIR", &config)
        .env("PLANNOTATOR_TUI_CWD", &cwd)
        .args(["last", "--host", "claude", "--session-id", "claude-exact", "--print"])
        .output()
        .expect("runs");
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), expected.trim_end());
    std::fs::remove_dir_all(root).expect("cleanup");
}

/// A session kept in `profile`, looked up by id with no `CLAUDE_CONFIG_DIR` and `config` as
/// the config file. Returns the output and the reply the session ends with.
fn exact_claude_lookup_in_profile(tag: &str, profile: &str, config: &str) -> (std::process::Output, String) {
    let root = temp_dir(tag);
    let home = root.join("home");
    let cwd = root.join("work tree");
    let id = "d2fcdbb5-0814-432c-8427-f1fcc75f603d";
    std::fs::create_dir_all(home.join(".claude/projects")).expect("default config");
    let transcript = home.join(profile).join("projects/-elsewhere").join(format!("{id}.jsonl"));
    std::fs::create_dir_all(transcript.parent().expect("parent")).expect("project");
    std::fs::copy(fixtures().join("claude-code.jsonl"), &transcript).expect("fixture copy");
    let text = std::fs::read_to_string(&transcript).expect("fixture");
    let expected = claude::parse_messages(&text, 25)
        .into_iter()
        .find(|message| message.role == Role::Assistant)
        .expect("assistant")
        .text;
    std::fs::create_dir_all(&cwd).expect("cwd");
    let config_file = root.join("config.toml");
    std::fs::write(&config_file, config).expect("config");
    let out = bin()
        .current_dir(&cwd)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("PLANNOTATOR_TUI_CONFIG", &config_file)
        .env_remove("CLAUDE_CONFIG_DIR")
        .env("PLANNOTATOR_TUI_CWD", &cwd)
        .args(["last", "--host", "claude", "--session-id", id, "--print"])
        .output()
        .expect("runs");
    std::fs::remove_dir_all(root).expect("cleanup");
    (out, expected)
}

#[test]
fn an_exact_claude_id_is_found_in_a_listed_profile_dir() {
    let (out, expected) = exact_claude_lookup_in_profile(
        "claude listed profile",
        "work-profile",
        "[last]\nclaude_profile_dirs = [\"~/work-profile\"]\n",
    );
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), expected.trim_end());
}

#[test]
fn an_exact_claude_id_survives_a_config_file_with_an_error() {
    let (out, expected) =
        exact_claude_lookup_in_profile("claude broken config", ".claude", "[herdr]\nplacment = \"popup\"\n");
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), expected.trim_end());
}

#[test]
fn a_session_not_found_names_the_listed_profile_dir_that_does_not_exist() {
    let (out, _) = exact_claude_lookup_in_profile(
        "claude missing profile",
        ".claude-max",
        "[last]\nclaude_profile_dirs = [\"~/.claude-gone\"]\n",
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    let missing = stderr.split_once("(missing: ").map(|(_, rest)| rest.trim_end()).expect("named");
    assert!(missing.ends_with(".claude-gone)") && !missing.contains(", "), "{stderr}");
}

#[test]
fn a_listed_profile_dir_that_does_not_exist_is_no_error_when_the_session_is_found() {
    let (out, expected) = exact_claude_lookup_in_profile(
        "claude found despite missing",
        ".claude-max",
        "[last]\nclaude_profile_dirs = [\"~/.claude-gone\", \"~/.claude-max\"]\n",
    );
    assert!(out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), expected.trim_end());
}

#[test]
fn an_exact_claude_id_in_an_unlisted_profile_dir_is_not_found() {
    let (out, _) = exact_claude_lookup_in_profile("claude unlisted profile", ".claude-max", "");
    assert!(out.stdout.is_empty(), "{}", String::from_utf8_lossy(&out.stdout));
    assert!(String::from_utf8_lossy(&out.stderr).contains("no Claude Code session"));
}

/// A Claude Code transcript in `profile`, filed under `folder`, whose only reply is `reply`,
/// last written `age` seconds ago.
fn claude_transcript(profile: &Path, folder: &Path, id: &str, reply: &str, age: u64) {
    let file = profile.join("projects").join(claude::project_slug(folder)).join(format!("{id}.jsonl"));
    std::fs::create_dir_all(file.parent().expect("parent")).expect("project");
    let lines = [
        serde_json::json!({"type": "user", "uuid": "u1", "message": {"role": "user", "content": "prompt"},
            "timestamp": "2026-08-28T10:00:00.000Z"}),
        serde_json::json!({"type": "assistant", "uuid": "a1", "parentUuid": "u1",
            "message": {"role": "assistant", "content": [{"type": "text", "text": reply}]},
            "timestamp": "2026-08-28T10:01:00.000Z"}),
    ];
    std::fs::write(&file, lines.map(|line| line.to_string() + "\n").concat()).expect("transcript");
    let written = std::time::SystemTime::now() - std::time::Duration::from_secs(age);
    std::fs::File::options().write(true).open(&file).and_then(|f| f.set_modified(written)).expect("mtime");
}

/// `last --host claude --pid 4242 --print` in `cwd`, with `home` as the home directory, no
/// `CLAUDE_CONFIG_DIR` and `config` as the config file: the stdout, else the stderr.
fn claude_last_by_pid(home: &Path, cwd: &Path, config: &str) -> String {
    let config_file = home.join("plannotator.toml");
    std::fs::write(&config_file, config).expect("config");
    std::fs::create_dir_all(cwd).expect("cwd");
    let out = bin()
        .current_dir(cwd)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("PLANNOTATOR_TUI_CONFIG", &config_file)
        .env_remove("CLAUDE_CONFIG_DIR")
        .env("PLANNOTATOR_TUI_CWD", cwd)
        .args(["last", "--host", "claude", "--pid", "4242", "--print"])
        .output()
        .expect("runs");
    let stdout = String::from_utf8_lossy(&out.stdout).trim_end().to_owned();
    if stdout.is_empty() { String::from_utf8_lossy(&out.stderr).into_owned() } else { stdout }
}

const LISTS_CONFIG_CLAUDE: &str = "[last]\nclaude_profile_dirs = [\"~/.config/claude\"]\n";

#[test]
fn a_claude_pid_registered_in_a_listed_profile_beats_the_default_profiles_folder() {
    let root = temp_dir("claude pid in profile");
    let (home, cwd) = (root.join("home"), root.join("work tree"));
    let id = "0b7c4c5e-6b0a-4a8e-9d55-1f6f2a3b4c5d";
    claude_transcript(&home.join(".claude"), &cwd, "1d0c0c0c-0000-4000-8000-000000000001", "months old", 0);
    let profile = home.join(".config/claude");
    claude_transcript(&profile, &cwd, id, "the agent's reply", 3600);
    std::fs::create_dir_all(profile.join("sessions")).expect("sessions");
    let session = serde_json::json!({"pid": 4242, "sessionId": id, "cwd": cwd, "startedAt": 1});
    std::fs::write(profile.join("sessions/4242.json"), session.to_string()).expect("session");

    assert_eq!(claude_last_by_pid(&home, &cwd, LISTS_CONFIG_CLAUDE), "the agent's reply");
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn a_claude_folder_guess_is_the_newest_transcript_for_the_folder_across_listed_profiles() {
    let root = temp_dir("claude guess across profiles");
    let (home, cwd) = (root.join("home"), root.join("work tree"));
    claude_transcript(&home.join(".claude"), &cwd, "1d0c0c0c-0000-4000-8000-000000000001", "older", 7200);
    claude_transcript(
        &home.join(".config/claude"),
        &cwd,
        "1d0c0c0c-0000-4000-8000-000000000002",
        "newer",
        60,
    );
    assert_eq!(claude_last_by_pid(&home, &cwd, LISTS_CONFIG_CLAUDE), "newer");
    assert_eq!(claude_last_by_pid(&home, &cwd, ""), "older", "an unlisted profile is not searched");
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn a_claude_transcript_for_the_folder_itself_beats_a_newer_one_for_a_parent_folder() {
    let root = temp_dir("claude guess parent");
    let (home, cwd) = (root.join("home"), root.join("work tree"));
    claude_transcript(
        &home.join(".claude"),
        &cwd,
        "1d0c0c0c-0000-4000-8000-000000000001",
        "this folder's",
        7200,
    );
    claude_transcript(
        &home.join(".config/claude"),
        &root,
        "1d0c0c0c-0000-4000-8000-000000000002",
        "parent's",
        0,
    );
    assert_eq!(claude_last_by_pid(&home, &cwd, LISTS_CONFIG_CLAUDE), "this folder's");
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn print_reads_a_copilot_session_directory() {
    let dir = fixtures().join("copilot/session-state/aaaa1111-0000-4000-8000-000000000001");
    let events = std::fs::read_to_string(dir.join("events.jsonl")).expect("fixture");
    let expected = copilot::parse_messages(&events, 25)
        .into_iter()
        .find(|m| m.role == Role::Assistant)
        .expect("fixture has an assistant message")
        .text;
    let out = bin()
        .args(["last", "--host", "copilot", "--session"])
        .arg(&dir)
        .arg("--print")
        .output()
        .expect("runs");
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), expected.trim_end());
}

#[test]
fn print_reads_a_droid_log() {
    let log = fixtures().join("droid/sessions/-Users-me-repo/be4202cc-4266-4e3b-b0f1-9324af19e4be.jsonl");
    let text = std::fs::read_to_string(&log).expect("fixture");
    let expected = droid::parse_messages(&text, 25)
        .into_iter()
        .find(|m| m.role == Role::Assistant)
        .expect("fixture has an assistant message")
        .text;
    let out =
        bin().args(["last", "--host", "droid", "--session"]).arg(&log).arg("--print").output().expect("runs");
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), expected.trim_end());
}

#[test]
fn print_never_fails_the_caller_when_nothing_is_found() {
    let missing = fixtures().join("does-not-exist.jsonl");
    let out = bin().args(["last", "--session"]).arg(&missing).arg("--print").output().expect("runs");
    assert!(out.status.success(), "exit 0 is the contract");
    assert_eq!(out.stdout, [] as [u8; 0]);
    assert!(String::from_utf8_lossy(&out.stderr).contains("does-not-exist.jsonl"));
}

#[test]
fn stdin_is_printed_back_verbatim() {
    use std::io::Write as _;
    let mut child = bin()
        .args(["last", "--stdin", "--print"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("spawns");
    child.stdin.take().expect("stdin").write_all(b"# hi\n\nfrom stdin\n").expect("write");
    let out = child.wait_with_output().expect("runs");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "# hi\n\nfrom stdin\n");
}

#[test]
fn print_writes_the_newest_assistant_message_of_a_pi_session() {
    let transcript = fixtures().join("pi.jsonl");
    let text = std::fs::read_to_string(&transcript).expect("fixture");
    let expected = pi::parse_messages(&text, 25)
        .into_iter()
        .find(|m| m.role == Role::Assistant)
        .expect("fixture has an assistant message")
        .text;
    let out = bin()
        .args(["last", "--host", "pi", "--session"])
        .arg(&transcript)
        .arg("--print")
        .output()
        .expect("runs");
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), expected.trim_end());
}

#[test]
fn a_pi_pid_in_the_link_registry_picks_its_session_over_a_newer_one_in_the_same_folder() {
    let root = temp_dir("pi pid");
    let cwd = PathBuf::from("/w/two-pis");
    let bucket = root.join("sessions").join(pi::encoded_dir(&cwd));
    std::fs::create_dir_all(&bucket).expect("bucket");
    let session = |name: &str, reply: &str| {
        let path = bucket.join(format!("{name}.jsonl"));
        std::fs::write(
            &path,
            format!(
                "{{\"type\":\"session\",\"id\":\"{name}\",\"cwd\":\"/w/two-pis\"}}\n\
                 {{\"type\":\"message\",\"id\":\"{name}-1\",\"parentId\":null,\"message\":{{\"role\":\"assistant\",\"content\":[{{\"type\":\"text\",\"text\":\"{reply}\"}}]}}}}\n"
            ),
        )
        .expect("session");
        path
    };
    let focused = session("2026-08-01_focused", "from the focused pi");
    std::thread::sleep(std::time::Duration::from_millis(20));
    session("2026-08-02_other", "from the other pi");
    let registry = root.join("registry");
    std::fs::create_dir_all(registry.join("pi")).expect("registry");
    let entry = serde_json::json!({ "v": 1, "host": "pi", "id": "focused", "pid": 4242, "cwd": cwd,
        "transcript": focused, "port": live_pi_port(), "token": "t", "updated": 1 });
    std::fs::write(registry.join("pi/focused-4242.json"), entry.to_string()).expect("entry");
    let last = |pid: &str| {
        let out = bin()
            .args(["last", "--host", "pi", "--pid", pid, "--print"])
            .env("PI_CODING_AGENT_SESSION_DIR", root.join("sessions"))
            .env("PLANNOTATOR_TUI_SESSIONS_DIR", &registry)
            .env("PLANNOTATOR_TUI_CWD", &cwd)
            .output()
            .expect("runs");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    assert_eq!(last("4242"), "from the focused pi");
    assert_eq!(last("4343"), "from the other pi", "an unregistered pid keeps the folder's newest");
    std::fs::remove_dir_all(root).ok();
}

/// A port that answers every request line as a running Pi answers a ping.
fn live_pi_port() -> u16 {
    use std::io::{BufRead as _, Write as _};
    let (listener, port) = loop {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("listen");
        let port = listener.local_addr().expect("addr").port();
        if !DEAD_PORTS.lock().expect("dead ports").contains(&port) {
            break (listener, port);
        }
    };
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut line = String::new();
            let _ = std::io::BufReader::new(&stream).read_line(&mut line);
            let _ = stream.write_all(b"{\"ok\":true}\n");
        }
    });
    port
}

/// Ports given out by `dead_pi_port`. The system can hand a freed port to the next bind of
/// port 0, so without this a test running alongside could start a live Pi on a dead one.
static DEAD_PORTS: std::sync::Mutex<Vec<u16>> = std::sync::Mutex::new(Vec::new());

/// A port nothing listens on: the entry of a Pi that is gone.
fn dead_pi_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("listen");
    let port = listener.local_addr().expect("addr").port();
    DEAD_PORTS.lock().expect("dead ports").push(port);
    port
}

/// A Pi link registry holding these entries (each gets an id, pid 4242, a running Pi's
/// port and the rest unless it names them), and a `last --print` run against it.
fn last_with_pi_entries(tag: &str, entries: &[serde_json::Value], args: &[&str]) -> (String, String) {
    let registry = temp_dir(tag);
    std::fs::create_dir_all(registry.join("pi")).expect("registry");
    for (n, fields) in entries.iter().enumerate() {
        let mut entry = serde_json::json!({ "v": 1, "host": "pi", "id": format!("s{n}"), "pid": 4242,
            "cwd": "/w", "port": live_pi_port(), "token": "t", "updated": n });
        if let (Some(entry), Some(fields)) = (entry.as_object_mut(), fields.as_object()) {
            entry.extend(fields.clone());
        }
        let field = |key: &str| entry.get(key).map(ToString::to_string).expect("field");
        let name = format!("{}-{}.json", field("id").trim_matches('"'), field("pid"));
        std::fs::write(registry.join("pi").join(name), entry.to_string()).expect("entry");
    }
    let out = bin()
        .args(["last", "--host", "pi", "--print"])
        .args(args)
        .env("PLANNOTATOR_TUI_SESSIONS_DIR", &registry)
        .env("PLANNOTATOR_TUI_CWD", "/w/no-sessions-here")
        .env("PI_CODING_AGENT_SESSION_DIR", registry.join("no-sessions"))
        .output()
        .expect("runs");
    std::fs::remove_dir_all(registry).ok();
    (
        String::from_utf8_lossy(&out.stdout).trim().to_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn last_with_pi_entry(tag: &str, fields: &serde_json::Value, args: &[&str]) -> (String, String) {
    last_with_pi_entries(tag, std::slice::from_ref(fields), args)
}

#[test]
fn after_a_tree_move_pi_last_opens_the_reply_on_the_branch_pi_stands_on() {
    // The fixture has two branches; its newest entry, `0c0c0c0c`, ends the second. The
    // entry says Pi moved back to the first one's reply and has written nothing since.
    let transcript = fixtures().join("pi.jsonl");
    let moved = serde_json::json!({ "transcript": transcript, "tip": "0c0c0c0c", "leaf": "dbcc01c1" });
    let path = transcript.to_str().expect("path");
    for args in [&["--pid", "4242"][..], &["--session", path][..], &["--pid", "4242", "--session", path][..]]
    {
        let (out, err) = last_with_pi_entry("pi tree move", &moved, args);
        assert_eq!(out, "assistant text 2 (abandoned)", "{args:?}: {err}");
    }
}

#[test]
fn a_pi_entry_written_before_the_newest_entry_or_without_a_position_keeps_the_newest_branch() {
    let transcript = fixtures().join("pi.jsonl");
    for fields in [
        serde_json::json!({ "transcript": transcript, "tip": "dbcc01c1", "leaf": "dbcc01c1" }),
        serde_json::json!({ "transcript": transcript }),
    ] {
        let (out, err) = last_with_pi_entry("pi tree stale", &fields, &["--pid", "4242"]);
        assert_eq!(out, "assistant text 3", "{fields}: {err}");
    }
}

#[test]
fn two_pis_on_one_session_file_each_get_their_own_place_in_the_tree() {
    let transcript = fixtures().join("pi.jsonl");
    let entries = [
        serde_json::json!({ "pid": 1111, "transcript": transcript, "tip": "0c0c0c0c", "leaf": "0c0c0c0c" }),
        serde_json::json!({ "pid": 2222, "transcript": transcript, "tip": "0c0c0c0c", "leaf": "dbcc01c1" }),
    ];
    let path = transcript.to_str().expect("path");
    let last = |args: &[&str]| last_with_pi_entries("pi two on one file", &entries, args);
    assert_eq!(last(&["--pid", "1111"]).0, "assistant text 3", "the other Pi's newer move is not this one's");
    assert_eq!(last(&["--pid", "1111", "--session", path]).0, "assistant text 3");
    assert_eq!(last(&["--pid", "2222"]).0, "assistant text 2 (abandoned)");
    assert_eq!(
        last(&["--session", path]).0,
        "assistant text 2 (abandoned)",
        "no pid: the entry written last"
    );
}

#[test]
fn the_entry_of_a_pi_that_is_gone_is_not_trusted() {
    let transcript = fixtures().join("pi.jsonl");
    let path = transcript.to_str().expect("path");
    let gone = serde_json::json!({ "port": dead_pi_port(), "transcript": transcript, "tip": "0c0c0c0c", "leaf": "dbcc01c1" });
    let (out, err) = last_with_pi_entry("pi gone tree", &gone, &["--session", path]);
    assert_eq!(out, "assistant text 3", "a crashed Pi's place does not steer the read: {err}");
    let unsaved = serde_json::json!({ "port": dead_pi_port(), "transcript": null });
    let (out, err) = last_with_pi_entry("pi gone unsaved", &unsaved, &["--pid", "4242"]);
    assert_eq!(out, "", "the folder has no sessions");
    assert!(err.contains("no pi session for"), "a reused pid falls back to the folder: {err}");
}

#[test]
fn a_registered_pi_with_no_saved_transcript_is_not_given_another_sessions_reply() {
    for (transcript, says) in [
        (serde_json::Value::Null, "is not being saved (pi --no-session)"),
        (serde_json::json!("/w/not-written-yet.jsonl"), "has not saved a reply yet"),
    ] {
        let (out, err) = last_with_pi_entry(
            "pi unsaved",
            &serde_json::json!({ "transcript": transcript }),
            &["--pid", "4242"],
        );
        assert_eq!(out, "", "{transcript}: printed a reply");
        assert!(err.contains(says), "{transcript}: {err}");
    }
}

#[test]
fn a_pi_moved_before_its_first_reply_is_told_so() {
    let transcript = fixtures().join("pi.jsonl");
    let root = serde_json::json!({ "transcript": transcript, "tip": "0c0c0c0c", "leaf": null });
    let (out, err) = last_with_pi_entry("pi tree root", &root, &["--pid", "4242"]);
    assert_eq!(out, "");
    assert!(err.contains("stands before the first reply"), "{err}");
}

fn newest_pi_reply() -> (PathBuf, String) {
    let transcript = fixtures().join("pi.jsonl");
    let text = std::fs::read_to_string(&transcript).expect("fixture");
    let expected = omp::parse_messages(&text, 25)
        .into_iter()
        .find(|m| m.role == Role::Assistant)
        .expect("fixture has an assistant message")
        .text;
    (transcript, expected)
}

#[test]
fn omp_reads_pi_format_sessions() {
    let (transcript, expected) = newest_pi_reply();
    let out = bin()
        .args(["last", "--host", "omp", "--session"])
        .arg(&transcript)
        .arg("--print")
        .output()
        .expect("runs");
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), expected.trim_end());
}

#[cfg(unix)]
#[test]
fn omp_discovers_the_newest_session_for_the_agents_cwd() {
    let home = temp_dir("omp home");
    // Its own temp root, so home is not inside it (OMP would then file the cwd under `-tmp-…`).
    let temp = temp_dir("omp temp");
    let cwd = home.join("work/project");
    std::fs::create_dir_all(&cwd).expect("cwd");
    let sessions = home.join(".omp/agent/sessions");
    let bucket = sessions.join("-work-project");
    let other_bucket = sessions.join("-work-other");
    std::fs::create_dir_all(&bucket).expect("bucket");
    std::fs::create_dir_all(&other_bucket).expect("other bucket");
    let (transcript, expected) = newest_pi_reply();
    let mine = bucket.join("2026-08-28T10-00-00-000Z_01a00000-0000-7000-8000-000000000001.jsonl");
    std::fs::copy(&transcript, &mine).expect("copy");
    let newer_other =
        other_bucket.join("2026-08-29T10-00-00-000Z_01a00000-0000-7000-8000-000000000002.jsonl");
    std::fs::write(
        &newer_other,
        concat!(
            r#"{"type":"session","version":3,"id":"other","cwd":"/work/other"}"#,
            "\n",
            r#"{"type":"message","id":"m","parentId":null,"#,
            r#""message":{"role":"assistant","content":[{"type":"text","text":"ANOTHER FOLDER"}]}}"#,
            "\n",
        ),
    )
    .expect("write");
    let at = |seconds: u64| std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
    for (path, seconds) in [(&mine, 1_000_000), (&newer_other, 1_000_060)] {
        std::fs::File::options()
            .write(true)
            .open(path)
            .expect("open")
            .set_modified(at(seconds))
            .expect("mtime");
    }
    let mut command = bin();
    // Every marker that outranks `OMPCODE`, so the host is found the way OMP's shells set it.
    for marker in [
        "PLANNOTATOR_TUI_HOST",
        "CODEX_THREAD_ID",
        "COPILOT_CLI",
        "ANTIGRAVITY_AGENT",
        "ANTIGRAVITY_CONVERSATION_ID",
        "AI_AGENT",
        "PI_CODING_AGENT",
        "OPENCODE",
        "GEMINI_CLI",
    ] {
        command.env_remove(marker);
    }
    let out = command
        .env("HOME", &home)
        .env("TMPDIR", &temp)
        .env("OMPCODE", "1")
        .env("PLANNOTATOR_TUI_CWD", &cwd)
        .env_remove("PI_CODING_AGENT_SESSION_DIR")
        .env_remove("PI_CODING_AGENT_DIR")
        .args(["last", "--print"])
        .output()
        .expect("runs");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), expected.trim_end());
}

#[test]
fn a_session_path_without_a_host_is_sniffed() {
    let (transcript, expected) = newest_pi_reply();
    let out = bin()
        .env_remove("PLANNOTATOR_TUI_HOST")
        .args(["last", "--session"])
        .arg(&transcript)
        .arg("--print")
        .output()
        .expect("runs");
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim_end(),
        expected.trim_end(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// No session id from Herdr: the pane's cwd selects the session under `$HOME/.commandcode`.
#[cfg(unix)]
#[test]
fn command_code_reads_the_session_started_in_the_agents_cwd() {
    let home = temp_dir("cmd home");
    let projects = home.join(".commandcode/projects");
    std::fs::create_dir_all(&projects).expect("projects");
    let source = fixtures().join("commandcode/users-me-my-proj");
    let target = projects.join("users-me-my-proj");
    std::fs::create_dir_all(&target).expect("project");
    let name = "0198f0a1-7c2e-7b10-9a4d-3c5e8f1a2b3c.jsonl";
    std::fs::copy(source.join(name), target.join(name)).expect("copy");
    let out = bin()
        .env("HOME", &home)
        .env("PLANNOTATOR_TUI_CWD", "/Users/me/MyProj")
        .env_remove("PLANNOTATOR_TUI_HOST")
        .args(["last", "--host", "cmd", "--print"])
        .output()
        .expect("runs");
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim_end(),
        "# Done\n\nassistant text 2, longer than the viewport\nsecond block",
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let elsewhere = bin()
        .env("HOME", &home)
        .env("PLANNOTATOR_TUI_CWD", "/Users/me/other")
        .args(["last", "--host", "cmd", "--print"])
        .output()
        .expect("runs");
    assert!(elsewhere.status.success(), "exit 0 is the contract");
    assert_eq!(String::from_utf8_lossy(&elsewhere.stdout), "");
    assert!(String::from_utf8_lossy(&elsewhere.stderr).contains("no Command Code session"));
    std::fs::remove_dir_all(&home).expect("cleanup");
}

/// Herdr's conversation id reads its transcript directly; without one, the conversation the
/// prompt history ties to the pane's cwd is read.
#[test]
fn antigravity_reads_the_conversation_herdr_names_or_the_one_started_in_the_cwd() {
    let id = "4f1c9e2a-7b3d-4c8e-9a10-2b6d8e0f1a3c";
    let app = temp_dir("agy");
    let relative = format!("brain/{id}/.system_generated/logs/transcript_full.jsonl");
    let target = app.join(&relative);
    std::fs::create_dir_all(target.parent().expect("logs")).expect("logs dir");
    std::fs::copy(fixtures().join("antigravity").join(&relative), &target).expect("copy");
    let newest = "Done: both settings are applied in `retroarch.cfg`.";
    let by_id = bin()
        .env("ANTIGRAVITY_CLI_HOME", &app)
        .env("PLANNOTATOR_TUI_CWD", "/w/unrelated")
        .args(["last", "--host", "agy", "--session-id", id, "--print"])
        .output()
        .expect("runs");
    assert_eq!(
        String::from_utf8_lossy(&by_id.stdout).trim_end(),
        newest,
        "{}",
        String::from_utf8_lossy(&by_id.stderr)
    );
    let unvouched = bin()
        .env("ANTIGRAVITY_CLI_HOME", &app)
        .env("PLANNOTATOR_TUI_CWD", "/w/proj")
        .args(["last", "--host", "agy", "--print"])
        .output()
        .expect("runs");
    assert!(unvouched.status.success(), "exit 0 is the contract");
    assert_eq!(String::from_utf8_lossy(&unvouched.stdout), "");
    assert!(
        String::from_utf8_lossy(&unvouched.stderr).contains("no Antigravity conversation started in /w/proj")
    );
    std::fs::write(
        app.join("history.jsonl"),
        format!("{{\"display\":\"Apply it.\",\"timestamp\":1,\"workspace\":\"/w/proj\",\"conversationId\":\"{id}\"}}\n"),
    )
    .expect("history");
    let by_cwd = bin()
        .env("ANTIGRAVITY_CLI_HOME", &app)
        .env("PLANNOTATOR_TUI_CWD", "/w/proj")
        .args(["last", "--host", "agy", "--print"])
        .output()
        .expect("runs");
    assert_eq!(
        String::from_utf8_lossy(&by_cwd.stdout).trim_end(),
        newest,
        "{}",
        String::from_utf8_lossy(&by_cwd.stderr)
    );
    std::fs::remove_dir_all(&app).expect("cleanup");
}

/// Run from a shell `agy` started, its exported conversation id picks the transcript exactly,
/// with no host named and a newer conversation in the same folder.
#[test]
fn inside_an_agy_shell_the_exported_conversation_id_is_read() {
    let id = "4f1c9e2a-7b3d-4c8e-9a10-2b6d8e0f1a3c";
    let newer = "22222222-2222-4222-8222-222222222222";
    let app = temp_dir("agy shell");
    let relative = |id: &str| format!("brain/{id}/.system_generated/logs/transcript_full.jsonl");
    let target = app.join(relative(id));
    std::fs::create_dir_all(target.parent().expect("logs")).expect("logs dir");
    std::fs::copy(fixtures().join("antigravity").join(relative(id)), &target).expect("copy");
    let other = app.join(relative(newer));
    std::fs::create_dir_all(other.parent().expect("logs")).expect("logs dir");
    std::fs::write(&other, "{\"step_index\":1,\"type\":\"PLANNER_RESPONSE\",\"content\":\"NEWER\"}\n")
        .expect("newer");
    std::fs::write(
        app.join("history.jsonl"),
        format!(
            "{{\"workspace\":\"/w/proj\",\"conversationId\":\"{id}\"}}\n{{\"workspace\":\"/w/proj\",\"conversationId\":\"{newer}\"}}\n"
        ),
    )
    .expect("history");
    let run = |conversation: &str| {
        bin()
            .env_remove("PLANNOTATOR_TUI_HOST")
            .env_remove("CODEX_THREAD_ID")
            .env_remove("COPILOT_CLI")
            .env_remove("ANTIGRAVITY_CLI_HOME")
            .env("ANTIGRAVITY_APP_DATA_DIR", &app)
            .env("ANTIGRAVITY_AGENT", "1")
            .env("ANTIGRAVITY_CONVERSATION_ID", conversation)
            .env("PLANNOTATOR_TUI_CWD", "/w/proj")
            .args(["last", "--print"])
            .output()
            .expect("runs")
    };
    let exact = run(id);
    assert_eq!(
        String::from_utf8_lossy(&exact.stdout).trim_end(),
        "Done: both settings are applied in `retroarch.cfg`.",
        "{}",
        String::from_utf8_lossy(&exact.stderr)
    );
    let missing = run("33333333-3333-4333-8333-333333333333");
    assert_eq!(String::from_utf8_lossy(&missing.stdout), "", "an unknown id never falls back to the folder");
    assert!(String::from_utf8_lossy(&missing.stderr).contains("no Antigravity conversation 33333333"));
    std::fs::remove_dir_all(&app).expect("cleanup");
}

const GROK_ID: &str = "0a1b2c3d-0000-7000-8000-000000000001";

/// A Grok home with the fixture session, started in `/w/proj`, and `open` as the sessions
/// registered with a process.
fn grok_home(tag: &str, open: &[(&str, u32)]) -> PathBuf {
    let home = temp_dir(tag);
    let session = home.join("sessions/%2Fw%2Fproj").join(GROK_ID);
    std::fs::create_dir_all(&session).expect("session");
    for file in ["updates.jsonl", "summary.json"] {
        let fixture = fixtures().join("grok/home/sessions/%2Fw%2Fproj").join(GROK_ID).join(file);
        std::fs::copy(fixture, session.join(file)).expect("copy");
    }
    let open: Vec<_> =
        open.iter().map(|(id, pid)| serde_json::json!({ "session_id": id, "pid": pid })).collect();
    std::fs::write(home.join("active_sessions.json"), serde_json::json!(open).to_string()).expect("active");
    home
}

/// `last <args> --print` from a folder without sessions: what it printed, and its errors.
fn grok_last(home: &Path, args: &[&str], shell: Option<&str>) -> (String, String) {
    let mut command = bin();
    let markers = ["PLANNOTATOR_TUI_HOST", "CODEX_THREAD_ID", "COPILOT_CLI", "GROK_SESSION_ID"];
    for name in markers.into_iter().chain(["ANTIGRAVITY_AGENT", "ANTIGRAVITY_CONVERSATION_ID"]) {
        command.env_remove(name);
    }
    if let Some(id) = shell {
        command.env("GROK_SESSION_ID", id);
    }
    let output = command
        .env("GROK_HOME", home)
        .env("PLANNOTATOR_TUI_CWD", "/w/unrelated")
        .arg("last")
        .args(args)
        .arg("--print")
        .output()
        .expect("runs");
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim_end().to_owned();
    (text(&output.stdout), text(&output.stderr))
}

/// Grok by the id Herdr reports and from inside a shell of its own, a session with nothing
/// written yet included.
#[test]
fn grok_reads_the_session_named_by_id_or_by_its_shell() {
    let home = grok_home("grok", &[("not-written", 1)]);
    let newest = ("The background task finished.".to_owned(), String::new());
    assert_eq!(grok_last(&home, &["--host", "grok", "--session-id", GROK_ID], None), newest);
    assert_eq!(grok_last(&home, &[], Some(GROK_ID)), newest, "the shell's own variable says Grok");
    for (args, shell) in
        [(["--host", "grok", "--session-id", "not-written"].as_slice(), None), (&[], Some("not-written"))]
    {
        let (reply, error) = grok_last(&home, args, shell);
        assert_eq!(reply, "", "another session's reply is not offered");
        assert!(error.contains("not-written") && error.contains("does not exist yet"), "{error}");
    }
    let (reply, error) = grok_last(&home, &["--host", "grok", "--session-id", "mistyped"], None);
    assert_eq!(reply, "");
    assert!(error.contains("no Grok session mistyped"), "{error}");
    std::fs::remove_dir_all(&home).expect("cleanup");
}

/// Set in the stand-in process [`grok_reads_the_session_its_process_registered`] starts.
#[cfg(unix)]
const GROK_STAND_IN: &str = "PLANNOTATOR_TUI_TEST_GROK_STAND_IN";

/// Stands in for Grok when this test binary is started under its name; a no-op otherwise.
#[cfg(unix)]
#[test]
fn as_grok_waits_to_be_asked() {
    if std::env::var_os(GROK_STAND_IN).is_some() {
        std::thread::sleep(std::time::Duration::from_mins(1));
    }
}

/// The process named by a pane reads its own session while it is Grok. This test's process, which
/// a crashed Grok's pid was given to, does not.
#[cfg(unix)]
#[test]
fn grok_reads_the_session_its_process_registered() {
    let dir = temp_dir("grok program");
    let program = dir.join("grok");
    // A link, not a copy: a program just written can be "Text file busy" while another test forks.
    std::os::unix::fs::symlink(std::env::current_exe().expect("test binary"), &program).expect("link");
    let mut grok = Command::new(&program)
        .args(["--exact", "as_grok_waits_to_be_asked"])
        .env(GROK_STAND_IN, "1")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawns");
    let home = grok_home("grok pid", &[(GROK_ID, grok.id())]);
    let by_pid = grok_last(&home, &["--host", "grok", "--pid", &grok.id().to_string()], None);
    grok.kill().expect("kill");
    grok.wait().expect("wait");
    let reused = grok_home("grok reused pid", &[(GROK_ID, std::process::id())]);
    let (reply, error) = grok_last(&reused, &["--host", "grok"], None);
    for dir in [dir, home, reused] {
        std::fs::remove_dir_all(dir).expect("cleanup");
    }
    assert_eq!(by_pid, ("The background task finished.".to_owned(), String::new()));
    assert_eq!(reply, "", "a stale registration is nobody's session");
    assert!(error.contains("no Grok session with a reply for /w/unrelated"), "{error}");
}

#[test]
fn devin_reads_the_session_named_by_id_or_the_newest_one_in_the_cwd() {
    let dir = temp_dir("devin");
    std::fs::create_dir_all(dir.join("cli")).expect("cli");
    let db = rusqlite::Connection::open(dir.join("cli/sessions.db")).expect("db");
    db.execute_batch(
        r#"CREATE TABLE sessions (id TEXT PRIMARY KEY, working_directory TEXT NOT NULL, created_at INTEGER NOT NULL,
             last_activity_at INTEGER NOT NULL, main_chain_id INTEGER, hidden INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE message_nodes (row_id INTEGER PRIMARY KEY, session_id TEXT NOT NULL, node_id INTEGER NOT NULL,
             parent_node_id INTEGER, chat_message TEXT NOT NULL, metadata TEXT, UNIQUE(session_id, node_id));
         INSERT INTO sessions VALUES ('old-owl', '/w/proj', 1, 1, 1, 0), ('new-newt', '/w/proj', 2, 2, 1, 0),
             ('quiet-quail', '/w/proj', 3, 3, 1, 0);
         INSERT INTO message_nodes VALUES
             (1, 'old-owl', 1, NULL, '{"role":"assistant","content":"the older session"}', NULL),
             (2, 'new-newt', 1, NULL, '{"role":"assistant","content":"the newer session"}', NULL),
             (3, 'quiet-quail', 1, NULL, '{"role":"user","content":"q","metadata":{"is_user_input":true}}', NULL);"#,
    )
    .expect("rows");
    drop(db);
    let run = |args: &[&str]| {
        let output = bin()
            .env_remove("CHISEL_SESSION_DB")
            .env("DEVIN_SESSIONS_DIR", &dir)
            .env("PLANNOTATOR_TUI_CWD", "/w/proj")
            .args(["last", "--host", "devin"])
            .args(args)
            .arg("--print")
            .output()
            .expect("runs");
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim_end().to_owned();
        (text(&output.stdout), text(&output.stderr))
    };
    assert_eq!(run(&["--session-id", "old-owl"]), ("the older session".to_owned(), String::new()));
    assert_eq!(run(&[]), ("the newer session".to_owned(), String::new()));
    let (reply, error) = run(&["--session-id", "quiet-quail"]);
    assert_eq!(reply, "", "a session with no reply yet never shows another's");
    assert!(error.contains("no assistant messages yet"), "{error}");
    let (reply, error) = run(&["--session-id", "missing-moth"]);
    assert_eq!(reply, "");
    assert!(error.contains("no Devin session missing-moth"), "{error}");
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

#[test]
fn hermes_reads_the_session_named_by_id_from_hermes_home() {
    let home = std::env::temp_dir().join(format!("plannotator-tui-hermes-home-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).expect("home");
    let db = rusqlite::Connection::open(home.join("state.db")).expect("db");
    db.execute_batch(
        "CREATE TABLE sessions (id TEXT PRIMARY KEY, source TEXT NOT NULL, started_at REAL NOT NULL);
         CREATE TABLE messages (id INTEGER PRIMARY KEY AUTOINCREMENT, session_id TEXT NOT NULL, role TEXT NOT NULL,
             content TEXT, timestamp REAL NOT NULL, active INTEGER NOT NULL DEFAULT 1, compacted INTEGER NOT NULL DEFAULT 0);
         INSERT INTO sessions VALUES ('abc', 'cli', 1.0);
         INSERT INTO messages (session_id, role, content, timestamp) VALUES ('abc', 'user', 'hi', 1.0);
         INSERT INTO messages (session_id, role, content, timestamp) VALUES ('abc', 'assistant', 'older', 2.0);
         INSERT INTO messages (session_id, role, content, timestamp) VALUES ('abc', 'assistant', 'the newest reply', 3.0);",
    )
    .expect("rows");
    drop(db);
    let out = bin()
        .env("HERMES_HOME", &home)
        .args(["last", "--host", "hermes", "--session-id", "abc", "--print"])
        .output()
        .expect("runs");
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim_end(),
        "the newest reply",
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let missing =
        bin().env("HERMES_HOME", &home).args(["last", "--host", "hermes", "--print"]).output().expect("runs");
    assert!(missing.status.success(), "exit 0 is the contract");
    assert!(String::from_utf8_lossy(&missing.stderr).contains("needs a session id"));
    std::fs::remove_dir_all(&home).expect("cleanup");
}

#[test]
fn herdr_open_rejects_newest_by_name() {
    let out = bin().args(["herdr", "open", "--newest"]).output().expect("runs");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("only for `herdr last`"), "{stderr}");
    assert!(!stderr.contains("unknown flag"), "{stderr}");

    let out = bin().args(["herdr", "open", "--bogus"]).output().expect("runs");
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("unknown flag --bogus"));
}
