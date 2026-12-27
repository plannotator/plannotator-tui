//! Grok Build: `$GROK_HOME`, else `~/.grok`. Two generations keep their sessions there in two
//! formats, and one home can hold both:
//!
//! - Grok 1: `sessions/<folder>/<session id>/updates.jsonl`, one JSON update per line, with a
//!   `summary.json` beside it ([`updates`]). The folder name is the percent-encoded cwd.
//! - Grok 2: `agent-host/sessions/<session id>/session.sqlite`, protobuf records in `SQLite`,
//!   with a `meta.json` beside it ([`store`]).
//!
//! Grok 2 imports a Grok 1 session under its own id and leaves the old file behind.
//! `active_sessions.json` lists the sessions open in a terminal with their process ids. Both
//! generations export `GROK_SESSION_ID` into the shells they run. `prompt_history.jsonl` holds
//! prompts without replies and is not read. Sources: `docs/decisions.md`, decision 14.

mod store;
mod updates;
mod wire;

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::antigravity::{normalize, percent_decode};
use crate::copilot::ancestor_chain;
use crate::{HostError, Match, Message};

/// The home relative to the user's own.
pub const DEFAULT_HOME: &str = ".grok";
/// The session a shell command runs in.
pub const SESSION_ENV: &str = "GROK_SESSION_ID";
/// `1` in the shells Grok runs. People also set it to an agent's name, so only `1` counts.
pub const AGENT_ENV: &str = "GROK_AGENT";

const UPDATES_FILE: &str = "updates.jsonl";
const STORE_FILE: &str = "session.sqlite";
const ACTIVE_FILE: &str = "active_sessions.json";

/// The Grok 1 sessions, one directory per cwd.
pub fn updates_root(home: &Path) -> PathBuf {
    home.join("sessions")
}

/// The Grok 2 sessions.
pub fn store_root(home: &Path) -> PathBuf {
    home.join("agent-host").join("sessions")
}

/// The messages of the session at `path` (an `updates.jsonl` or a `session.sqlite`), newest
/// first, through the `n`th newest reply and the prompt it answers.
pub fn messages(path: &Path, n: usize) -> Result<Vec<Message>, HostError> {
    if path.extension().is_some_and(|extension| extension == "sqlite") {
        return store::messages(path, n);
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| HostError::NoTranscript(format!("reading {}: {e}", path.display())))?;
    Ok(updates::parse_messages(&text, n))
}

/// The session a transcript belongs to: the directory it is in.
pub fn session_of(path: &Path) -> Option<String> {
    path.parent()?.file_name()?.to_str().map(str::to_owned)
}

/// The transcript of session `id`, in whichever store holds it. A session in both was imported
/// into Grok 2, which has all of it, unless Grok 1 went on with it later.
pub fn find_session_by_id(home: &Path, id: &str) -> Result<Option<PathBuf>, HostError> {
    let id = crate::validate_session_id(id)?;
    let store = Some(store_root(home).join(id).join(STORE_FILE)).filter(|path| path.is_file());
    let updates = subdirectories(&updates_root(home))
        .into_iter()
        .map(|folder| folder.join(id))
        .find(|session| session.is_dir())
        .map(|session| session.join(UPDATES_FILE));
    Ok(match (store, updates) {
        (Some(store), Some(updates)) => {
            let continued = updates::last_write_ms(&updates) > store_updated_ms(&store);
            Some(if continued { updates } else { store })
        }
        (store, updates) => store.or(updates),
    })
}

/// The session of the agent at `start_pid` (or one of its ancestors), when it registered
/// exactly one: [`Match::Session`]. A process that registered several (it keeps the old one
/// after `/new`) is showing one of them, so the newest of those with a reply is a guess; with
/// none registered, so is the newest session started in `cwd` that has a reply.
///
/// The transcript of a registered session may not exist yet.
pub fn find_session(
    home: &Path,
    cwd: &Path,
    process_table: &[(u32, u32)],
    start_pid: u32,
) -> Result<(PathBuf, Match), HostError> {
    let registered = registered_sessions(home, &ancestor_chain(process_table, start_pid));
    if let [id] = registered.as_slice() {
        let path = find_session_by_id(home, id)?.unwrap_or_else(|| unwritten(home, id));
        return Ok((path, Match::Session));
    }
    let mut candidates = Vec::new();
    for id in &registered {
        if let Some(path) = find_session_by_id(home, id)? {
            candidates.push((written_ms(&path), path));
        }
    }
    if candidates.is_empty() {
        candidates = sessions_in(home, cwd);
    }
    candidates.sort_by_key(|(written, _)| std::cmp::Reverse(*written));
    for (_, path) in candidates {
        // An imported session is listed by both stores; read the one that has all of it.
        let path = session_of(&path).map_or(Ok(None), |id| find_session_by_id(home, &id))?.unwrap_or(path);
        if path.is_file() && !store::is_subagent(home, &path) && crate::has_reply(&messages(&path, 1)?) {
            return Ok((path, Match::Cwd));
        }
    }
    Err(HostError::NoTranscript(format!(
        "no Grok session with a reply for {} (looked in {} and {})",
        cwd.display(),
        store_root(home).display(),
        updates_root(home).display()
    )))
}

