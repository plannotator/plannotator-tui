//! Hermes CLI: conversations live in `SQLite` (`~/.hermes/state.db`, WAL mode), one row per
//! message, addressed by the session id Herdr reports through `agent_session`. There is no
//! transcript file. Schema (`sessions`, `messages`) as documented in plannotator-tui#25; the
//! newest reply is one indexed query over `idx_messages_session_active`.

use std::path::Path;

use rusqlite::params;

use crate::sqlite::{open_read_only, sql_error};
use crate::{HostError, Message, Role};

/// The database relative to `$HERMES_HOME` (default `~/.hermes`).
pub const DB_FILE: &str = "state.db";

const WHAT: &str = "Hermes";

/// The user and assistant messages of `session_id`, newest first, through the `n`th newest
/// assistant reply and the prompt it answers.
///
/// The database is opened read-only and never written. A plain read-only open sees the
/// live WAL; when the shared-memory index cannot be opened, the read falls back to
/// `immutable=1`, which reads the main file only and may lag an active writer.
pub fn messages_for_session(db: &Path, session_id: &str, n: usize) -> Result<Vec<Message>, HostError> {
    crate::validate_session_id(session_id)?;
    let connection = open_read_only(db, WHAT)?;
    let mut statement = connection
        .prepare(
            "SELECT id, role, content, timestamp FROM messages \
             WHERE session_id = ?1 AND role IN ('assistant', 'user') AND active = 1 \
             AND content IS NOT NULL AND trim(content) <> '' \
             ORDER BY timestamp DESC, id DESC",
        )
        .map_err(|e| sql_error(WHAT, &e))?;
    let rows = statement
        .query_map(params![session_id], |row| {
            let id: i64 = row.get(0)?;
            let role: String = row.get(1)?;
            let content: Option<String> = row.get(2)?;
            let timestamp: Option<f64> = row.get(3)?;
            Ok((id, role, content, timestamp))
        })
        .map_err(|e| sql_error(WHAT, &e))?;
    let mut messages = Vec::new();
    for row in rows {
        if crate::read_enough(&messages, n) {
            break;
        }
        let (id, role, content, timestamp) = row.map_err(|e| sql_error(WHAT, &e))?;
        let Some(text) = content.filter(|c| !c.trim().is_empty()) else { continue };
        let role = match role.as_str() {
            "assistant" => Role::Assistant,
            "user" => Role::Human,
            _ => continue,
        };
        // Past `n` replies only the prompt the oldest one answers is still wanted.
        if role == Role::Assistant && crate::reply_count(&messages) >= n {
            continue;
        }
        messages.push(Message { id: id.to_string(), role, text, at: timestamp.map(iso) });
    }
    if messages.is_empty() {
        return Err(HostError::NoMessages(format!(
            "no messages for Hermes session {session_id} in {}",
            db.display()
        )));
    }
    Ok(messages)
}

/// Hermes stamps rows in Unix seconds (REAL).
fn iso(seconds: f64) -> String {
    let ms = if seconds.is_finite() && seconds >= 0.0 { (seconds * 1000.0) as u64 } else { 0 };
    crate::time::iso_from_unix_ms(ms)
}
