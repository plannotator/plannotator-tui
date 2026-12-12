//! One transcript line, reduced to what rendering and branch-walking need.

use serde_json::Value;

/// Entry types that never render and never carry a prompt.
const SKIPPED_TYPES: [&str; 6] =
    ["progress", "system", "file-history-snapshot", "file-history-delta", "queue-operation", "attachment"];
/// Markers Claude Code writes as user text when a turn or a tool call is cut short, and the
/// notice a hook leaves when it stops one; none of them was typed.
const MARKERS: [&str; 5] = [
    "[Request interrupted",
    "[This turn ended before it finished",
    "[Tool call did not complete",
    "[Tool call interrupted",
    "Operation stopped by hook:",
];

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "each flag mirrors one field of the transcript line")]
pub(crate) struct Entry {
    pub(crate) uuid: Option<String>,
    /// Top-level `id`: Droid's entry identity (Claude uses `uuid`).
    pub(crate) id: Option<String>,
    pub(crate) parent: Option<String>,
    pub(crate) kind: String,
    pub(crate) role: Option<String>,
    pub(crate) message_id: Option<String>,
    /// `text` blocks (or the string content), in order. Thinking and tool blocks are dropped.
    pub(crate) texts: Vec<String>,
    pub(crate) timestamp: Option<String>,
    pub(crate) is_meta: bool,
    pub(crate) is_sidechain: bool,
    pub(crate) hidden: bool,
    pub(crate) is_compact_summary: bool,
}

impl Entry {
    /// Lenient: a line that is not a JSON object is `None`, never an error.
    pub(crate) fn parse(line: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(line.trim()).ok()?;
        let object = value.as_object()?;
        let string = |key: &str| object.get(key).and_then(Value::as_str).map(str::to_owned);
        let flag = |key: &str| object.get(key).and_then(Value::as_bool).unwrap_or(false);
        let message = object.get("message").and_then(Value::as_object);
        let texts = match message.and_then(|m| m.get("content")) {
            Some(Value::String(text)) => vec![text.clone()],
            Some(Value::Array(blocks)) => blocks
                .iter()
                .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|b| b.get("text").and_then(Value::as_str))
                .map(str::to_owned)
                .collect(),
            _ => Vec::new(),
        };
        // Visibility sits on the entry (Claude) or inside `message` (Droid).
        let visibility = object
            .get("visibility")
            .or_else(|| message.and_then(|m| m.get("visibility")))
            .and_then(Value::as_str)
            .map(|v| v.trim().to_ascii_lowercase());
        let hidden = matches!(visibility.as_deref(), Some("llm_only" | "assistant_only" | "hidden"));
        Some(Self {
            uuid: string("uuid"),
            id: string("id"),
            parent: string("parentUuid"),
            kind: string("type").unwrap_or_default(),
            role: message.and_then(|m| m.get("role")).and_then(Value::as_str).map(str::to_owned),
            message_id: message.and_then(|m| m.get("id")).and_then(Value::as_str).map(str::to_owned),
            texts,
            timestamp: string("timestamp"),
            is_meta: flag("isMeta"),
            is_sidechain: flag("isSidechain"),
            hidden,
            is_compact_summary: flag("isCompactSummary"),
        })
    }

    /// The role this entry speaks in: `type`, else `message.role`.
    pub(crate) fn effective_role(&self) -> Option<&str> {
        match self.kind.as_str() {
            "user" | "assistant" => Some(self.kind.as_str()),
            _ => self.role.as_deref(),
        }
    }

    pub(crate) fn is_skipped(&self) -> bool {
        SKIPPED_TYPES.contains(&self.kind.as_str()) || self.hidden || self.is_sidechain
    }

    /// The prompt a human typed, as it reads: a slash command as `/name args`, anything else
    /// as written. `None` for an entry that is not a typed prompt: meta, a compact summary,
    /// machinery, or no text at all (a tool result carries none).
    pub(crate) fn prompt_text(&self) -> Option<String> {
        if self.is_skipped()
            || self.is_meta
            || self.is_compact_summary
            || self.effective_role() != Some("user")
        {
            return None;
        }
        // Claude Code writes a slash command as tags, in either order; the expanded prompt
        // follows as a meta entry.
        let whole = self.texts.join("\n\n");
        let trimmed = whole.trim();
        if trimmed.starts_with("<command-")
            && let Some(name) = tag(trimmed, "command-name")
        {
            let name = if name.starts_with('/') { name.to_owned() } else { format!("/{name}") };
            return Some(match tag(trimmed, "command-args").filter(|args| !args.is_empty()) {
                Some(args) => format!("{name} {args}"),
                None => name,
            });
        }
        // Text blocks the harness adds around a prompt (an IDE's open file or selection, a
        // reminder) are dropped; an entry left with none is not a prompt.
        let typed: Vec<&str> = self
            .texts
            .iter()
            .map(|text| text.trim())
            .filter(|text| !text.is_empty() && !is_machinery(text))
            .collect();
        (!typed.is_empty()).then(|| typed.join("\n\n"))
    }

    pub(crate) fn is_assistant_text(&self) -> bool {
        !self.is_skipped() && self.effective_role() == Some("assistant") && !self.texts.is_empty()
    }
}

/// Whether a user text block is machinery: it opens with a tag Claude Code writes
/// (`<bash-input>`, `<local-command-stdout>`, `<system-reminder>`, `<task-notification>`,
/// `<ide_selection>` and the like), or it is a marker from [`MARKERS`].
///
/// Those tags are lowercase and their names hold a `-` or `_`. HTML's own elements and most
/// XML do not, so a prompt that opens with pasted `<div>`, `<template>` or `<project>` stays a
/// prompt rather than leaving its reply paired with an older one.
fn is_machinery(text: &str) -> bool {
    if MARKERS.iter().any(|marker| text.starts_with(marker)) {
        return true;
    }
    let Some(rest) = text.strip_prefix('<') else { return false };
    if !rest.starts_with(|c: char| c.is_ascii_lowercase()) {
        return false;
    }
    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-')).unwrap_or(rest.len());
    let name = &rest[..end];
    let closed = rest[end..].starts_with(|c: char| c.is_whitespace() || c == '>');
    closed && name.contains(['-', '_'])
}

/// The trimmed text between `<name>` and `</name>`.
fn tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let start = text.find(&open)? + open.len();
    let rest = text.get(start..)?;
    let end = rest.find(&format!("</{name}>"))?;
    rest.get(..end).map(str::trim)
}