/// Where the current generation will write session `id`.
fn unwritten(home: &Path, id: &str) -> PathBuf {
    let store = store_root(home);
    if store.is_dir() {
        store.join(id).join(STORE_FILE)
    } else {
        updates_root(home).join(id).join(UPDATES_FILE)
    }
}

/// The ids `active_sessions.json` lists for the first of `pids` it knows.
fn registered_sessions(home: &Path, pids: &[u32]) -> Vec<String> {
    let entries: Vec<Value> = std::fs::read_to_string(home.join(ACTIVE_FILE))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let of = |pid: u32| {
        entries
            .iter()
            .filter(|entry| entry.get("pid").and_then(Value::as_u64) == Some(u64::from(pid)))
            .filter_map(|entry| entry.get("session_id")?.as_str())
            .filter(|id| crate::validate_session_id(id).is_ok())
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    pids.iter().map(|pid| of(*pid)).find(|ids| !ids.is_empty()).unwrap_or_default()
}

/// The visible top-level sessions started in `cwd`, with when each was last written.
fn sessions_in(home: &Path, cwd: &Path) -> Vec<(u64, PathBuf)> {
    let wanted = normalize(&cwd.to_string_lossy());
    let here = |path: &str| normalize(path) == wanted;
    let mut found = Vec::new();
    for session in subdirectories(&store_root(home)) {
        let Some(meta) = json_file(&session.join("meta.json")) else { continue };
        let folder = meta.pointer("/workspacePaths/0").and_then(Value::as_str);
        let archived = meta.get("isArchived").and_then(Value::as_bool).unwrap_or(false);
        if !archived && folder.is_some_and(here) {
            let path = session.join(STORE_FILE);
            found.push((store_updated_ms(&path), path));
        }
    }
    for folder in subdirectories(&updates_root(home)) {
        if !folder_cwd(&folder).is_some_and(|path| here(&path)) {
            continue;
        }
        for session in subdirectories(&folder) {
            let summary = json_file(&session.join("summary.json")).unwrap_or_default();
            let kind = summary.get("session_kind").and_then(Value::as_str).unwrap_or_default();
            let hidden = summary.get("hidden").and_then(Value::as_bool).unwrap_or(false);
            if !hidden && !kind.starts_with("subagent") {
                let path = session.join(UPDATES_FILE);
                found.push((written_ms(&path), path));
            }
        }
    }
    found
}

/// The cwd a Grok 1 folder stands for: its percent-encoded name, or for a cwd too long for
/// that a slug, with the cwd in a `.cwd` file.
fn folder_cwd(folder: &Path) -> Option<String> {
    let name = percent_decode(folder.file_name()?.to_str()?);
    if Path::new(&name).is_absolute() {
        return Some(name);
    }
    Some(std::fs::read_to_string(folder.join(".cwd")).ok()?.trim().to_owned())
}

/// When `path` was last written, Unix milliseconds: what Grok 2 records, else the file's time.
fn written_ms(path: &Path) -> u64 {
    if path.extension().is_some_and(|extension| extension == "sqlite") {
        return store_updated_ms(path);
    }
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |age| age.as_millis() as u64)
}

fn store_updated_ms(store: &Path) -> u64 {
    json_file(&store.with_file_name("meta.json"))
        .and_then(|meta| meta.get("updatedAtMs")?.as_u64())
        .unwrap_or(0)
}

fn json_file(path: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn subdirectories(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut found: Vec<PathBuf> =
        entries.filter_map(Result::ok).map(|entry| entry.path()).filter(|path| path.is_dir()).collect();
    found.sort();
    found
}
