//! Devin CLI: `sessions.db`. The rows are invented; what they should read as is what
//! devin 3000.18.13 shows for the same shapes.

#![allow(clippy::expect_used, reason = "tests assert by panicking")]

use std::path::{Path, PathBuf};

use plannotator_tui_hosts::{HostError, Message, devin, pair_prompts};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

/// The tables as devin 3000.18.13 creates them, without its search index.
const SCHEMA: &str = "
CREATE TABLE sessions (
  id TEXT PRIMARY KEY, working_directory TEXT NOT NULL, backend_type TEXT NOT NULL, model TEXT NOT NULL,
  agent_mode TEXT NOT NULL, created_at INTEGER NOT NULL, last_activity_at INTEGER NOT NULL, title TEXT,
  main_chain_id INTEGER, shell_last_seen_index INTEGER DEFAULT 0, cogs_json TEXT, workspace_dirs TEXT,
  hidden INTEGER NOT NULL DEFAULT 0, metadata TEXT);
CREATE TABLE message_nodes (
  row_id INTEGER PRIMARY KEY AUTOINCREMENT, session_id TEXT NOT NULL, node_id INTEGER NOT NULL,
  parent_node_id INTEGER, chat_message TEXT NOT NULL, created_at INTEGER NOT NULL, metadata TEXT,
  FOREIGN KEY (session_id) REFERENCES sessions(id), UNIQUE(session_id, node_id));";

const AT: &str = "2026-12-27T10:00:00.000000Z";

struct Store {
    dir: PathBuf,
    db: PathBuf,
    connection: Connection,
}

impl Store {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("devin {tag} ü-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let db = dir.join("sessions.db");
        let connection = Connection::open(&db).expect("database");
        connection.execute_batch(&format!("PRAGMA journal_mode = WAL; {SCHEMA}")).expect("schema");
        Self { dir, db, connection }
    }

