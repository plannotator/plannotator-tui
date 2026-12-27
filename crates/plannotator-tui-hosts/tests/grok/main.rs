//! Grok Build: `updates.jsonl` (1.x), `session.sqlite` (2.x), and which session is the agent's.

#![allow(clippy::expect_used, reason = "tests assert by panicking")]

mod store;
mod updates;

use std::path::{Path, PathBuf};

use plannotator_tui_hosts::{HostError, Match, Message, grok, pair_prompts};
use store::{Session, Step, Turn};

const OLD: &str = "0a1b2c3d-0000-7000-8000-000000000001";
const ONE: &str = "0a1b2c3d-0000-4000-8000-000000000011";
const TWO: &str = "0a1b2c3d-0000-4000-8000-000000000022";

fn fixture_home() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/grok/home")
}

fn temp_home(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("grok {tag} ü-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp home");
    dir
}

/// Each reply with its prompt, newest first.
fn replies(messages: Vec<Message>) -> Vec<(String, Option<String>)> {
    pair_prompts(messages).into_iter().map(|reply| (reply.message.text, reply.prompt)).collect()
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, Option<String>)> {
    expected.iter().map(|(reply, prompt)| ((*reply).to_owned(), Some((*prompt).to_owned()))).collect()
}

fn register(home: &Path, entries: &[(&str, u32)]) {
    let entries: Vec<_> = entries
        .iter()
        .map(|(id, pid)| serde_json::json!({ "session_id": id, "pid": pid, "cwd": "/w/proj" }))
        .collect();
    std::fs::write(home.join("active_sessions.json"), serde_json::json!(entries).to_string())
        .expect("active");
}

fn write_updates(home: &Path, folder: &str, id: &str, summary: &serde_json::Value, reply: &str, secs: u64) {
    let dir = home.join("sessions").join(folder).join(id);
    std::fs::create_dir_all(&dir).expect("session dir");
    std::fs::write(dir.join("summary.json"), summary.to_string()).expect("summary");
    let line = |kind: &str, text: &str| {
        serde_json::json!({
            "timestamp": secs, "method": "session/update",
            "params": { "sessionId": id, "update": {
                "sessionUpdate": kind, "content": { "type": "text", "text": text }, "_meta": { "promptIndex": 0 }
            }}
        })
        .to_string()
    };
    let text = [line("user_message_chunk", "old question"), line("agent_message_chunk", reply)].join("\n");
    std::fs::write(dir.join("updates.jsonl"), text).expect("updates");
}

#[test]
fn a_session_id_names_its_transcript_in_either_generation() {
    let home = temp_home("by id");
    let one = Session::new(ONE, "/w/proj").turn(Turn::asked("q").step(Step::Reply("a"))).write(&home);
    write_updates(&home, "%2Fw%2Fproj", OLD, &serde_json::json!({}), "old", 1);
    let find = |id| grok::find_session_by_id(&home, id).expect("lookup");
    assert_eq!(find(ONE), Some(one.clone()));
    assert_eq!(find(OLD), Some(home.join("sessions/%2Fw%2Fproj").join(OLD).join("updates.jsonl")));
    assert_eq!(find(TWO), None, "another session never stands in for a missing one");
    assert_eq!(grok::session_of(&one).as_deref(), Some(ONE));
    std::fs::remove_dir_all(home).expect("cleanup");
}

#[test]
fn an_imported_session_is_read_from_the_store_unless_grok_1_went_on_with_it() {
    let home = temp_home("imported");
    let store = Session::new(ONE, "/w/proj")
        .updated(5_000_000)
        .turn(Turn::asked("q").step(Step::Reply("continued in 2")))
        .write(&home);
    // The old file is newer on disk (a copied home), but its last line is older.
    write_updates(&home, "%2Fw%2Fproj", ONE, &serde_json::json!({}), "stale", 4_000);
    assert_eq!(grok::find_session_by_id(&home, ONE).expect("lookup"), Some(store.clone()));
    assert_eq!(
        grok::find_session(&home, Path::new("/w/proj"), &[], 7, |_| true).expect("found"),
        (store, Match::Cwd),
        "a guess reads the same file"
    );
    write_updates(&home, "%2Fw%2Fproj", ONE, &serde_json::json!({}), "continued in 1", 6_000);
    let updates = home.join("sessions/%2Fw%2Fproj").join(ONE).join("updates.jsonl");
    assert_eq!(grok::find_session_by_id(&home, ONE).expect("lookup"), Some(updates));
    std::fs::remove_dir_all(home).expect("cleanup");
}

