//! The prompt each reply answers: which human message pairs with which reply, and what
//! every reader yields as a prompt (what was typed, never a tool result or machinery).

#![allow(clippy::expect_used, clippy::indexing_slicing, reason = "tests assert by panicking")]

use plannotator_tui_hosts::{Message, Reply, Role, antigravity, claude, codex, omp, pair_prompts, pi};

fn message(role: Role, text: &str) -> Message {
    Message { id: text.to_owned(), role, text: text.to_owned(), at: None }
}

/// The replies' texts with their prompts, newest first.
fn paired(messages: Vec<Message>) -> Vec<(String, Option<String>)> {
    pair_prompts(messages).into_iter().map(|Reply { message, prompt }| (message.text, prompt)).collect()
}

fn pair(reply: &str, prompt: Option<&str>) -> (String, Option<String>) {
    (reply.to_owned(), prompt.map(str::to_owned))
}

#[test]
fn a_reply_pairs_with_the_nearest_prompt_before_it_and_a_turn_shares_one() {
    use Role::{Assistant, Human};
    // Newest first: a prompt still waiting, then a turn of two replies, then an older turn.
    let messages = vec![
        message(Human, "waiting"),
        message(Assistant, "second reply"),
        message(Assistant, "first reply"),
        message(Human, "question 2"),
        message(Assistant, "answer 1"),
        message(Human, "question 1"),
    ];
    assert_eq!(
        paired(messages),
        [
            pair("second reply", Some("question 2")),
            pair("first reply", Some("question 2")),
            pair("answer 1", Some("question 1")),
        ]
    );
}

#[test]
fn a_reply_with_no_prompt_before_it_has_none() {
    let messages = vec![message(Role::Assistant, "reply"), message(Role::Assistant, "older reply")];
    assert_eq!(paired(messages), [pair("reply", None), pair("older reply", None)]);
}

