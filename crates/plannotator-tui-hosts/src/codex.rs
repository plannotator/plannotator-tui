//! Codex: `$CODEX_HOME/sessions/YYYY/MM/DD/rollout-<timestamp>-<thread>.jsonl`.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::{Message, Role};

/// The transcript files of one thread, oldest first. With `thread_id`, every rollout whose
/// filename carries that id (a thread can span files). Without it, the newest rollout that
/// is not a subagent's, plus any sibling files of its thread.
pub fn find_transcripts(codex_home: &Path, thread_id: Option<&str>) -> Vec<PathBuf> {
    let mut rollouts = all_rollouts(&codex_home.join("sessions"));
    rollouts.sort();
    let thread = match thread_id {
        Some(id) => id.to_owned(),
        None => match rollouts.iter().rev().find(|p| !is_subagent(p)).and_then(|p| thread_of(p)) {
            Some(id) => id,
            None => return Vec::new(),
        },
    };
    rollouts.into_iter().filter(|p| thread_of(p).as_deref() == Some(thread.as_str())).collect()
}

/// The transcript files for one validated exact thread id, oldest first.
pub fn find_transcripts_by_id(codex_home: &Path, session_id: &str) -> Result<Vec<PathBuf>, crate::HostError> {
    let id = crate::validate_session_id(session_id)?;
    Ok(find_transcripts(codex_home, Some(id)))
}

fn all_rollouts(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return out };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(all_rollouts(&path));
        } else if path.extension().is_some_and(|x| x == "jsonl")
            && path.file_stem().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("rollout-"))
        {
            out.push(path);
        }
    }
    out
}

/// The thread id is the trailing uuid of `rollout-<timestamp>-<uuid>.jsonl`.
pub(crate) fn thread_of(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_str()?;
    let parts: Vec<&str> = stem.rsplitn(6, '-').collect();
    (parts.len() == 6).then(|| parts.iter().take(5).rev().copied().collect::<Vec<_>>().join("-"))
}

/// Does `path` hold a subagent rollout? Subagent rollouts (reviews, guardians) record
/// `source.subagent` in the session meta on their first line. Unreadable or malformed
/// files are not subagents.
pub fn is_subagent(path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else { return false };
    text.lines()
        .next()
        .and_then(|line| serde_json::from_str::<Value>(line).ok())
        .and_then(|v| v.pointer("/payload/source/subagent").cloned())
        .is_some()
}

/// The active turn's messages, newest first, through the `n`th newest assistant message and
/// the prompt it answers. `files` are the thread's transcripts oldest first; entries are read
/// across them in order.
///
/// The active turn starts at the newest `task_started` that follows the newest
/// `task_complete`; when every turn has completed, the whole thread counts.
pub fn parse_messages(files: &[String], n: usize) -> Vec<Message> {
    let entries = entries(files);
    let event = |v: &Value, name: &str| {
        v.get("type").and_then(Value::as_str) == Some("event_msg")
            && v.pointer("/payload/type").and_then(Value::as_str) == Some(name)
    };
    let last_complete = entries.iter().rposition(|v| event(v, "task_complete"));
    let active_start = entries
        .iter()
        .enumerate()
        .rev()
        .find(|(i, v)| event(v, "task_started") && last_complete.is_none_or(|c| *i > c))
        .map(|(i, _)| i);
    let scope = entries.get(active_start.unwrap_or(0)..).unwrap_or_default();
    let events = scope.iter().any(|v| typed_event(v).is_some());
    let messages = scope.iter().rev().filter_map(|v| assistant_message(v).or_else(|| prompt(v, events)));
    crate::through_replies(messages, n)
}

/// Whether any turn of the thread has an assistant message with text, the active one or an
/// earlier one: a thread that has replied before is not new, whatever its current turn holds.
pub fn has_reply(files: &[String]) -> bool {
    entries(files).iter().any(|v| assistant_message(v).is_some())
}

fn entries(files: &[String]) -> Vec<Value> {
    files.iter().flat_map(|f| f.lines()).filter_map(|l| serde_json::from_str(l.trim()).ok()).collect()
}

/// An assistant message with text.
fn assistant_message(v: &Value) -> Option<Message> {
    if !is_message(v, "assistant") {
        return None;
    }
    let text = texts(v, "output_text")?;
    Some(Message {
        id: v.pointer("/payload/id").and_then(Value::as_str).unwrap_or_default().to_owned(),
        role: Role::Assistant,
        text,
        at: v.get("timestamp").and_then(Value::as_str).map(str::to_owned),
    })
}