#[test]
fn a_registered_process_reads_its_own_session_and_not_a_newer_one_in_the_folder() {
    let home = temp_home("registered");
    let cwd = Path::new("/w/proj");
    let turn = || Turn::asked("q").step(Step::Reply("a"));
    let one = Session::new(ONE, "/w/proj").updated(1).turn(turn()).write(&home);
    let two = Session::new(TWO, "/w/proj").updated(2).turn(turn()).write(&home);
    register(&home, &[(ONE, 100), (TWO, 200)]);
    let find =
        |table: &[(u32, u32)], pid| grok::find_session(&home, cwd, table, pid, |_| true).expect("found");
    assert_eq!(find(&[], 100), (one.clone(), Match::Session));
    assert_eq!(find(&[(120, 110), (110, 100)], 120), (one, Match::Session), "a shell of that agent");
    assert_eq!(find(&[], 300), (two.clone(), Match::Cwd), "an unknown process gets a guess");

    // After `/new` the process is listed with both sessions: nothing says which one it shows.
    register(&home, &[(ONE, 100), (TWO, 100)]);
    assert_eq!(find(&[], 100), (two, Match::Cwd), "a guess, and marked as one");
    std::fs::remove_dir_all(home).expect("cleanup");
}

/// A crash leaves the registration; the pid then belongs to some other program.
#[test]
fn a_registration_counts_only_while_its_process_is_grok() {
    let home = temp_home("reused pid");
    let turn = || Turn::asked("q").step(Step::Reply("a"));
    let one = Session::new(ONE, "/w/elsewhere").turn(turn()).write(&home);
    let two = Session::new(TWO, "/w/proj").turn(turn()).write(&home);
    register(&home, &[(ONE, 100), (OLD, 110)]);
    let table = [(120, 110), (110, 100)];
    let find = |cwd: &str, grok: &[u32]| {
        grok::find_session(&home, Path::new(cwd), &table, 120, |pid| grok.contains(&pid))
    };
    assert_eq!(find("/w/proj", &[]).expect("found"), (two, Match::Cwd), "the folder's own session");
    assert!(find("/w/none", &[]).is_err(), "never the stale registration's session");
    assert_eq!(find("/w/proj", &[100]).expect("found"), (one, Match::Session), "the walk goes on past 110");
    std::fs::remove_dir_all(home).expect("cleanup");
}

#[test]
fn an_open_session_is_found_by_id_before_it_has_written_anything() {
    let home = temp_home("open");
    register(&home, &[(ONE, 100), ("bad\u{1b}[31m", 100)]);
    let find = |id| grok::find_session_by_id(&home, id).expect("lookup");
    assert_eq!(find(ONE), Some(home.join("sessions").join(ONE).join("updates.jsonl")));
    std::fs::create_dir_all(home.join("agent-host/sessions")).expect("grok 2");
    assert_eq!(find(ONE), Some(home.join("agent-host/sessions").join(ONE).join("session.sqlite")));
    assert_eq!(find(TWO), None, "not open and not written: a mistyped id");
    assert_eq!(find("bad\u{1b}[31m"), None, "an id that would reach the terminal as an escape");
    std::fs::remove_dir_all(home).expect("cleanup");
}

