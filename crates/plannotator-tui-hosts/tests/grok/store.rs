//! `session.sqlite`. The builder writes the records Grok 2.0.25 writes, hashes standing in for
//! SHA-256: a reader only follows them.

use std::path::{Path, PathBuf};

use plannotator_tui_hosts::grok;
use rusqlite::{Connection, params};

use super::{ONE, pairs, replies, temp_home};

pub(super) enum Step {
    Reply(&'static str),
    Thinking(&'static str),
    Tool(&'static str),
    /// A kind of step this reader doesn't know.
    Unknown,
}

#[derive(Default)]
pub(super) struct Turn {
    prompt: &'static str,
    id: &'static str,
    steps: Vec<Step>,
    simulated: bool,
    shell: bool,
}

impl Turn {
    pub(super) fn asked(prompt: &'static str) -> Self {
        Self { prompt, id: "m1", ..Self::default() }
    }

    pub(super) fn step(mut self, step: Step) -> Self {
        self.steps.push(step);
        self
    }

    pub(super) fn id(self, id: &'static str) -> Self {
        Self { id, ..self }
    }
}

pub(super) struct Session {
    id: String,
    cwd: &'static str,
    updated: u64,
    archived: bool,
    turns: Vec<Turn>,
}

impl Session {
    pub(super) fn new(id: &str, cwd: &'static str) -> Self {
        Self { id: id.to_owned(), cwd, updated: 1, archived: false, turns: Vec::new() }
    }

    pub(super) fn turn(mut self, turn: Turn) -> Self {
        self.turns.push(turn);
        self
    }

    pub(super) fn updated(self, updated: u64) -> Self {
        Self { updated, ..self }
    }

    pub(super) fn archived(self) -> Self {
        Self { archived: true, ..self }
    }

    pub(super) fn write(&self, home: &Path) -> PathBuf {
        let dir = home.join("agent-host/sessions").join(&self.id);
        std::fs::create_dir_all(&dir).expect("session dir");
        let meta = serde_json::json!({
            "schemaVersion": 1, "sessionId": self.id, "updatedAtMs": self.updated,
            "isArchived": self.archived, "workspacePaths": [self.cwd],
        });
        std::fs::write(dir.join("meta.json"), meta.to_string()).expect("meta");
        let path = dir.join("session.sqlite");
        let db = Connection::open(&path).expect("database");
        db.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB);
             CREATE TABLE cursorDiskKV (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB);",
        )
        .expect("schema");
        let turns: Vec<Vec<u8>> = self.turns.iter().map(|turn| write_turn(&db, turn)).collect();
        // The turns are field 8; field 26 is a time and 6 a summary the reader ignores.
        let mut root = [bytes(6, b"summary"), number(26, 1_798_387_152_051)].concat();
        root.extend(turns.iter().flat_map(|turn| bytes(8, turn)));
        let root = put(&db, &root);
        set_root(&db, &root);
        path
    }
}

fn set_root(db: &Connection, root: &[u8]) {
    let manifest = serde_json::json!({ "manifestVersion": 1, "latestRootBlobIdHex": hex(root) });
    db.execute(
        "INSERT INTO ItemTable VALUES ('agentHost:sessionManifest', ?1)",
        params![manifest.to_string()],
    )
    .expect("manifest");
}

fn write_turn(db: &Connection, turn: &Turn) -> Vec<u8> {
    let mut prompt = [bytes(1, turn.prompt.as_bytes()), bytes(2, turn.id.as_bytes())].concat();
    if turn.simulated {
        prompt.extend(number(5, 1));
    }
    prompt.extend(number(25, 1_798_387_152_131));
    let mut conversation = bytes(1, &put(db, &prompt));
    for step in &turn.steps {
        let step = match step {
            Step::Reply(text) => {
                let times = [number(2, 1_798_387_152_257), number(3, 1_798_387_152_263)].concat();
                bytes(1, &[bytes(1, text.as_bytes()), times].concat())
            }
            Step::Tool(text) => bytes(2, &bytes(1, text.as_bytes())),
            Step::Thinking(text) => bytes(3, &bytes(1, text.as_bytes())),
            Step::Unknown => bytes(99, b"\xff\xff"),
        };
        conversation.extend(bytes(2, &put(db, &step)));
    }
    put(db, &bytes(if turn.shell { 2 } else { 1 }, &conversation))
}

/// Store a record under a stand-in hash: 32 bytes that differ from every other record's.
fn put(db: &Connection, record: &[u8]) -> Vec<u8> {
    let count: u32 = db.query_row("SELECT count(*) FROM cursorDiskKV", [], |row| row.get(0)).expect("count");
    let hash = [[0xab; 28].as_slice(), &count.to_be_bytes()].concat();
    db.execute(
        "INSERT INTO cursorDiskKV VALUES (?1, ?2)",
        params![format!("agentKv:blob:{}", hex(&hash)), record],
    )
    .expect("record");
    hash
}

fn number(field: u64, value: u64) -> Vec<u8> {
    [varint(field << 3), varint(value)].concat()
}

fn bytes(field: u64, value: &[u8]) -> Vec<u8> {
    [varint((field << 3) | 2), varint(value.len() as u64), value.to_vec()].concat()
}

fn varint(mut value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    while value >= 0x80 {
        out.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
    out
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").expect("a string takes it");
        text
    })
}

