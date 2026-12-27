//! Devin CLI: every conversation in one `SQLite` database, `sessions.db`. A message is a node
//! in `message_nodes` whose `chat_message` is JSON, and `sessions.main_chain_id` names the
//! newest node of the conversation: following `parent_node_id` from it gives what Devin shows,
//! and leaves out rewound branches and subagents, which are other chains in the same table.
//! Compaction starts a new chain at a summary node whose metadata names, as `summarized_from`,
//! the node the older messages continue from.
//!
//! Checked against devin 3000.18.13: its schema and queries, and how it replays databases we
//! filled (`docs/decisions.md`, decision 14).

use std::collections::HashSet;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension as _, params};
use serde_json::Value;

use crate::antigravity::normalize;
use crate::copilot::ancestor_chain;
use crate::sqlite::open_read_only;
use crate::{HostError, Message, Role};

/// The database relative to the data directory Devin names `cli`.
pub const DB_FILE: &str = "sessions.db";
/// That directory relative to the XDG data home.
pub const DATA_DIR: &str = "devin/cli";

const WHAT: &str = "Devin";

/// The messages of `session_id`, newest first, through the `n`th newest reply and the prompt it
/// answers. Empty for a session with none yet; an error for one the database doesn't have.
pub fn messages_for_session(db: &Path, session_id: &str, n: usize) -> Result<Vec<Message>, HostError> {
    crate::validate_session_id(session_id)?;
    let connection = open(db)?;
    let failed = |e: rusqlite::Error| failed(db, &e);
    let head: Option<Option<i64>> = connection
        .query_row("SELECT main_chain_id FROM sessions WHERE id = ?1", params![session_id], |row| row.get(0))
        .optional()
        .map_err(failed)?;
    let Some(mut next) = head else {
        return Err(HostError::NoMessages(format!("no Devin session {session_id} in {}", db.display())));
    };
    let mut statement = connection
        .prepare(
            "SELECT parent_node_id, chat_message, metadata FROM message_nodes \
             WHERE session_id = ?1 AND node_id = ?2",
        )
        .map_err(failed)?;
    let mut messages = Vec::new();
    // Compaction can copy recent messages into the new chain under the same `message_id`. A reply
    // is listed once; a prompt stays in both places, since the copy may be without its reply.
    let (mut nodes, mut replies) = (HashSet::new(), HashSet::new());
    while let Some(node) = next.filter(|node| nodes.insert(*node)) {
        if crate::read_enough(&messages, n) {
            break;
        }
        let row: Option<(Option<i64>, String, Option<String>)> = statement
            .query_row(params![session_id, node], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .optional()
            .map_err(failed)?;
        let Some((parent, message, metadata)) = row else {
            return Err(HostError::NoTranscript(format!(
                "reading the Devin database {}: message {node} of session {session_id:?} is missing",
                db.display()
            )));
        };
        let metadata: Option<Value> = metadata.and_then(|metadata| serde_json::from_str(&metadata).ok());
        let summarized =
            metadata.and_then(|metadata| metadata.get("summarized_from").and_then(Value::as_i64));
        if summarized.is_some() {
            next = summarized;
            continue;
        }
        next = parent;
        let Some(message) = message_of(node, &message) else { continue };
        let mut new_reply = || replies.insert(message.id.clone()) && crate::reply_count(&messages) < n;
        if message.role == Role::Human || new_reply() {
            messages.push(message);
        }
    }
    Ok(messages)
}

/// The message of a node: a prompt the person sent, or an assistant's text. `None` for the rest:
/// system messages, tool results, context Devin adds in the user's name, tool calls without text.
fn message_of(node: i64, json: &str) -> Option<Message> {
    let message: Value = serde_json::from_str(json).ok()?;
    let role = match message.get("role")?.as_str()? {
        "assistant" => Role::Assistant,
        "user" if message.pointer("/metadata/is_user_input").and_then(Value::as_bool) == Some(true) => {
            Role::Human
        }
        _ => return None,
    };
    let text = message.get("content")?.as_str().filter(|text| !text.trim().is_empty())?;
    let string = |path: &str| message.pointer(path).and_then(Value::as_str).map(str::to_owned);
    Some(Message {
        id: string("/message_id").unwrap_or_else(|| node.to_string()),
        role,
        text: text.to_owned(),
        at: string("/metadata/created_at"),
    })
}

/// The newest visible session started in `cwd` that has a reply, one the agent at `start_pid`
/// (or an ancestor of it) opened before any other. Always a guess: beside the database,
/// `session_locks/<session id>.lock` holds the id of the process that last opened the session,
/// and stays when it closes the session and when it exits.
pub fn find_session(
    db: &Path,
    cwd: &Path,
    process_table: &[(u32, u32)],
    start_pid: u32,
) -> Result<String, HostError> {
    let connection = open(db)?;
    let failed = |e: rusqlite::Error| failed(db, &e);
    let mut statement = connection
        .prepare(
            "SELECT id, working_directory FROM sessions WHERE hidden = 0 \
             ORDER BY last_activity_at DESC, created_at DESC",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
        .map_err(failed)?;
    let (wanted, pids) = (normalize(&cwd.to_string_lossy()), ancestor_chain(process_table, start_pid));
    let mut candidates = Vec::new();
    for row in rows {
        let (id, folder) = row.map_err(failed)?;
        if normalize(&folder) == wanted {
            candidates.push(id);
        }
    }
    candidates.sort_by_key(|id| !opened_by(db, id).is_some_and(|pid| pids.contains(&pid)));
    for id in candidates {
        if crate::has_reply(&messages_for_session(db, &id, 1)?) {
            return Ok(id);
        }
    }
    Err(HostError::NoTranscript(format!(
        "no Devin session with a reply for {} in {}",
        cwd.display(),
        db.display()
    )))
}

/// The process that last opened `session_id`.
fn opened_by(db: &Path, session_id: &str) -> Option<u32> {
    let id = crate::validate_session_id(session_id).ok()?;
    let lock = db.with_file_name("session_locks").join(format!("{id}.lock"));
    std::fs::read_to_string(lock).ok()?.trim().parse().ok()
}

/// One transaction, so that a rewind or compaction meanwhile can't mix two conversations.
fn open(db: &Path) -> Result<Connection, HostError> {
    let connection = open_read_only(db, WHAT)?;
    connection.execute_batch("BEGIN").map_err(|e| failed(db, &e))?;
    Ok(connection)
}

fn failed(db: &Path, reason: &rusqlite::Error) -> HostError {
    HostError::NoTranscript(format!("reading the {WHAT} database {}: {reason}", db.display()))
}
