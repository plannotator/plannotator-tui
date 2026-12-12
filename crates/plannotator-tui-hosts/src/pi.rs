//! Pi (pi-mono coding agent): `<sessions>/--<encoded cwd>--/<timestamp>_<uuid>.jsonl`.
//!
//! One file per session. The first line is a `session` header carrying the `cwd`; every
//! other line is an entry with `id`/`parentId` (messages, model changes, compactions,
//! custom entries) forming a tree. There is no pid registry, so a running pi is found by
//! its cwd. Verified against pi's `session-manager`/`migrations.ts` encoding and the
//! `harness/session/types.ts` entry set.
//!
//! Which session a cwd is *in* is a question pi answers for itself the same way: its
//! `findMostRecentSession` (`core/session-manager.ts`, behind `pi --continue`) ranks the
//! bucket's files by `mtimeMs`, not by name.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::{Message, Role};

/// Find `<timestamp>_<id>.jsonl`, preferring the current cwd's bucket, then searching
/// recursively under the sessions root.
pub fn find_transcript_by_id(
    sessions_dir: &Path,
    cwd: &Path,
    session_id: &str,
) -> Result<Option<PathBuf>, crate::HostError> {
    find_transcript_by_id_in(sessions_dir, &[sessions_dir.join(encoded_dir(cwd))], session_id)
}

pub(crate) fn find_transcript_by_id_in(
    sessions_dir: &Path,
    preferred_dirs: &[PathBuf],
    session_id: &str,
) -> Result<Option<PathBuf>, crate::HostError> {
    let id = crate::validate_session_id(session_id)?;
    for dir in preferred_dirs {
        if let Some(path) = matching_session_files(dir, id).into_iter().next() {
            return Ok(Some(path));
        }
    }
    let mut files = Vec::new();
    collect_session_files(sessions_dir, id, &mut files);
    files.sort();
    Ok(files.into_iter().find(|path| !preferred_dirs.iter().any(|dir| path.parent() == Some(dir.as_path()))))
}

fn collect_session_files(dir: &Path, id: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_session_files(&path, id, out);
        } else if session_file_has_id(&path, id) {
            out.push(path);
        }
    }
}

fn matching_session_files(dir: &Path, id: &str) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| {
            entries.flatten().map(|entry| entry.path()).filter(|path| session_file_has_id(path, id)).collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}

fn session_file_has_id(path: &Path, id: &str) -> bool {
    path.is_file()
        && path.file_name().and_then(|name| name.to_str()).is_some_and(|name| {
            name.strip_suffix(".jsonl").is_some_and(|stem| stem.ends_with(&format!("_{id}")))
        })
}

/// The directory pi writes a cwd's sessions into: two dashes, the cwd without its leading
/// slash and with every slash, backslash and colon replaced by a dash, two dashes.
pub fn encoded_dir(cwd: &Path) -> String {
    let text = cwd.to_string_lossy();
    let trimmed = text.trim_start_matches(['/', '\\']);
    let body: String = trimmed.chars().map(|c| if matches!(c, '/' | '\\' | ':') { '-' } else { c }).collect();
    format!("--{body}--")
}

/// The newest session for `cwd` that holds at least one message: its encoded directory
/// first, then legacy flat files whose header names the cwd, else the newest session
/// anywhere under `sessions_dir`. Newest is by last write, not by the timestamp in the
/// filename: pi appends to the session it is resuming, so a session started days ago and
/// still in use outranks one created since and left idle.
pub fn find_transcript(sessions_dir: &Path, cwd: &Path) -> Option<PathBuf> {
    find_transcript_in(sessions_dir, &[sessions_dir.join(encoded_dir(cwd))], cwd)
}

pub(crate) fn find_transcript_in(
    sessions_dir: &Path,
    preferred_dirs: &[PathBuf],
    cwd: &Path,
) -> Option<PathBuf> {
    let mut for_cwd: Vec<PathBuf> = preferred_dirs.iter().flat_map(|dir| jsonl_files(dir)).collect();
    for_cwd.extend(
        jsonl_files(sessions_dir).into_iter().filter(|p| header_cwd(p).is_some_and(|c| same_dir(&c, cwd))),
    );
    if let Some(found) = newest_with_messages(for_cwd) {
        return Some(found);
    }
    let mut all = jsonl_files(sessions_dir);
    for dir in subdirs(sessions_dir) {
        all.extend(jsonl_files(&dir));
    }
    newest_with_messages(all)
}