/// Claude Code lines: a user prompt, a tool result, and an assistant reply.
fn claude_line(uuid: &str, parent: Option<&str>, kind: &str, content: &str) -> String {
    let parent = parent.map_or("null".to_owned(), |p| format!("\"{p}\""));
    let message = if kind == "assistant" {
        format!(r#"{{"id":"msg-{uuid}","role":"assistant","content":[{{"type":"text","text":{content}}}]}}"#)
    } else {
        format!(r#"{{"role":"user","content":{content}}}"#)
    };
    format!(
        r#"{{"parentUuid":{parent},"isSidechain":false,"type":"{kind}","message":{message},"uuid":"{uuid}"}}"#
    )
}

#[test]
fn the_oldest_reply_read_keeps_its_prompt() {
    let transcript = [
        claude_line("u1", None, "user", r#""first question""#),
        claude_line("a1", Some("u1"), "assistant", r#""first answer""#),
        claude_line("u2", Some("a1"), "user", r#""second question""#),
        claude_line("a2", Some("u2"), "assistant", r#""second answer""#),
    ]
    .join("\n");
    let replies = pair_prompts(claude::parse_messages(&transcript, 1));
    assert_eq!(replies.len(), 1, "one reply asked for, one offered");
    assert_eq!(replies[0].prompt.as_deref(), Some("second question"));
    let all = pair_prompts(claude::parse_messages(&transcript, 2));
    assert_eq!(all[1].prompt.as_deref(), Some("first question"));
}

#[test]
fn claude_tool_results_shell_commands_and_interruptions_are_not_the_prompt() {
    let tool_result = r#"[{"type":"tool_result","tool_use_id":"t1","content":"ok"}]"#;
    let transcript = [
        claude_line("u1", None, "user", r#""what does retry.ts do?""#),
        claude_line("r1", Some("u1"), "user", tool_result),
        claude_line("b1", Some("r1"), "user", r#""<bash-input>git status</bash-input>""#),
        claude_line(
            "b2",
            Some("b1"),
            "user",
            r#""<bash-stdout>clean</bash-stdout><bash-stderr></bash-stderr>""#,
        ),
        claude_line(
            "i1",
            Some("b2"),
            "user",
            r#"[{"type":"text","text":"[Request interrupted by user for tool use]"}]"#,
        ),
        claude_line("a1", Some("i1"), "assistant", r#""it retries""#),
    ]
    .join("\n");
    let replies = pair_prompts(claude::parse_messages(&transcript, 5));
    assert_eq!(replies[0].prompt.as_deref(), Some("what does retry.ts do?"));
}

#[test]
fn a_claude_slash_command_reads_as_the_command_typed() {
    let command = r#""<command-message>review is running…</command-message>\n<command-name>/review</command-name>\n<command-args>src/retry.ts</command-args>""#;
    let transcript = [
        claude_line("u1", None, "user", r#""older prompt""#),
        claude_line("c1", Some("u1"), "user", command),
        claude_line("a1", Some("c1"), "assistant", r#""reviewed""#),
    ]
    .join("\n");
    let replies = pair_prompts(claude::parse_messages(&transcript, 5));
    assert_eq!(replies[0].prompt.as_deref(), Some("/review src/retry.ts"));
}

fn codex_files(lines: &[&str]) -> Vec<String> {
    vec![lines.join("\n")]
}

#[test]
fn codex_prompts_are_what_was_typed_not_the_context_it_adds() {
    let files = codex_files(&[
        r#"{"type":"event_msg","payload":{"type":"task_started"}}"#,
        r##"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"# AGENTS.md instructions for /w\n\n<INSTRUCTIONS>be brief</INSTRUCTIONS>"}]}}"##,
        r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>\n  <cwd>/w</cwd>\n</environment_context>"}]}}"#,
        r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"why 500 ms?"}]}}"#,
        r#"{"type":"event_msg","payload":{"type":"user_message","message":"why 500 ms?","images":[]}}"#,
        r#"{"type":"response_item","payload":{"type":"message","role":"assistant","id":"m1","content":[{"type":"output_text","text":"a guess"}]}}"#,
    ]);
    let replies = pair_prompts(codex::parse_messages(&files, 5));
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].prompt.as_deref(), Some("why 500 ms?"));
    let humans = codex::parse_messages(&files, 5).into_iter().filter(|m| m.role == Role::Human).count();
    assert_eq!(humans, 1, "the event is the prompt; the item that repeats it is not read again");
}

#[test]
fn a_codex_rollout_without_prompt_events_reads_the_typed_items() {
    let files = codex_files(&[
        r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>\n</environment_context>"}]}}"#,
        r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"why 500 ms?"}]}}"#,
        r#"{"type":"response_item","payload":{"type":"message","role":"assistant","id":"m1","content":[{"type":"output_text","text":"a guess"}]}}"#,
    ]);
    let replies = pair_prompts(codex::parse_messages(&files, 5));
    assert_eq!(replies[0].prompt.as_deref(), Some("why 500 ms?"));
}

#[test]
fn an_antigravity_prompt_is_the_request_without_its_metadata() {
    let transcript = [
        r#"{"step_index":0,"type":"USER_INPUT","content":"<USER_REQUEST>\nFix the video settings.\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nThe current local time is: 2026-10-21T15:00:34+09:00.\n</ADDITIONAL_METADATA>"}"#,
        r#"{"step_index":1,"type":"PLANNER_RESPONSE","content":"Done."}"#,
    ]
    .join("\n");
    let replies = pair_prompts(antigravity::parse_messages(&transcript, 5));
    assert_eq!(replies[0].prompt.as_deref(), Some("Fix the video settings."));
}

#[test]
fn a_pi_skill_reads_as_the_command_typed_and_tool_results_are_not_prompts() {
    let header =
        r#"{"type":"session","version":3,"id":"s","timestamp":"2026-08-28T17:26:24.740Z","cwd":"/w"}"#;
    let skill = r#"{"type":"message","id":"u1","parentId":null,"message":{"role":"user","content":[{"type":"text","text":"<skill name=\"review\" location=\"/skills/review/SKILL.md\">\nReferences are relative to /skills/review.\n\nReview carefully.\n</skill>\n\nsrc/retry.ts"}]}}"#;
    let call = r#"{"type":"message","id":"a1","parentId":"u1","message":{"role":"assistant","content":[{"type":"toolCall","id":"c1","name":"read","arguments":{}}]}}"#;
    let result = r#"{"type":"message","id":"r1","parentId":"a1","message":{"role":"toolResult","toolCallId":"c1","content":[{"type":"text","text":"file text"}]}}"#;
    let reply = r#"{"type":"message","id":"a2","parentId":"r1","message":{"role":"assistant","content":[{"type":"text","text":"looks fine"}]}}"#;
    let transcript = [header, skill, call, result, reply].join("\n");
    let replies = pair_prompts(pi::parse_messages(&transcript, 5));
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].prompt.as_deref(), Some("/skill:review src/retry.ts"));
}