    fn session(&self, id: &str, cwd: &str, head: Option<i64>, activity: i64) -> &Self {
        self.connection
            .execute(
                "INSERT INTO sessions (id, working_directory, backend_type, model, agent_mode, created_at,
                 last_activity_at, main_chain_id) VALUES (?1, ?2, 'b', 'm', 'normal', 1, ?3, ?4)",
                params![id, cwd, activity, head],
            )
            .expect("session");
        self
    }

    fn node(&self, session: &str, node: i64, parent: Option<i64>, message: &Value) -> &Self {
        self.node_with(session, node, parent, message, None)
    }

    fn node_with(
        &self,
        session: &str,
        node: i64,
        parent: Option<i64>,
        message: &Value,
        summarized: Option<i64>,
    ) -> &Self {
        let metadata =
            summarized.map(|from| json!({ "summarized_from": from, "extensions": {} }).to_string());
        self.connection
            .execute(
                "INSERT INTO message_nodes (session_id, node_id, parent_node_id, chat_message, created_at, metadata)
                 VALUES (?1, ?2, ?3, ?4, 1, ?5)",
                params![session, node, parent, message.to_string(), metadata],
            )
            .expect("node");
        self
    }

    /// A prompt and its reply, as the whole conversation.
    fn exchange(&self, session: &str, cwd: &str, activity: i64) -> &Self {
        self.session(session, cwd, Some(2), activity).node(session, 1, None, &prompt("p", "question")).node(
            session,
            2,
            Some(1),
            &reply("r", session),
        )
    }

    fn lock(&self, session: &str, pid: u32) -> &Self {
        let locks = self.dir.join("session_locks");
        std::fs::create_dir_all(&locks).expect("locks");
        std::fs::write(locks.join(format!("{session}.lock")), format!("{pid}\n")).expect("lock");
        self
    }

    fn read(&self, session: &str, n: usize) -> Vec<(String, Option<String>)> {
        replies(devin::messages_for_session(&self.db, session, n).expect("read"))
    }

    fn find(&self, cwd: &str, pid: u32) -> Result<String, HostError> {
        devin::find_session(&self.db, Path::new(cwd), &[(12, 11), (11, 10)], pid)
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn message(id: &str, role: &str, content: &str) -> Value {
    json!({ "message_id": id, "role": role, "content": content, "metadata": { "created_at": AT } })
}

fn reply(id: &str, content: &str) -> Value {
    message(id, "assistant", content)
}

fn prompt(id: &str, content: &str) -> Value {
    let metadata = json!({ "created_at": AT, "is_user_input": true });
    json!({ "message_id": id, "role": "user", "content": content, "metadata": metadata })
}

fn replies(messages: Vec<Message>) -> Vec<(String, Option<String>)> {
    pair_prompts(messages).into_iter().map(|reply| (reply.message.text, reply.prompt)).collect()
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, Option<String>)> {
    expected.iter().map(|(reply, prompt)| ((*reply).to_owned(), Some((*prompt).to_owned()))).collect()
}

#[test]
fn replies_come_with_their_prompts_and_without_thinking_tools_or_added_context() {
    let store = Store::new("plain");
    let thought = json!({
        "message_id": "m3", "role": "assistant", "content": "let me look",
        "thinking": { "thinking": "THOUGHT", "signature": "s" },
        "tool_calls": [{ "id": "c1", "name": "exec", "arguments": { "command": "ls" } }],
    });
    let call = json!({
        "message_id": "m5", "role": "assistant", "content": "",
        "tool_calls": [{ "id": "c2", "name": "exec", "arguments": {} }],
    });
    store
        .session("plain-otter", "/w/proj", Some(8), 1)
        .node("plain-otter", 0, None, &message("m0", "system", "SYSTEM"))
        .node("plain-otter", 1, Some(0), &prompt("m1", "first question"))
        .node("plain-otter", 2, Some(1), &message("m2", "user", "ADDED BY DEVIN"))
        .node("plain-otter", 3, Some(2), &thought)
        .node("plain-otter", 4, Some(3), &message("m4", "tool", "TOOL OUTPUT"))
        .node("plain-otter", 5, Some(4), &call)
        .node("plain-otter", 6, Some(5), &reply("m6", "first answer"))
        .node("plain-otter", 7, Some(6), &prompt("m7", "second question"))
        .node("plain-otter", 8, Some(7), &reply("m8", "second answer\n\n- **bold**"));
    let messages = devin::messages_for_session(&store.db, "plain-otter", 25).expect("read");
    let newest = messages.first().expect("a message");
    assert_eq!((newest.id.as_str(), newest.at.as_deref()), ("m8", Some(AT)));
    let expected = pairs(&[
        ("second answer\n\n- **bold**", "second question"),
        ("first answer", "first question"),
        ("let me look", "first question"),
    ]);
    assert_eq!(replies(messages), expected);
    assert_eq!(store.read("plain-otter", 2), expected.get(..2).expect("two"), "the oldest keeps its prompt");
}

#[test]
fn a_rewound_branch_and_a_subagent_are_not_part_of_the_conversation() {
    let store = Store::new("branch");
    store
        .session("forked-heron", "/w/proj", Some(4), 1)
        .node("forked-heron", 1, None, &prompt("m1", "question"))
        .node("forked-heron", 2, Some(1), &reply("m2", "answer"))
        .node("forked-heron", 3, Some(2), &prompt("m3", "kept question"))
        .node("forked-heron", 4, Some(3), &reply("m4", "kept answer"))
        .node("forked-heron", 5, Some(2), &prompt("m5", "REWOUND"))
        .node("forked-heron", 6, Some(5), &reply("m6", "REWOUND"))
        .node("forked-heron", 7, None, &prompt("m7", "SUBAGENT"))
        .node("forked-heron", 8, Some(7), &reply("m8", "SUBAGENT"));
    assert_eq!(
        store.read("forked-heron", 25),
        pairs(&[("kept answer", "kept question"), ("answer", "question")])
    );
}

#[test]
fn a_compacted_session_keeps_its_older_replies_once_and_hides_the_summary() {
    let store = Store::new("compacted");
    store
        .session("packed-lynx", "/w/proj", Some(8), 1)
        .node("packed-lynx", 1, None, &prompt("m1", "one"))
        .node("packed-lynx", 2, Some(1), &reply("m2", "reply one"))
        .node("packed-lynx", 3, Some(2), &prompt("m3", "two"))
        .node("packed-lynx", 4, Some(3), &reply("m4", "reply two"))
        .node("packed-lynx", 5, None, &message("m5", "system", "SYSTEM"))
        .node_with("packed-lynx", 6, Some(5), &reply("m6", "SUMMARY"), Some(4))
        // The new chain starts with a copy of the last reply.
        .node("packed-lynx", 7, Some(6), &reply("m4", "reply two"))
        .node("packed-lynx", 8, Some(7), &reply("m8", "reply three"));
    assert_eq!(
        store.read("packed-lynx", 25),
        pairs(&[("reply three", "two"), ("reply two", "two"), ("reply one", "one")])
    );
}

#[test]
fn a_prompt_copied_by_a_compaction_without_its_reply_still_goes_with_that_reply() {
    let store = Store::new("copied prompt");
    store
        .session("split-swan", "/w/proj", Some(7), 1)
        .node("split-swan", 1, None, &prompt("m1", "one"))
        .node("split-swan", 2, Some(1), &reply("m2", "reply one"))
        .node("split-swan", 3, Some(2), &prompt("m3", "two"))
        .node("split-swan", 4, Some(3), &reply("m4", "reply two"))
        .node_with("split-swan", 5, None, &message("m5", "system", "SUMMARY"), Some(4))
        .node("split-swan", 6, Some(5), &prompt("m3", "two"))
        .node("split-swan", 7, Some(6), &reply("m7", "reply two, continued"));
    let expected = pairs(&[("reply two, continued", "two"), ("reply two", "two"), ("reply one", "one")]);
    assert_eq!(store.read("split-swan", 25), expected);
    assert_eq!(store.read("split-swan", 2), expected.get(..2).expect("two"));
}

#[test]
fn a_session_without_a_reply_reads_as_such_and_an_unknown_one_is_an_error() {
    let store = Store::new("empty");
    store.session("new-newt", "/w/proj", None, 1);
    store.session("waiting-toad", "/w/proj", Some(1), 2).node(
        "waiting-toad",
        1,
        None,
        &prompt("m1", "question"),
    );
    assert!(store.read("new-newt", 5).is_empty(), "nothing sent yet");
    assert!(store.read("waiting-toad", 5).is_empty(), "no reply yet");
    let error =
        devin::messages_for_session(&store.db, "missing-moth", 5).expect_err("no such session").to_string();
    assert!(error.contains("missing-moth") && error.contains("sessions.db"), "{error}");
    let error = store.find("/w/proj", 99).expect_err("no reply in the folder").to_string();
    assert!(error.contains("/w/proj") && error.contains("sessions.db"), "{error}");
    assert!(
        matches!(devin::messages_for_session(&store.db, "../x", 5), Err(HostError::InvalidSessionId(_))),
        "an id is not a path"
    );
}

#[test]
fn a_guess_is_the_newest_visible_session_of_the_folder_with_a_reply() {
    let store = Store::new("guess");
    store
        .exchange("old-owl", "/w/proj", 10)
        .exchange("new-newt", "/w/proj/", 20)
        .exchange("other-ox", "/w/other", 40);
    store.session("waiting-toad", "/w/proj", None, 50).exchange("hidden-mole", "/w/proj", 60);
    store.connection.execute("UPDATE sessions SET hidden = 1 WHERE id = 'hidden-mole'", []).expect("hide");
    assert_eq!(store.find("/w/proj", 99).expect("found"), "new-newt");
    assert_eq!(store.read("old-owl", 5), pairs(&[("old-owl", "question")]), "the id reads its own session");
}

#[test]
fn of_two_sessions_in_a_folder_the_one_this_process_opened_comes_first() {
    let store = Store::new("lock");
    store
        .exchange("mine-mink", "/w/proj", 10)
        .exchange("new-newt", "/w/proj", 20)
        .exchange("far-fox", "/w/x", 30);
    store.lock("mine-mink", 10).lock("new-newt", 500).lock("far-fox", 10);
    assert_eq!(store.find("/w/proj", 10).expect("found"), "mine-mink");
    assert_eq!(store.find("/w/proj", 12).expect("found"), "mine-mink", "a shell of that process");
    assert_eq!(store.find("/w/proj", 99).expect("found"), "new-newt", "no lock of this process");
    store.lock("new-newt", 10);
    assert_eq!(store.find("/w/proj", 10).expect("found"), "new-newt", "it opened both: the newest");
}

#[test]
fn a_reply_devin_just_wrote_is_read_while_it_holds_the_database() {
    let store = Store::new("live");
    store.exchange("live-lark", "/w/proj", 1);
    store.connection.execute_batch("PRAGMA wal_autocheckpoint = 0; BEGIN IMMEDIATE").expect("begin");
    store.node("live-lark", 3, Some(2), &reply("m3", "live answer"));
    store.connection.execute("UPDATE sessions SET main_chain_id = 3", []).expect("head");
    assert_eq!(store.read("live-lark", 1), pairs(&[("live-lark", "question")]), "not committed yet");
    store.connection.execute_batch("COMMIT").expect("commit");
    assert_eq!(store.read("live-lark", 1), pairs(&[("live answer", "question")]));
}

#[test]
fn unknown_messages_are_skipped_and_a_broken_database_is_named() {
    let store = Store::new("broken");
    store
        .session("odd-orca", "/w/proj", Some(4), 1)
        .node("odd-orca", 1, None, &prompt("m1", "question"))
        .node("odd-orca", 2, Some(1), &reply("m2", "answer"))
        .node("odd-orca", 3, Some(2), &json!({ "role": "narrator", "content": "NEW ROLE" }))
        .node("odd-orca", 4, Some(3), &json!({ "role": "assistant", "content": [{ "type": "new" }] }));
    assert_eq!(store.read("odd-orca", 5), pairs(&[("answer", "question")]));
    store.connection.execute("UPDATE sessions SET main_chain_id = 77", []).expect("head");
    let error = || devin::messages_for_session(&store.db, "odd-orca", 5).expect_err("broken").to_string();
    assert!(error().contains("message 77") && error().contains("sessions.db"), "{}", error());
    store.connection.execute_batch("ALTER TABLE message_nodes RENAME TO nodes").expect("rename");
    assert!(error().contains("no such table") && error().contains("sessions.db"), "{}", error());
    let missing =
        devin::messages_for_session(&store.dir.join("none.db"), "odd-orca", 5).expect_err("missing");
    assert!(missing.to_string().contains("none.db"), "{missing}");
}
