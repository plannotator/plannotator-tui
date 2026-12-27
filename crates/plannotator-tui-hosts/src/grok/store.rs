//! Grok 2's `session.sqlite`. `ItemTable` holds a manifest naming the root record; every record
//! is a protobuf in `cursorDiskKV`, keyed by its hash, and records name each other by hash:
//! root, turns, then each turn's prompt and steps. A turn's record is replaced as it grows, so
//! what the root reaches is the conversation as Grok shows it: `/rewind` drops turns from the
//! root, compaction keeps them, and a reply still being written is not there yet.

use std::fmt::Write as _;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension as _, params};
use serde_json::Value;

use super::wire::Record;
use crate::sqlite::open_read_only;
use crate::{HostError, Message, Role};

const WHAT: &str = "Grok session";
const MANIFEST_VERSION: u64 = 1;

/// Field numbers, from the schema Grok 2.0.25 ships.
mod field {
    /// Root: the turns' hashes, oldest first.
    pub(super) const TURNS: u64 = 8;
    /// Turn: a conversation turn. A `!command` typed by the user is another field.
    pub(super) const CONVERSATION: u64 = 1;
    /// Conversation turn: the prompt's hash and the steps' hashes.
    pub(super) const PROMPT: u64 = 1;
    pub(super) const STEPS: u64 = 2;
    /// Step: an assistant message. Tool calls and thinking are other fields.
    pub(super) const ASSISTANT: u64 = 1;
    /// Prompt and assistant message.
    pub(super) const TEXT: u64 = 1;
    pub(super) const STARTED_MS: u64 = 2;
    pub(super) const ENDED_MS: u64 = 3;
    /// Prompt: its id, whether Grok wrote it itself, and when it was sent.
    pub(super) const MESSAGE_ID: u64 = 2;
    pub(super) const SIMULATED: u64 = 5;
    pub(super) const SENT_MS: u64 = 25;
    pub(super) const SYSTEM_WRITTEN: u64 = 40;
}

pub(super) fn messages(db: &Path, n: usize) -> Result<Vec<Message>, HostError> {
    let store = Store::open(db)?;
    let mut messages = Vec::new();
    let Some(root) = store.root()? else { return Ok(messages) };
    let root = store.record(&root)?;
    let root = store.parse(&root)?;
    for turn in root.all(field::TURNS).rev() {
        if crate::read_enough(&messages, n) {
            break;
        }
        let turn = store.record(&hex(turn))?;
        let turn = store.parse(&turn)?;
        let Some(conversation) = turn.bytes(field::CONVERSATION) else { continue };
        let conversation = store.parse(conversation)?;
        for step in conversation.all(field::STEPS).rev() {
            if crate::reply_count(&messages) >= n {
                break;
            }
            let id = hex(step);
            let step = store.record(&id)?;
            let step = store.parse(&step)?;
            let Some(reply) = step.bytes(field::ASSISTANT) else { continue };
            let reply = store.parse(reply)?;
            let at = reply.number(field::ENDED_MS).or_else(|| reply.number(field::STARTED_MS));
            push(&mut messages, id, Role::Assistant, reply.text(field::TEXT), at);
        }
        let Some(id) = conversation.bytes(field::PROMPT).map(hex) else { continue };
        let prompt = store.record(&id)?;
        let prompt = store.parse(&prompt)?;
        if !prompt.flag(field::SIMULATED) && !prompt.flag(field::SYSTEM_WRITTEN) {
            push(&mut messages, id, Role::Human, prompt.text(field::TEXT), prompt.number(field::SENT_MS));
        }
    }
    Ok(messages)
}

fn push(messages: &mut Vec<Message>, id: String, role: Role, text: Option<&str>, at: Option<u64>) {
    if let Some(text) = text.filter(|text| !text.trim().is_empty()) {
        messages.push(Message { id, role, text: text.to_owned(), at: at.map(crate::time::iso_from_unix_ms) });
    }
}

