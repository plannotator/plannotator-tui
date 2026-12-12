//! Pi sessions: the active branch, what counts as a message, and finding a session by cwd.
//! Semantics match Plannotator's `apps/pi-extension/assistant-message.ts`.

#![allow(clippy::expect_used, clippy::indexing_slicing, reason = "tests assert by panicking")]

use std::path::Path;

use plannotator_tui_hosts::pi::{encoded_dir, find_transcript, parse_messages, parse_messages_at};
use plannotator_tui_hosts::{Host, Role, detect_host};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures")).join(name))
        .expect("fixture")
}

fn sessions() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/pi-sessions"))
}

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("plannotator-tui-pi-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

/// A writable copy of the session fixtures whose modification times rank in filename
/// order, one minute apart. A checkout leaves every fixture the same age in whatever
/// order git wrote them, which says nothing about which session was last used.
fn staged_sessions(name: &str) -> std::path::PathBuf {
    let root = temp(name);
    let mut copied = Vec::new();
    for entry in walk(sessions()) {
        let relative = entry.strip_prefix(sessions()).expect("under the fixtures");
        let target = root.join(relative);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).expect("bucket");
        }
        std::fs::copy(&entry, &target).expect("copy");
        copied.push(target);
    }
    copied.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    for (index, path) in copied.iter().enumerate() {
        touch(path, 1_000_000 + index as u64 * 60);
    }
    root
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).expect("fixtures").flatten() {
        let path = entry.path();
        if path.is_dir() { out.extend(walk(&path)) } else { out.push(path) }
    }
    out
}

/// Set `path`'s modification time to `seconds` after the Unix epoch.
fn touch(path: &Path, seconds: u64) {
    let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
    std::fs::File::options().write(true).open(path).expect("open").set_modified(time).expect("mtime");
}

#[test]
fn the_newest_assistant_message_comes_first_and_the_later_rewind_branch_wins() {
    let messages = parse_messages(&fixture("pi.jsonl"), 25);
    let assistant: Vec<&str> =
        messages.iter().filter(|m| m.role == Role::Assistant).map(|m| m.text.as_str()).collect();
    assert_eq!(
        assistant,
        vec!["assistant text 3", "assistant text 1"],
        "the abandoned branch is not on the chain"
    );
    assert_eq!(messages[0].id, "0c0c0c0c");
    assert_eq!(messages[0].at.as_deref(), Some("2026-08-28T17:27:20.000Z"));
}

#[test]
fn a_tree_move_with_nothing_written_since_selects_the_leafs_branch() {
    let jsonl = fixture("pi.jsonl");
    let assistant = |tip: &str, leaf: Option<&str>| -> Vec<String> {
        parse_messages_at(&jsonl, 25, tip, leaf)
            .into_iter()
            .filter(|message| message.role == Role::Assistant)
            .map(|message| message.text)
            .collect()
    };
    assert_eq!(
        assistant("0c0c0c0c", Some("dbcc01c1")),
        ["assistant text 2 (abandoned)", "assistant text 1"],
        "moved to the other branch: its reply, though the newest entry is on the first",
    );
    assert_eq!(
        assistant("0c0c0c0c", Some("fee500e9")),
        ["assistant text 1"],
        "moved back along the same branch: the reply it stands on",
    );
    assert_eq!(
        assistant("0c0c0c0c", Some("0c0c0c0c")),
        ["assistant text 3", "assistant text 1"],
        "no move: the same as the newest entry",
    );
}

#[test]
fn once_pi_appends_after_the_entry_was_written_the_newest_entry_wins() {
    let mut jsonl = fixture("pi.jsonl");
    jsonl.push('\n');
    jsonl.push_str(
        r#"{"type":"message","id":"beadfeed","parentId":"dbcc01c1","timestamp":"2026-08-28T17:28:00.000Z","message":{"role":"assistant","content":[{"type":"text","text":"assistant text appended on abandoned branch"}]}}"#,
    );
    // The entry was last written at `0c0c0c0c`; pi has since gone to the other branch and
    // replied there, which moved its leaf to the reply.
    let messages = parse_messages_at(&jsonl, 25, "0c0c0c0c", Some("0c0c0c0c"));
    assert_eq!(
        messages.first().map(|message| message.text.as_str()),
        Some("assistant text appended on abandoned branch"),
    );
    assert_eq!(messages, parse_messages(&jsonl, 25), "the same as without a registry entry");
}