/// The last-written candidate that holds at least one reply. Ranked by modification
/// time, newest first; a file whose metadata cannot be read ranks after every file that
/// has one, and ties fall back to the timestamp in the filename, so a directory whose
/// files all share an mtime keeps the old ordering.
pub(crate) fn newest_with_messages(mut files: Vec<PathBuf>) -> Option<PathBuf> {
    files.sort();
    files.dedup();
    let mut ranked: Vec<(Option<std::time::SystemTime>, PathBuf)> =
        files.into_iter().map(|path| (modified(&path), path)).collect();
    ranked.sort_by(|(a_time, a), (b_time, b)| {
        b_time.cmp(a_time).then_with(|| b.file_name().cmp(&a.file_name()))
    });
    ranked
        .into_iter()
        .map(|(_, path)| path)
        .find(|p| std::fs::read_to_string(p).is_ok_and(|text| crate::has_reply(&parse_messages(&text, 1))))
}

fn modified(path: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|data| data.modified()).ok()
}

fn jsonl_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "jsonl"))
        .collect()
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()
}

/// The `cwd` of the `session` header on the first line.
fn header_cwd(path: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(path).ok()?;
    let header: Value = serde_json::from_str(text.lines().next()?).ok()?;
    (header.get("type").and_then(Value::as_str) == Some("session"))
        .then(|| header.get("cwd").and_then(Value::as_str).map(PathBuf::from))
        .flatten()
}

fn same_dir(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().trim_end_matches(['/', '\\']).to_owned();
    norm(a) == norm(b)
}

/// One entry line, reduced to what the chain walk and rendering need.
struct Entry {
    id: Option<String>,
    parent: Option<String>,
    /// `Some` for `message` entries: the role and the `\n`-joined text blocks, as Plannotator's
    /// pi extension reads them, or a user message's string content. Oh My Pi's `/skill:` prompt, a
    /// `skill-prompt` custom message, reads as a `user` message holding the command typed.
    message: Option<(String, String)>,
    timestamp: Option<String>,
}

impl Entry {
    fn parse(line: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(line.trim()).ok()?;
        let object = value.as_object()?;
        let string = |key: &str| object.get(key).and_then(Value::as_str).map(str::to_owned);
        let message = match object.get("type").and_then(Value::as_str) {
            Some("message") => object.get("message").and_then(Value::as_object).and_then(|m| {
                let role = m.get("role").and_then(Value::as_str)?.to_owned();
                let text = match m.get("content")? {
                    // pi types a user message's content as a string or blocks; replies are
                    // blocks, as Plannotator's pi extension reads them.
                    Value::String(text) if role == "user" => text.clone(),
                    Value::Array(blocks) => blocks
                        .iter()
                        .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                        .filter_map(|b| b.get("text").and_then(Value::as_str))
                        .collect::<Vec<_>>()
                        .join("\n"),
                    _ => return None,
                };
                Some((role, text))
            }),
            Some("custom_message") => skill_prompt(object).map(|text| ("user".to_owned(), text)),
            _ => None,
        };
        Some(Self {
            id: string("id"),
            parent: string("parentId"),
            message,
            timestamp: object.get("timestamp").and_then(iso_timestamp),
        })
    }
}

/// The command typed for an Oh My Pi `/skill:` prompt. OMP stores the skill's expanded body as
/// a `custom_message` with `customType` `skill-prompt`; its `details` keep the draft as typed
/// (`prompt`, since OMP added inline skill chips) and the skill's `name` and `args`.
fn skill_prompt(entry: &serde_json::Map<String, Value>) -> Option<String> {
    if entry.get("customType").and_then(Value::as_str) != Some("skill-prompt") {
        return None;
    }
    let details = entry.get("details")?;
    let field = |key: &str| details.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    if let Some(prompt) = field("prompt") {
        return Some(prompt.to_owned());
    }
    let name = field("name")?;
    Some(match field("args") {
        Some(args) => format!("/skill:{name} {args}"),
        None => format!("/skill:{name}"),
    })
}

/// Timestamps as ISO 8601: strings pass through, numbers are Unix milliseconds.
fn iso_timestamp(value: &Value) -> Option<String> {
    match value {
        Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
        Value::Number(n) => n
            .as_f64()
            .filter(|f| f.is_finite() && *f >= 0.0)
            .map(|ms| crate::time::iso_from_unix_ms(ms as u64)),
        _ => None,
    }
}