#[test]
fn n_counts_replies_only_and_stops_at_the_oldest_replys_prompt() {
    // Newest last in the file: an older turn, then one turn of three replies.
    let transcript = [
        claude_line("u1", None, "user", r#""older question""#),
        claude_line("a1", Some("u1"), "assistant", r#""older answer""#),
        claude_line("u2", Some("a1"), "user", r#""question""#),
        claude_line("a2", Some("u2"), "assistant", r#""reply 1""#),
        claude_line("a3", Some("a2"), "assistant", r#""reply 2""#),
        claude_line("a4", Some("a3"), "assistant", r#""reply 3""#),
    ]
    .join("\n");
    let texts = |n| claude::parse_messages(&transcript, n).into_iter().map(|m| m.text).collect::<Vec<_>>();
    // Two replies: the third reply of the turn is skipped on the way to the turn's prompt.
    assert_eq!(texts(2), ["reply 3", "reply 2", "question"]);
    assert_eq!(texts(3), ["reply 3", "reply 2", "reply 1", "question"]);
    assert_eq!(texts(4), ["reply 3", "reply 2", "reply 1", "question", "older answer", "older question"]);
    assert_eq!(pair_prompts(claude::parse_messages(&transcript, 2)).len(), 2);
}

#[test]
fn a_session_that_starts_mid_turn_or_holds_only_prompts_pairs_what_it_can() {
    let mid_turn = [
        claude_line("a1", None, "assistant", r#""carried over""#),
        claude_line("u1", Some("a1"), "user", r#""question""#),
        claude_line("a2", Some("u1"), "assistant", r#""answer""#),
    ]
    .join("\n");
    assert_eq!(
        paired(claude::parse_messages(&mid_turn, 5)),
        [pair("answer", Some("question")), pair("carried over", None)]
    );
    // The oldest reply asked for has no prompt before it: everything is read, nothing invented.
    assert_eq!(paired(claude::parse_messages(&mid_turn, 2)), paired(claude::parse_messages(&mid_turn, 5)));

    let prompts_only =
        [claude_line("u1", None, "user", r#""first""#), claude_line("u2", Some("u1"), "user", r#""second""#)]
            .join("\n");
    let messages = claude::parse_messages(&prompts_only, 1);
    assert_eq!(messages.len(), 2, "no reply yet: the prompts are all there is");
    assert!(pair_prompts(messages).is_empty(), "no reply: nothing to pick");
}

/// A Claude Code session in the shape Claude Code 2.x writes, one entry per element:
/// `(type, isMeta, content)`. Each entry's parent is the one before it.
fn claude_session(entries: &[(&str, bool, serde_json::Value)]) -> String {
    let mut parent: Option<String> = None;
    entries
        .iter()
        .enumerate()
        .map(|(index, (kind, meta, content))| {
            let uuid = format!("6f1c2a{index:02}-4b7e-4d21-9a3c-0e5d8b7f1a{index:02}");
            let message = if *kind == "assistant" {
                serde_json::json!({
                    "id": format!("msg_01Hk{index:02}"), "type": "message", "role": "assistant",
                    "model": "claude-opus-4-5", "content": content, "stop_reason": null,
                })
            } else {
                serde_json::json!({ "role": "user", "content": content })
            };
            let mut line = serde_json::json!({
                "parentUuid": parent, "isSidechain": false, "userType": "external",
                "cwd": "/Users/dev/src/webhook-relay", "sessionId": "2b9e41d0-7c3a-4f5e-8d16-a0c4e7b3f952",
                "version": "2.1.112", "gitBranch": "main", "type": kind, "message": message,
                "uuid": uuid, "timestamp": format!("2026-12-11T14:{index:02}:05.118Z"),
            });
            if *meta {
                line["isMeta"] = serde_json::Value::Bool(true);
            }
            parent = Some(uuid);
            line.to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn said(text: &str) -> serde_json::Value {
    serde_json::json!([{ "type": "text", "text": text }])
}

#[test]
fn claude_code_machinery_around_prompts_is_never_the_prompt() {
    use serde_json::json;
    const CAVEAT: &str = "<local-command-caveat>Caveat: The messages below were generated by the user while running local commands. DO NOT respond to these messages or otherwise consider them in your response unless the user explicitly asks you to.</local-command-caveat>";
    let transcript = claude_session(&[
        // A typed prompt and its answer.
        ("user", false, json!("Why does sendWebhook drop events on a 502?")),
        ("assistant", false, said("It never retries: the first failure goes to the dead-letter table.")),
        // `/model`, a local command: caveat, command, and its output.
        ("user", true, json!(CAVEAT)),
        (
            "user",
            false,
            json!(
                "<command-name>/model</command-name>\n            <command-message>model</command-message>\n            <command-args></command-args>"
            ),
        ),
        ("user", false, json!("<local-command-stdout>Set model to opus</local-command-stdout>")),
        // `!git status`, bash mode: caveat, input, and output in one entry.
        ("user", true, json!(CAVEAT)),
        ("user", false, json!("<bash-input>git status</bash-input>")),
        (
            "user",
            false,
            json!(
                "<bash-stdout>On branch main\nnothing to commit, working tree clean</bash-stdout><bash-stderr></bash-stderr>"
            ),
        ),
        // `/review src/retry.ts`, a custom command: the command, then its expansion as meta.
        (
            "user",
            false,
            json!(
                "<command-message>review</command-message>\n<command-name>/review</command-name>\n<command-args>src/retry.ts</command-args>"
            ),
        ),
        ("user", true, said("Review the file below for error handling.\n\nARGUMENTS: src/retry.ts")),
        ("assistant", false, said("`retryWithBackoff` swallows the last error.")),
        // A prompt cut short, and the interruption marker.
        ("user", false, json!("Now fix it and add a test.")),
        (
            "assistant",
            false,
            json!([{ "type": "tool_use", "id": "toolu_01Edit", "name": "Edit", "input": {} }]),
        ),
        (
            "user",
            false,
            json!([{ "type": "tool_result", "tool_use_id": "toolu_01Edit", "content": "File updated." }]),
        ),
        ("user", false, said("[Request interrupted by user for tool use]")),
        ("assistant", false, said("Stopped after the edit; the test is not written yet.")),
    ]);
    assert_eq!(
        paired(claude::parse_messages(&transcript, 5)),
        [
            pair("Stopped after the edit; the test is not written yet.", Some("Now fix it and add a test.")),
            pair("`retryWithBackoff` swallows the last error.", Some("/review src/retry.ts")),
            pair(
                "It never retries: the first failure goes to the dead-letter table.",
                Some("Why does sendWebhook drop events on a 502?")
            ),
        ]
    );
}

#[test]
fn claude_text_blocks_the_harness_adds_beside_a_prompt_are_left_out() {
    use serde_json::json;
    // A skill typed as a command has no slash in its name; a reminder or an editor's context
    // can share the entry with the typed text, as separate text blocks.
    let transcript = claude_session(&[
        (
            "user",
            false,
            json!(
                "<command-message>release-notes</command-message>\n<command-name>release-notes</command-name>\n<skill-format>true</skill-format>"
            ),
        ),
        ("assistant", false, said("Drafted the notes.")),
        (
            "user",
            false,
            json!([
                { "type": "text", "text": "<system-reminder>\nThe user opened src/retry.ts.\n</system-reminder>" },
                { "type": "text", "text": "Shorten the second bullet." },
            ]),
        ),
        ("assistant", false, said("Shortened.")),
    ]);
    assert_eq!(
        paired(claude::parse_messages(&transcript, 5)),
        [
            pair("Shortened.", Some("Shorten the second bullet.")),
            pair("Drafted the notes.", Some("/release-notes"))
        ]
    );
}

#[test]
fn a_claude_prompt_that_opens_with_markup_is_still_the_prompt() {
    use serde_json::json;
    // Pasted HTML, a Vue component or an XML file can open a typed prompt; the harness's own
    // tags (an editor's open file, a background task's notice) still are not prompts.
    const VUE: &str = "<template>\n  <p>{{ count }}</p>\n</template>\n\nWhy does count not update?";
    let transcript = claude_session(&[
        ("user", false, json!("<div class=\"row\"><span>Total</span></div>\n\nWhy is Total not centered?")),
        ("assistant", false, said("The row is not a flex container.")),
        (
            "user",
            false,
            json!([
                { "type": "text", "text": "<ide_opened_file>The user opened the file src/Counter.vue in the IDE.</ide_opened_file>" },
                { "type": "text", "text": VUE },
            ]),
        ),
        ("assistant", false, said("`count` is not a ref.")),
        ("user", false, json!("<task-notification>\n<status>completed</status>\n</task-notification>")),
        ("assistant", false, said("The build finished.")),
    ]);
    assert_eq!(
        paired(claude::parse_messages(&transcript, 5)),
        [
            pair("The build finished.", Some(VUE)),
            pair("`count` is not a ref.", Some(VUE)),
            pair(
                "The row is not a flex container.",
                Some("<div class=\"row\"><span>Total</span></div>\n\nWhy is Total not centered?")
            ),
        ]
    );
}

/// pi entry lines (session format v3), each the child of the one before it.
fn pi_session(header: &str, entries: &[serde_json::Value]) -> String {
    let mut parent: Option<String> = None;
    let mut lines = vec![header.to_owned()];
    for (index, entry) in entries.iter().enumerate() {
        let id = format!("{:08x}", 0x5e1d_a000 + index);
        let mut line = entry.clone();
        line["id"] = serde_json::json!(id);
        line["parentId"] = serde_json::json!(parent);
        line["timestamp"] = serde_json::json!(format!("2026-12-11T15:{index:02}:41.002Z"));
        lines.push(line.to_string());
        parent = Some(id);
    }
    lines.join("\n")
}

fn pi_message(role: &str, content: serde_json::Value) -> serde_json::Value {
    let mut entry = serde_json::json!({ "type": "message", "message": { "role": role, "timestamp": 1_797_000_000_000_u64 } });
    entry["message"]["content"] = content;
    entry
}

#[test]
fn a_pi_skill_command_template_and_shell_command_read_as_pi_writes_them() {
    use serde_json::json;
    let header = r#"{"type":"session","version":3,"id":"019b0c3e-6a1f-7d42-9e8b-2c5f0a7d3e19","timestamp":"2026-12-11T15:00:00.000Z","cwd":"/home/dev/webhook-relay"}"#;
    // `/skill:changelog Unreleased` as pi's `_expandSkillCommand` stores it.
    let skill = "<skill name=\"changelog\" location=\"/home/dev/.pi/agent/skills/changelog/SKILL.md\">\nReferences are relative to /home/dev/.pi/agent/skills/changelog.\n\n# Changelog entries\n\nOne bullet per change; close with </skill> only at the end.\n</skill>\n\nUnreleased";
    let transcript = pi_session(
        header,
        &[
            pi_message("user", json!([{ "type": "text", "text": skill }])),
            pi_message(
                "assistant",
                json!([{ "type": "text", "text": "Added one bullet under Unreleased." }]),
            ),
            // `!git diff --stat`: a role of its own.
            json!({ "type": "message", "message": { "role": "bashExecution", "command": "git diff --stat", "output": " CHANGELOG.md | 2 ++", "exitCode": 0, "cancelled": false, "truncated": false, "timestamp": 1_797_000_000_000_u64 } }),
            // An older file can hold a user message whose content is a plain string.
            pi_message("user", json!("Mention the new setting too.")),
            pi_message(
                "assistant",
                json!([{ "type": "text", "text": "Done: `WEBHOOK_RETRY_BASE_MS` is named." }]),
            ),
        ],
    );
    assert_eq!(
        paired(pi::parse_messages(&transcript, 5)),
        [
            pair("Done: `WEBHOOK_RETRY_BASE_MS` is named.", Some("Mention the new setting too.")),
            pair("Added one bullet under Unreleased.", Some("/skill:changelog Unreleased")),
        ]
    );
}

#[test]
fn an_oh_my_pi_skill_prompt_reads_as_the_command_typed() {
    use serde_json::json;
    // OMP puts a fixed-width title line before the session header.
    let title = r#"{"type":"title","v":1,"title":"Webhook retries","source":"auto","updatedAt":"2026-12-11T15:00:00.000Z","pad":"    "}"#;
    let header = format!(
        "{title}\n{}",
        r#"{"type":"session","version":3,"id":"019b0c41-2d7e-7a90-b3c4-5e6f7a8b9c0d","timestamp":"2026-12-11T15:00:00.000Z","cwd":"/home/dev/webhook-relay"}"#
    );
    let body = "[IMPORTANT: User invoked the \"review\" skill; follow its instructions. Full skill below.]\n\nCheck error handling first.\n\n---\n\n[Skill directory: /home/dev/.omp/agent/skills/review]\nResolve relative paths in this skill against this absolute directory.\nUser: src/retry.ts";
    let skill = |details: serde_json::Value| json!({ "type": "custom_message", "customType": "skill-prompt", "content": body, "display": true, "details": details, "attribution": "user" });
    let transcript = pi_session(
        &header,
        &[
            pi_message("user", json!([{ "type": "text", "text": "Why does sendWebhook drop events?" }])),
            pi_message("assistant", json!([{ "type": "text", "text": "It never retries." }])),
            skill(
                json!({ "name": "review", "path": "/home/dev/.omp/agent/skills/review/SKILL.md", "args": "src/retry.ts", "prompt": "/skill:review src/retry.ts", "lineCount": 9 }),
            ),
            pi_message(
                "assistant",
                json!([{ "type": "text", "text": "`retryWithBackoff` swallows the last error." }]),
            ),
            // Sessions recorded before OMP kept the draft have only the name and arguments.
            skill(
                json!({ "name": "review", "path": "/home/dev/.omp/agent/skills/review/SKILL.md", "args": "src/delivery.ts", "lineCount": 9 }),
            ),
            pi_message("assistant", json!([{ "type": "text", "text": "`sendWebhook` is fine." }])),
            // Any other custom message is the agent's or an extension's, never a prompt.
            json!({ "type": "custom_message", "customType": "todo-reminder", "content": "3 todos open", "display": false, "attribution": "agent" }),
            pi_message("assistant", json!([{ "type": "text", "text": "Both files reviewed." }])),
        ],
    );
    assert_eq!(
        paired(omp::parse_messages(&transcript, 5)),
        [
            pair("Both files reviewed.", Some("/skill:review src/delivery.ts")),
            pair("`sendWebhook` is fine.", Some("/skill:review src/delivery.ts")),
            pair("`retryWithBackoff` swallows the last error.", Some("/skill:review src/retry.ts")),
            pair("It never retries.", Some("Why does sendWebhook drop events?")),
        ]
    );
}

/// Codex rollout lines with a timestamp each, in file order.
fn codex_rollout(items: &[serde_json::Value]) -> Vec<String> {
    let lines: Vec<String> = items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let mut line = item.clone();
            line["timestamp"] = serde_json::json!(format!("2026-12-11T16:{index:02}:12.408Z"));
            line.to_string()
        })
        .collect();
    vec![lines.join("\n")]
}

fn codex_item(role: &str, blocks: &[(&str, &str)]) -> serde_json::Value {
    let content: Vec<serde_json::Value> =
        blocks.iter().map(|(kind, text)| serde_json::json!({ "type": kind, "text": text })).collect();
    serde_json::json!({ "type": "response_item", "payload": { "type": "message", "role": role, "content": content } })
}

fn codex_event(payload: serde_json::Value) -> serde_json::Value {
    let mut line = serde_json::json!({ "type": "event_msg" });
    line["payload"] = payload;
    line
}

const CODEX_AGENTS: &str = "# AGENTS.md instructions for /home/dev/webhook-relay\n\n<INSTRUCTIONS>\nRun `npm test` before you finish.\n</INSTRUCTIONS>";
const CODEX_ENV: &str = "<environment_context>\n  <cwd>/home/dev/webhook-relay</cwd>\n  <shell>zsh</shell>\n</environment_context>";
const CODEX_IDE: &str = "# Context from my IDE setup:\n\n## Active file: src/delivery.ts\n\n## My request for Codex:\nWhy 500 ms as the base delay? [Image #1]";

#[test]
fn a_legacy_codex_rollout_reads_the_user_message_event_without_ide_context() {
    use serde_json::json;
    let files = codex_rollout(&[
        json!({ "type": "session_meta", "payload": { "id": "019b0c52-8e1f-7a3d-b6c2-4d5e6f7a8b9c", "cwd": "/home/dev/webhook-relay", "originator": "codex_cli_rs", "cli_version": "0.146.0" } }),
        codex_event(json!({ "type": "task_started", "turn_id": "1", "model_context_window": 272_000 })),
        codex_item(
            "developer",
            &[(
                "input_text",
                "<permissions instructions>\nFilesystem sandboxing: workspace-write.\n</permissions instructions>",
            )],
        ),
        // Context of one role is merged into one item.
        codex_item("user", &[("input_text", CODEX_AGENTS), ("input_text", CODEX_ENV)]),
        // The typed prompt, an image attached: label, image, label.
        json!({ "type": "response_item", "payload": { "type": "message", "role": "user", "content": [
            { "type": "input_text", "text": CODEX_IDE },
            { "type": "input_text", "text": "<image name=[Image #1] path=\"/home/dev/shot.png\">" },
            { "type": "input_image", "image_url": "data:image/png;base64,iVBORw0KGgo=", "detail": "high" },
            { "type": "input_text", "text": "</image>" },
        ] } }),
        codex_event(
            json!({ "type": "user_message", "message": CODEX_IDE, "images": [], "local_images": ["/home/dev/shot.png"], "text_elements": [] }),
        ),
        codex_item("assistant", &[("output_text", "500 ms was a default, not a measured choice.")]),
        codex_event(
            json!({ "type": "task_complete", "turn_id": "1", "last_agent_message": "500 ms was a default." }),
        ),
    ]);
    let messages = codex::parse_messages(&files, 5);
    assert_eq!(messages.iter().filter(|m| m.role == Role::Human).count(), 1, "one prompt, read once");
    assert_eq!(
        paired(messages),
        [pair(
            "500 ms was a default, not a measured choice.",
            Some("Why 500 ms as the base delay? [Image #1]")
        )]
    );
}

#[test]
fn a_paginated_codex_rollout_reads_the_completed_user_message_item() {
    use serde_json::json;
    let files = codex_rollout(&[
        json!({ "type": "session_meta", "payload": { "id": "019b0c55-1a2b-7c3d-8e4f-5a6b7c8d9e0f", "cwd": "/home/dev/webhook-relay", "originator": "codex-tui", "cli_version": "0.177.3", "history_mode": "paginated" } }),
        codex_event(json!({ "type": "task_started", "turn_id": "t1", "model_context_window": 272_000 })),
        codex_item("user", &[("input_text", CODEX_AGENTS), ("input_text", CODEX_ENV)]),
        codex_item("user", &[("input_text", "Add retries to sendWebhook: at most 5 attempts.")]),
        codex_event(
            json!({ "type": "item_completed", "thread_id": "019b0c55-1a2b-7c3d-8e4f-5a6b7c8d9e0f", "turn_id": "t1",
            "item": { "type": "UserMessage", "id": "item_1", "content": [{ "type": "text", "text": "Add retries to sendWebhook: at most 5 attempts.", "text_elements": [] }] },
            "started_at_ms": 1_797_008_400_000_u64, "completed_at_ms": 1_797_008_400_000_u64 }),
        ),
        codex_item("assistant", &[("output_text", "Retries are in, with exponential backoff.")]),
        codex_event(json!({ "type": "task_complete", "turn_id": "t1" })),
        codex_event(json!({ "type": "task_started", "turn_id": "t2", "model_context_window": 272_000 })),
        // `!npm test` writes a shell item and no prompt event.
        codex_item(
            "user",
            &[(
                "input_text",
                "<user_shell_command>\n<command>\nnpm test\n</command>\n<result>\nExit code: 0\n</result>\n</user_shell_command>",
            )],
        ),
        codex_item("user", &[("input_text", "Now pin the jitter in the tests.")]),
        codex_event(
            json!({ "type": "item_completed", "thread_id": "019b0c55-1a2b-7c3d-8e4f-5a6b7c8d9e0f", "turn_id": "t2",
            "item": { "type": "UserMessage", "id": "item_2", "content": [{ "type": "text", "text": "Now pin the jitter in the tests.", "text_elements": [] }] } }),
        ),
        codex_item("assistant", &[("output_text", "The tests pass `() => 0.5` as the random source.")]),
        codex_event(json!({ "type": "task_complete", "turn_id": "t2" })),
    ]);
    let messages = codex::parse_messages(&files, 5);
    assert_eq!(messages.iter().filter(|m| m.role == Role::Human).count(), 2, "each prompt read once");
    assert_eq!(
        paired(messages),
        [
            pair(
                "The tests pass `() => 0.5` as the random source.",
                Some("Now pin the jitter in the tests.")
            ),
            pair(
                "Retries are in, with exponential backoff.",
                Some("Add retries to sendWebhook: at most 5 attempts.")
            ),
        ]
    );
}

#[test]
fn a_codex_rollout_without_prompt_events_skips_every_kind_of_context_item() {
    let files = codex_rollout(&[
        codex_item("user", &[("input_text", "<user_instructions>\n\nBe brief.\n\n</user_instructions>")]),
        codex_item("user", &[("input_text", "Review src/retry.ts.")]),
        codex_item(
            "user",
            &[(
                "input_text",
                "<skill>\n<name>review</name>\n<path>/home/dev/.codex/skills/review/SKILL.md</path>\nCheck errors.\n</skill>",
            )],
        ),
        codex_item("assistant", &[("output_text", "Found one issue.")]),
        codex_item(
            "user",
            &[(
                "input_text",
                "<user_action>\n  <context>User initiated a review task.</context>\n</user_action>",
            )],
        ),
        codex_item(
            "user",
            &[(
                "input_text",
                "<turn_aborted>\nThe user interrupted the previous turn on purpose.\n</turn_aborted>",
            )],
        ),
        codex_item("assistant", &[("output_text", "Stopped.")]),
    ]);
    assert_eq!(
        paired(codex::parse_messages(&files, 5)),
        [
            pair("Stopped.", Some("Review src/retry.ts.")),
            pair("Found one issue.", Some("Review src/retry.ts."))
        ]
    );
}
