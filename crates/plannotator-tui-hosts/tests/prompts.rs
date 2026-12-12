//! The prompt each reply answers: which human message pairs with which reply, and what
//! every reader yields as a prompt (what was typed, never a tool result or machinery).

#![allow(clippy::expect_used, clippy::indexing_slicing, reason = "tests assert by panicking")]

use plannotator_tui_hosts::{Message, Reply, Role, antigravity, claude, codex, pair_prompts, pi};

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
    assert!(pair_prompts(messages).is_empty());
}