/// What the shared database records for a session another one started.
pub(super) fn mark_subagent(home: &Path, id: &str) {
    let db = Connection::open(home.join("agent-host/data.sqlite")).expect("shared database");
    db.execute_batch("CREATE TABLE ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB)")
        .expect("schema");
    db.execute(
        "INSERT INTO ItemTable VALUES (?1, ?2)",
        params![format!("agentHostDaemon:execConfig:{id}"), r#"{"parent":{"parentSessionId":"p"}}"#],
    )
    .expect("config");
}

fn conversation() -> Session {
    Session::new(ONE, "/w/proj")
        .turn(Turn::asked("first question").step(Step::Thinking("THOUGHT")).step(Step::Reply("first answer")))
        .turn(Turn { shell: true, ..Turn::asked("ls") })
        .turn(
            Turn::asked("second question")
                .step(Step::Reply("let me look"))
                .step(Step::Tool("TOOL"))
                .step(Step::Unknown)
                .step(Step::Reply("second answer\n\n- **bold**")),
        )
        .turn(
            Turn { simulated: true, ..Turn::asked("<system-reminder>task done</system-reminder>") }
                .step(Step::Reply("the task is done")),
        )
}

#[test]
fn replies_come_with_their_prompts_and_without_thinking_tools_or_unknown_steps() {
    let home = temp_home("store");
    let path = conversation().turn(Turn::asked("still waiting")).write(&home);
    let messages = grok::messages(&path, 25).expect("read");
    assert_eq!(messages.first().map(|m| m.text.as_str()), Some("still waiting"));
    assert_eq!(messages.get(1).and_then(|m| m.at.as_deref()), Some("2026-12-27T15:59:12.263Z"));
    let expected = pairs(&[
        // Grok started that turn itself.
        ("the task is done", "second question"),
        ("second answer\n\n- **bold**", "second question"),
        ("let me look", "second question"),
        ("first answer", "first question"),
    ]);
    assert_eq!(replies(messages), expected);
    assert_eq!(replies(grok::messages(&path, 2).expect("read")), expected.get(..2).expect("two"));
    std::fs::remove_dir_all(home).expect("cleanup");
}

#[test]
fn a_session_without_a_reply_or_without_a_turn_has_none() {
    let home = temp_home("no reply");
    let path = Session::new(ONE, "/w/proj").turn(Turn::asked("q").step(Step::Thinking("T"))).write(&home);
    assert!(replies(grok::messages(&path, 5).expect("read")).is_empty(), "only the prompt so far");
    set_root(&Connection::open(&path).expect("database"), &[]);
    assert_eq!(grok::messages(&path, 5).expect("read"), [], "nothing was sent yet");
    std::fs::remove_dir_all(home).expect("cleanup");
}

#[test]
fn a_reply_grok_just_wrote_is_read_while_it_holds_the_database() {
    let home = temp_home("live");
    let path = conversation().write(&home);
    let writer = Connection::open(&path).expect("writer");
    writer.execute_batch("PRAGMA wal_autocheckpoint = 0; BEGIN").expect("begin");
    let turn = write_turn(&writer, &Turn::asked("live question").step(Step::Reply("live answer")));
    let root = put(&writer, &bytes(8, &turn));
    set_root(&writer, &root);
    let newest = || replies(grok::messages(&path, 1).expect("read while writing"));
    assert_eq!(newest(), pairs(&[("the task is done", "second question")]), "not committed yet");
    writer.execute_batch("COMMIT").expect("commit");
    assert_eq!(newest(), pairs(&[("live answer", "live question")]), "read from the write-ahead log");
    drop(writer);
    std::fs::remove_dir_all(home).expect("cleanup");
}

#[test]
fn a_store_that_cannot_be_read_is_named_with_the_reason() {
    let home = temp_home("broken");
    let path = conversation().write(&home);
    let error = || grok::messages(&path, 5).expect_err("unreadable").to_string();
    let db = Connection::open(&path).expect("database");
    db.execute("UPDATE ItemTable SET value = '{\"manifestVersion\":2}'", []).expect("newer format");
    assert!(error().contains("format version is 2, not 1"), "{}", error());
    set_root(&db, &[7; 32]);
    assert!(error().contains(&format!("record \"{}\" is missing", "07".repeat(32))), "{}", error());
    let escape = r#"{"manifestVersion":1,"latestRootBlobIdHex":"\u001b[31mred"}"#;
    db.execute("UPDATE ItemTable SET value = ?1", params![escape]).expect("damage");
    assert!(error().contains("[31mred") && !error().contains('\u{1b}'), "{:?}", error());
    drop(db);
    for leftover in ["session.sqlite-wal", "session.sqlite-shm"] {
        let _ = std::fs::remove_file(path.with_file_name(leftover));
    }
    std::fs::write(&path, "not a database, but long enough to have a header to look at. ".repeat(20))
        .expect("write");
    assert!(error().contains("not a database") && error().contains("session.sqlite"), "{}", error());
    std::fs::remove_file(&path).expect("remove");
    assert!(error().contains("session.sqlite"), "{}", error());
    std::fs::remove_dir_all(home).expect("cleanup");
}