/// Whether the session at `db` was started by another session. `data.sqlite`, shared by every
/// session, says so; when it can't be read, the id Grok gives a subagent's prompt does.
pub(super) fn is_subagent(home: &Path, db: &Path) -> bool {
    let Some(id) = super::session_of(db) else { return false };
    let shared = home.join("agent-host").join("data.sqlite");
    let config = open_read_only(&shared, "Grok")
        .ok()
        .and_then(|shared| item(&shared, &format!("agentHostDaemon:execConfig:{id}")).ok().flatten());
    match config {
        Some(config) => config.get("parent").is_some() || config.get("subagentType").is_some(),
        None => first_prompt_id(db).is_some_and(|id| id.starts_with("subagent-task-")),
    }
}

fn first_prompt_id(db: &Path) -> Option<String> {
    let store = Store::open(db).ok()?;
    let root = store.record(&store.root().ok()??).ok()?;
    let turn = store.record(&hex(Record::parse(&root)?.all(field::TURNS).next()?)).ok()?;
    let conversation = Record::parse(Record::parse(&turn)?.bytes(field::CONVERSATION)?)?;
    let prompt = store.record(&hex(conversation.bytes(field::PROMPT)?)).ok()?;
    Record::parse(&prompt)?.text(field::MESSAGE_ID).map(str::to_owned)
}

struct Store<'a> {
    db: &'a Path,
    connection: Connection,
}

impl<'a> Store<'a> {
    fn open(db: &'a Path) -> Result<Self, HostError> {
        let store = Self { db, connection: open_read_only(db, WHAT)? };
        // One transaction, so that Grok writing meanwhile can't remove a record we are about to read.
        store.connection.execute_batch("BEGIN").map_err(|e| store.failed(&e))?;
        Ok(store)
    }

    fn failed(&self, reason: &dyn std::fmt::Display) -> HostError {
        HostError::NoTranscript(format!("reading the {WHAT} database {}: {reason}", self.db.display()))
    }

    /// The hash of the root record; `None` before the first prompt.
    fn root(&self) -> Result<Option<String>, HostError> {
        let manifest = item(&self.connection, "agentHost:sessionManifest").map_err(|e| self.failed(&e))?;
        let Some(manifest) = manifest else { return Err(self.failed(&"it has no session manifest")) };
        let version = manifest.get("manifestVersion").and_then(Value::as_u64);
        if version != Some(MANIFEST_VERSION) {
            let version = version.map_or_else(|| "unknown".to_owned(), |version| version.to_string());
            return Err(self.failed(&format!("its format version is {version}, not {MANIFEST_VERSION}")));
        }
        let root = manifest.get("latestRootBlobIdHex").and_then(Value::as_str);
        Ok(root.filter(|root| !root.is_empty()).map(str::to_owned))
    }

    fn record(&self, hash: &str) -> Result<Vec<u8>, HostError> {
        self.connection
            .prepare_cached("SELECT value FROM cursorDiskKV WHERE key = ?1")
            .and_then(|mut statement| {
                statement
                    .query_row(params![format!("agentKv:blob:{hash}")], |row| row.get::<_, Vec<u8>>(0))
                    .optional()
            })
            .map_err(|e| self.failed(&e))?
            .ok_or_else(|| self.failed(&format!("record {hash:?} is missing")))
    }

    fn parse<'b>(&self, bytes: &'b [u8]) -> Result<Record<'b>, HostError> {
        Record::parse(bytes).ok_or_else(|| self.failed(&"a record is not in the format Grok 2 writes"))
    }
}

/// The JSON `ItemTable` holds under `key`.
fn item(connection: &Connection, key: &str) -> rusqlite::Result<Option<Value>> {
    let bytes = connection
        .query_row("SELECT CAST(value AS BLOB) FROM ItemTable WHERE key = ?1", params![key], |row| {
            row.get::<_, Option<Vec<u8>>>(0)
        })
        .optional()?
        .flatten();
    Ok(bytes.and_then(|bytes| serde_json::from_slice(&bytes).ok()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}