/// Openings of `user` message items that Codex writes for context, not as something the user
/// typed: Codex's own list of contextual user fragments (`contextual_user_message.rs`, and the
/// frozen copy its rollout migration keeps), the AGENTS.md wrapper older versions wrote, the
/// review result, the compaction summary, and its warnings. An item with any such block is
/// context.
const CONTEXT_PREFIXES: [&str; 20] = [
    "<environment_context>",
    "# AGENTS.md instructions",
    "<user_instructions>",
    "<skill>",
    "<user_shell_command>",
    "<turn_aborted>",
    "<subagent_notification>",
    "<recommended_plugins>",
    "<goal_context>",
    "<external_",
    "<codex_internal_context",
    "<hook_prompt",
    "<agent_message_board_notification>",
    "<user_action>",
    "<realtime_delegation>",
    "<permissions instructions>",
    "Another language model started to solve this problem",
    "Warning: The maximum number of unified exec processes",
    "Warning: apply_patch was requested via ",
    "Warning: Your account was flagged",
];

/// What Codex adds before the request when the TUI or an editor sends context with it; the
/// request follows. Codex strips it the same way for thread titles (`strip_user_message_prefix`).
const USER_MESSAGE_BEGIN: &str = "## My request for Codex:";

/// A prompt the user typed. Codex logs it twice: as an event that holds the text submitted,
/// and as a `user` message item among items that carry the environment, the AGENTS.md
/// instructions and the like. With `events` (the turns hold such events) the event is the
/// prompt; a rollout without them falls back to the items that are not context.
fn prompt(v: &Value, events: bool) -> Option<Message> {
    let text = if events { typed_event(v)? } else { typed_item(v)? };
    let text = match text.find(USER_MESSAGE_BEGIN) {
        Some(at) => text.get(at + USER_MESSAGE_BEGIN.len()..).unwrap_or_default().trim().to_owned(),
        None => text,
    };
    (!text.trim().is_empty()).then(|| Message {
        id: String::new(),
        role: Role::Human,
        text,
        at: v.get("timestamp").and_then(Value::as_str).map(str::to_owned),
    })
}

/// The text of a prompt event. A legacy rollout writes `user_message` with the text as
/// `message` (versions from late 2025 also wrote host context that way, marked by a `kind`
/// other than `plain`); a paginated rollout, the default since 0.147, writes `item_completed`
/// with a `UserMessage` item whose `text` inputs hold it.
fn typed_event(v: &Value) -> Option<String> {
    if v.get("type").and_then(Value::as_str) != Some("event_msg") {
        return None;
    }
    let payload = v.get("payload")?;
    match payload.get("type").and_then(Value::as_str)? {
        "user_message" => {
            if payload.get("kind").and_then(Value::as_str).is_some_and(|kind| kind != "plain") {
                return None;
            }
            payload.get("message").and_then(Value::as_str).map(str::to_owned)
        }
        "item_completed" => {
            let item = payload.get("item")?;
            if item.get("type").and_then(Value::as_str) != Some("UserMessage") {
                return None;
            }
            let text: String = item
                .get("content")?
                .as_array()?
                .iter()
                .filter(|input| input.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|input| input.get("text").and_then(Value::as_str))
                .collect();
            Some(text)
        }
        _ => None,
    }
}

/// The text of a `user` message item that is not context. An attached image or audio clip
/// adds label blocks (`<image name=[Image #1] …>`, `</image>`) around it; those are left out.
fn typed_item(v: &Value) -> Option<String> {
    if !is_message(v, "user") {
        return None;
    }
    let blocks: Vec<&str> = v
        .pointer("/payload/content")?
        .as_array()?
        .iter()
        .filter(|b| b.get("type").and_then(Value::as_str) == Some("input_text"))
        .filter_map(|b| b.get("text").and_then(Value::as_str))
        .collect();
    if blocks.iter().any(|block| CONTEXT_PREFIXES.iter().any(|p| block.trim_start().starts_with(p))) {
        return None;
    }
    let label = |block: &str| {
        let block = block.trim();
        ["<image name=", "</image>", "<audio name=", "</audio>"].iter().any(|p| block.starts_with(p))
    };
    let text: Vec<&str> = blocks.into_iter().filter(|block| !label(block)).collect();
    (!text.is_empty()).then(|| text.join("\n\n"))
}

fn is_message(v: &Value, role: &str) -> bool {
    v.get("type").and_then(Value::as_str) == Some("response_item")
        && v.pointer("/payload/type").and_then(Value::as_str) == Some("message")
        && v.pointer("/payload/role").and_then(Value::as_str) == Some(role)
}

/// The message item's `kind` text blocks, joined; `None` when it has none.
fn texts(v: &Value, kind: &str) -> Option<String> {
    let text: Vec<&str> = v
        .pointer("/payload/content")?
        .as_array()?
        .iter()
        .filter(|b| b.get("type").and_then(Value::as_str) == Some(kind))
        .filter_map(|b| b.get("text").and_then(Value::as_str))
        .collect();
    (!text.is_empty()).then(|| text.join("\n\n"))
}