#[test]
fn grok_is_known_by_the_names_of_its_program_and_files() {
    for name in ["grok", "grok-build", "grok-linux-x86_64", "agent-host-2.0.25-macos-aarch64"] {
        assert!(grok::is_program(name), "{name}");
    }
    for name in ["agent", "agent-host", "agent-host-tools", "gork", "grok-exporter", "zsh", ""] {
        assert!(!grok::is_program(name), "{name}");
    }
}

#[test]
fn a_registered_session_with_nothing_written_is_still_that_session() {
    let home = temp_home("unwritten");
    Session::new(TWO, "/w/proj").turn(Turn::asked("q").step(Step::Reply("other"))).write(&home);
    register(&home, &[(ONE, 100)]);
    let (path, rung) = grok::find_session(&home, Path::new("/w/proj"), &[], 100, |_| true).expect("found");
    assert_eq!((grok::session_of(&path).as_deref(), rung), (Some(ONE), Match::Session));
    assert!(!path.exists(), "no reply of the other session is offered: {}", path.display());
    std::fs::remove_dir_all(home).expect("cleanup");
}

#[test]
fn a_guess_is_the_newest_session_of_the_folder_with_a_reply_and_never_a_subagent() {
    let home = temp_home("guess");
    let turn = || Turn::asked("q").step(Step::Reply("a"));
    let id = |n: u32| format!("0a1b2c3d-0000-4000-8000-{n:012}");
    let wanted = Session::new(&id(1), "/w/proj").updated(10).turn(turn()).write(&home);
    Session::new(&id(2), "/w/proj").updated(20).turn(Turn::asked("no reply yet")).write(&home);
    Session::new(&id(3), "/w/proj").updated(30).turn(turn()).archived().write(&home);
    Session::new(&id(4), "/w/other").updated(40).turn(turn()).write(&home);
    Session::new(&id(5), "/w/proj").updated(50).turn(turn().id("subagent-task-call_9")).write(&home);
    Session::new(&id(6), "/w/proj").updated(60).turn(turn()).write(&home);
    let find = |cwd: &str| grok::find_session(&home, Path::new(cwd), &[], 1, |_| true);
    assert_eq!(
        find("/w/proj").expect("found").0.parent().and_then(Path::file_name).expect("id"),
        id(6).as_str()
    );
    store::mark_subagent(&home, &id(6));
    assert_eq!(find("/w/proj").expect("found"), (wanted, Match::Cwd));
    let missing = find("/w/none").expect_err("no session there").to_string();
    assert!(missing.contains("/w/none") && missing.contains("agent-host"), "{missing}");
    std::fs::remove_dir_all(home).expect("cleanup");
}

#[test]
fn a_grok_1_guess_skips_subagents_and_reads_the_folder_of_a_long_path() {
    let home = temp_home("guess 1");
    let summary = |kind: &str| serde_json::json!({ "session_kind": kind });
    write_updates(&home, "%2Fw%2Fproj", ONE, &summary("subagent"), "CHILD", 2);
    write_updates(&home, "%2Fw%2Fproj", TWO, &summary("headless"), "MINE", 1);
    write_updates(&home, "long-0123456789abcdef", OLD, &serde_json::json!({}), "LONG", 1);
    std::fs::write(home.join("sessions/long-0123456789abcdef/.cwd"), "/w/long\n").expect("cwd");
    for (cwd, reply) in [("/w/proj", "MINE"), ("/w/long/", "LONG")] {
        let (path, rung) = grok::find_session(&home, Path::new(cwd), &[], 1, |_| true).expect("found");
        assert_eq!(rung, Match::Cwd);
        assert_eq!(replies(grok::messages(&path, 1).expect("read")), pairs(&[(reply, "old question")]));
    }
    std::fs::remove_dir_all(home).expect("cleanup");
}

#[test]
fn an_id_that_is_a_path_is_refused() {
    for id in ["", "..", "a/b", "a\\b"] {
        let result = grok::find_session_by_id(Path::new("nowhere"), id);
        assert!(matches!(result, Err(HostError::InvalidSessionId(_))), "{id:?}");
    }
}
