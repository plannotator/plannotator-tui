//! Grok 1's `updates.jsonl`: `params.update` of each line is an update whose `sessionUpdate`
//! names its kind. Text is written once complete, in chunks: chunks in a row are one message,
//! and any other update ends it. `/rewind` removes nothing and appends a `rewind_marker`.
//! Checked against the published source (`xai-org/grok-build`) and sessions 1.0.116 wrote.

use std::path::Path;

use serde_json::Value;

use crate::{Message, Role};

/// Newest-first messages through the `n`th newest reply and the prompt it answers.
pub(super) fn parse_messages(text: &str, n: usize) -> Vec<Message> {
    let mut conversation = Conversation::default();
    for (index, line) in text.lines().enumerate() {
        // Tool output can be megabytes; only these kinds are worth parsing.
        let wanted = ["user_message_chunk", "agent_message_chunk", "rewind_marker"];
        let parsed = wanted
            .iter()
            .any(|kind| line.contains(kind))
            .then(|| serde_json::from_str::<Value>(line).ok())
            .flatten();
        conversation.add(index, parsed.as_ref());
    }
    crate::through_replies(
        conversation.messages.into_iter().rev().filter(|message| !message.text.trim().is_empty()),
        n,
    )
}

/// When Grok last wrote to the file, from its last line.
pub(super) fn last_write_ms(path: &Path) -> u64 {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines().rev().find_map(|line| written_ms(&serde_json::from_str(line).ok()?)).unwrap_or(0)
}

fn written_ms(line: &Value) -> Option<u64> {
    line.pointer("/params/_meta/agentTimestampMs")
        .and_then(Value::as_u64)
        .or_else(|| Some(line.get("timestamp")?.as_u64()?.saturating_mul(1000)))
}

#[derive(Default)]
struct Conversation {
    /// Oldest first.
    messages: Vec<Message>,
    /// For each prompt Grok numbers, in order, how many messages came before it.
    prompts: Vec<usize>,
    /// Whether a prompt with a `promptIndex` was seen; from then on only those are numbered.
    indexed: bool,
    open: Open,
}

/// The message the next chunk may continue.
#[derive(Default, PartialEq)]
enum Open {
    #[default]
    None,
    Reply,
    /// A prompt, with its `promptIndex`, and whether the person wrote it.
    Prompt {
        index: Option<u64>,
        shown: bool,
    },
}

impl Conversation {
    fn add(&mut self, line_number: usize, line: Option<&Value>) {
        // Early versions wrote the update without the envelope.
        let update = line.and_then(|line| line.pointer("/params/update").or(Some(line)));
        let (Some(line), Some(update)) = (line, update) else {
            self.open = Open::None;
            return;
        };
        match update.get("sessionUpdate").and_then(Value::as_str) {
            Some("agent_message_chunk") => {
                let text = update.pointer("/content/text").and_then(Value::as_str).unwrap_or_default();
                let continues = self.open == Open::Reply;
                self.open = Open::Reply;
                self.append(continues, line_number, line, Role::Assistant, text);
            }
            Some("user_message_chunk") if !flag(update, "hostTurn") => {
                self.add_prompt(line_number, line, update);
            }
            Some("rewind_marker") => {
                self.open = Open::None;
                let target = update.get("target_prompt_index").and_then(Value::as_u64);
                let target = target.and_then(|target| usize::try_from(target).ok());
                if let Some((target, &kept)) = target.and_then(|t| Some((t, self.prompts.get(t)?))) {
                    self.messages.truncate(kept);
                    self.prompts.truncate(target);
                }
            }
            _ => self.open = Open::None,
        }
    }

    fn add_prompt(&mut self, line_number: usize, line: &Value, update: &Value) {
        let index = update.pointer("/_meta/promptIndex").and_then(Value::as_u64);
        // Grok sends itself prompts (a background task finished) and hides them from the person;
        // a `!command` is not addressed to the model.
        let shown = !flag(update, "hideFromScrollback")
            && !flag(update, "syntheticPrompt")
            && update.pointer("/content/_meta/bash_command").is_none();
        let continues = matches!(self.open, Open::Prompt { index: open, .. } if open == index);
        if !continues {
            self.indexed |= index.is_some();
            if index.is_some() || !self.indexed {
                self.prompts.push(self.messages.len());
            }
        }
        let continues = continues && self.open == Open::Prompt { index, shown };
        self.open = Open::Prompt { index, shown };
        // Messages typed while Grok works are each written whole, right after one another. An
        // image that came with one follows it without a `displayText`.
        let typed = update.pointer("/content/_meta/displayText");
        let continues = continues && !(typed.is_some() && flag(update, "interjection"));
        if shown {
            // What was typed, when Grok expanded it (a skill, an interjection's frame).
            let text =
                typed.or_else(|| update.pointer("/content/text")).and_then(Value::as_str).unwrap_or_default();
            self.append(continues, line_number, line, Role::Human, &without_inherited_context(text));
        }
    }

    fn append(&mut self, continues: bool, line_number: usize, line: &Value, role: Role, text: &str) {
        if continues && let Some(message) = self.messages.last_mut() {
            message.text.push_str(text);
            return;
        }
        let id = line.pointer("/params/_meta/eventId").and_then(Value::as_str);
        self.messages.push(Message {
            id: id.map_or_else(|| line_number.to_string(), str::to_owned),
            role,
            text: text.to_owned(),
            at: written_ms(line).map(crate::time::iso_from_unix_ms),
        });
    }
}

fn flag(update: &Value, name: &str) -> bool {
    update.get("_meta").and_then(|meta| meta.get(name)).and_then(Value::as_bool).unwrap_or(false)
}

/// `text` without the context a forked or resumed session puts before the prompt; Grok hides
/// it as well.
fn without_inherited_context(text: &str) -> String {
    let mut text = text.to_owned();
    for (open, close) in [("<fork-context>", "</fork-context>"), ("<resume-context>", "</resume-context>")] {
        if let Some(start) = text.find(open)
            && let Some(length) = text.get(start..).and_then(|rest| rest.find(close))
        {
            text.replace_range(start..start + length + close.len(), "");
            text = text.trim_start().to_owned();
        }
    }
    text
}