/// Messages on the active branch, newest first, through the `n`th newest reply. The branch
/// is the `parentId` chain from the newest entry with an id to the root — what pi's own
/// `getBranch()` returns; entries orphaned by a rewind are absent. A chain that cannot be
/// reconstructed (missing parent, cycle) yields nothing rather than the wrong messages.
pub fn parse_messages(jsonl: &str, n: usize) -> Vec<Message> {
    let entries = parse_entries(jsonl);
    let Some(active) = active_branch(&entries) else { return Vec::new() };
    messages_on_branch(&entries, n, &active)
}

/// Messages on the branch a running pi stands on, newest first, through the `n`th newest
/// reply. pi moves its leaf in memory when you navigate with `/tree` and writes nothing,
/// so the newest entry on disk can be on another branch; its registry entry records the
/// `leaf` and the newest entry (`tip`) it had at the time. While the newest entry on disk
/// is still `tip`, the branch ends at `leaf` (`None`: before the first entry, an empty
/// branch). Once pi has appended, the newest entry wins as in [`parse_messages`]: every
/// append moves pi's leaf to the new entry. An unknown leaf or an unreconstructable chain
/// yields nothing rather than another branch.
pub fn parse_messages_at(jsonl: &str, n: usize, tip: &str, leaf: Option<&str>) -> Vec<Message> {
    let entries = parse_entries(jsonl);
    let newest = entries.iter().rev().find(|e| e.id.is_some());
    let start = if newest.and_then(|e| e.id.as_deref()) == Some(tip) {
        leaf.and_then(|leaf| entries.iter().rev().find(|e| e.id.as_deref() == Some(leaf)))
    } else {
        newest
    };
    let Some(branch) = start.and_then(|start| branch_from_entry(&entries, start)) else { return Vec::new() };
    messages_on_branch(&entries, n, &branch)
}

/// Whether any entry, on any branch, is an assistant message with text: a session that has
/// replied before is not new, even where the branch it stands on has no reply.
pub fn has_reply(jsonl: &str) -> bool {
    parse_entries(jsonl).iter().any(|e| {
        e.message.as_ref().is_some_and(|(role, text)| role == "assistant" && !text.trim().is_empty())
    })
}

fn parse_entries(jsonl: &str) -> Vec<Entry> {
    jsonl.lines().filter_map(Entry::parse).collect()
}

fn messages_on_branch(
    entries: &[Entry],
    n: usize,
    active: &std::collections::HashSet<String>,
) -> Vec<Message> {
    let messages =
        entries.iter().rev().filter(|e| e.id.as_ref().is_some_and(|i| active.contains(i))).filter_map(|e| {
            let (role, text) = e.message.as_ref()?;
            let (role, text) = match role.as_str() {
                "assistant" => (Role::Assistant, text.clone()),
                "user" => (Role::Human, typed_prompt(text)),
                _ => return None,
            };
            (!text.trim().is_empty()).then(|| Message {
                id: e.id.clone().unwrap_or_default(),
                role,
                text,
                at: e.timestamp.clone(),
            })
        });
    crate::through_replies(messages, n)
}

/// A user message as typed. pi expands `/skill:name args` into the skill's whole body in a
/// `<skill name="…" location="…">` element, closed on a line of its own and followed by the
/// arguments; that reads back as the command. Anything else is the prompt as written. (Tool
/// results and shell commands have roles of their own and never get here; a prompt template
/// is stored expanded, with nothing left of the command.)
fn typed_prompt(text: &str) -> String {
    let skill = text
        .trim_start()
        .strip_prefix("<skill name=\"")
        .and_then(|rest| rest.split_once('"'))
        .and_then(|(name, rest)| rest.split_once("\n</skill>").map(|(_, args)| (name, args.trim())));
    match skill {
        Some((name, "")) => format!("/skill:{name}"),
        Some((name, args)) => format!("/skill:{name} {args}"),
        None => text.to_owned(),
    }
}

fn active_branch(entries: &[Entry]) -> Option<std::collections::HashSet<String>> {
    let newest = entries.iter().rev().find(|e| e.id.is_some())?;
    branch_from_entry(entries, newest)
}

fn branch_from_entry(entries: &[Entry], leaf: &Entry) -> Option<std::collections::HashSet<String>> {
    let by_id: std::collections::HashMap<&str, &Entry> =
        entries.iter().filter_map(|e| e.id.as_deref().map(|i| (i, e))).collect();
    let mut chain = std::collections::HashSet::new();
    let mut current = leaf;
    loop {
        let id = current.id.as_deref()?;
        if !chain.insert(id.to_owned()) {
            return None;
        }
        match current.parent.as_deref() {
            None => return Some(chain),
            Some(parent) => current = *by_id.get(parent)?,
        }
    }
}