#[test]
fn an_empty_missing_dangling_or_cyclic_leaf_yields_nothing() {
    let root = r#"{"type":"message","id":"root","parentId":null,"message":{"role":"assistant","content":[{"type":"text","text":"root reply"}]}}"#;
    assert_eq!(
        parse_messages_at(root, 1, "root", None),
        Vec::<plannotator_tui_hosts::Message>::new(),
        "None is pi before its first entry: an empty branch",
    );
    assert_eq!(
        parse_messages_at(root, 1, "root", Some("missing")),
        Vec::<plannotator_tui_hosts::Message>::new(),
        "an unknown leaf does not fall back to the root",
    );
    let mut dangling = fixture("pi-dangling.jsonl");
    dangling.push('\n');
    dangling.push_str(r#"{"type":"label","id":"1abe1abe","parentId":"0c0c0c0c","targetId":"0c0c0c0c"}"#);
    assert_eq!(
        parse_messages_at(&dangling, 25, "1abe1abe", Some("deadbeef")),
        Vec::<plannotator_tui_hosts::Message>::new(),
        "a leaf with a missing parent fails closed",
    );
    assert_eq!(
        parse_messages_at(root, 1, "root", Some("root")).first().map(|message| message.text.as_str()),
        Some("root reply"),
        "a root leaf with no parent is a valid branch",
    );

    let cycle = format!(
        "{}\n{}",
        r#"{"type":"message","id":"a","parentId":"b","message":{"role":"assistant","content":[{"type":"text","text":"a"}]}}"#,
        r#"{"type":"message","id":"b","parentId":"a","message":{"role":"assistant","content":[{"type":"text","text":"b"}]}}"#,
    );
    assert_eq!(
        parse_messages_at(&cycle, 1, "b", Some("a")),
        Vec::<plannotator_tui_hosts::Message>::new(),
        "a cycle fails closed instead of returning partial messages",
    );
}

#[test]
fn tool_calls_tool_results_and_thinking_are_not_messages() {
    let messages = parse_messages(&fixture("pi.jsonl"), 25);
    assert!(messages.iter().all(|m| !m.text.contains("tool result") && !m.text.contains("thinking")));
    let humans: Vec<&str> =
        messages.iter().filter(|m| m.role == Role::Human).map(|m| m.text.as_str()).collect();
    assert_eq!(humans, vec!["user prompt 3", "user prompt 1"]);
}

#[test]
fn an_unreconstructable_chain_yields_nothing_rather_than_the_wrong_messages() {
    assert_eq!(parse_messages(&fixture("pi-dangling.jsonl"), 25), [] as [plannotator_tui_hosts::Message; 0]);
}

#[test]
fn n_caps_the_replies_and_numeric_timestamps_become_iso() {
    let messages = parse_messages(&fixture("pi.jsonl"), 2);
    assert_eq!(messages.iter().filter(|m| m.role == Role::Assistant).count(), 2);
    let last = messages.last().map(|m| (m.role, m.text.as_str()));
    assert_eq!(last, Some((Role::Human, "user prompt 1")), "only the prompt the 2nd reply answers is older");
    let line = r#"{"type":"message","id":"a1","parentId":null,"timestamp":1787938040000,"message":{"role":"assistant","content":[{"type":"text","text":"x"}]}}"#;
    assert_eq!(parse_messages(line, 1)[0].at.as_deref(), Some("2026-08-28T17:27:20.000Z"));
    let string_content = r#"{"type":"message","id":"a2","parentId":null,"timestamp":"t","message":{"role":"assistant","content":"plain string"}}"#;
    assert!(parse_messages(string_content, 1).is_empty(), "string content is not an array; skipped");
}

#[test]
fn the_encoded_dir_matches_pis_session_manager() {
    assert_eq!(
        encoded_dir(Path::new("/Users/ramos/oss/plannotator-tui")),
        "--Users-ramos-oss-plannotator-tui--"
    );
    assert_eq!(
        encoded_dir(Path::new(r"C:\work\x")),
        "--C--work-x--",
        "colon and backslash each become a dash"
    );
}

#[test]
fn the_newest_session_for_the_cwd_wins_over_a_newer_one_elsewhere_and_over_empty_ones() {
    let root = staged_sessions("cwd");
    let found = find_transcript(&root, Path::new("/work/project")).expect("found");
    assert!(
        found.ends_with(
            "--work-project--/2026-08-28T10-00-00-000Z_01a00000-0000-7000-8000-000000000001.jsonl"
        ),
        "{found:?}"
    );
    std::fs::remove_dir_all(&root).expect("cleanup");
}

/// A resumed session is written to; a session created after it and left alone is not. Pi
/// names a file once, at creation, so only the modification time says which one the pane
/// is actually in.
#[test]
fn a_session_written_to_more_recently_wins_over_one_with_a_newer_name() {
    let root = temp("mtime");
    let bucket = root.join(encoded_dir(Path::new("/work/project")));
    std::fs::create_dir_all(&bucket).expect("bucket");
    let session = |id: &str, text: &str| {
        format!(
            concat!(
                r#"{{"type":"session","version":3,"id":"{0}","cwd":"/work/project"}}"#,
                "\n",
                r#"{{"type":"message","id":"m-{0}","parentId":null,"timestamp":"2026-08-28T10:00:00.000Z","#,
                r#""message":{{"role":"assistant","content":[{{"type":"text","text":"{1}"}}]}}}}"#,
                "\n",
            ),
            id, text
        )
    };
    let resumed = bucket.join("2026-08-28T10-00-00-000Z_01a00000-0000-7000-8000-00000000000a.jsonl");
    let idle = bucket.join("2026-08-29T10-00-00-000Z_01a00000-0000-7000-8000-00000000000b.jsonl");
    std::fs::write(&resumed, session("a", "resumed")).expect("write");
    std::fs::write(&idle, session("b", "idle")).expect("write");
    touch(&idle, 1_000_000);
    touch(&resumed, 1_000_060);

    let found = find_transcript(&root, Path::new("/work/project")).expect("found");

    assert_eq!(found, resumed, "the last-written session is the one the pane is in");
    let text = std::fs::read_to_string(&found).expect("session");
    assert_eq!(parse_messages(&text, 1).first().map(|m| m.text.as_str()), Some("resumed"));
    std::fs::remove_dir_all(&root).expect("cleanup");
}

#[test]
fn a_legacy_flat_file_counts_for_its_cwd_when_the_encoded_dir_has_nothing() {
    let root = temp("flat");
    let flat = sessions().join("2026-08-27T09-00-00-000Z_01a00000-0000-7000-8000-000000000003.jsonl");
    std::fs::copy(&flat, root.join(flat.file_name().expect("name"))).expect("copy");
    let found = find_transcript(&root, Path::new("/work/project")).expect("found");
    assert!(found.to_string_lossy().ends_with("000000000003.jsonl"));
    std::fs::remove_dir_all(&root).expect("cleanup");
}

#[test]
fn an_unknown_cwd_falls_back_to_the_newest_session_anywhere() {
    let root = staged_sessions("anywhere");
    let found = find_transcript(&root, Path::new("/nowhere")).expect("found");
    assert!(
        found.ends_with("--work-other--/2026-08-28T11-00-00-000Z_01a00000-0000-7000-8000-000000000004.jsonl"),
        "{found:?}"
    );
    std::fs::remove_dir_all(&root).expect("cleanup");
}

#[test]
fn pi_markers_select_the_pi_host_after_codex() {
    let env = |vars: &'static [(&'static str, &'static str)]| {
        move |k: &str| vars.iter().find(|(name, _)| *name == k).map(|(_, v)| (*v).to_owned())
    };
    assert_eq!(detect_host(env(&[("PI_CODING_AGENT", "true")])).expect("host"), Host::Pi);
    assert_eq!(detect_host(env(&[("AI_AGENT", "pi")])).expect("host"), Host::Pi);
    assert_eq!(detect_host(env(&[("PLANNOTATOR_TUI_HOST", "pi")])).expect("host"), Host::Pi);
    assert_eq!(
        detect_host(env(&[("CODEX_THREAD_ID", "t"), ("PI_CODING_AGENT", "true")])).expect("host"),
        Host::Codex
    );
    assert_eq!(Host::Pi.label(), "pi");
}
