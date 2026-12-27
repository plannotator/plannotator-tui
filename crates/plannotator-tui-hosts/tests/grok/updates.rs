//! `updates.jsonl`. The fixture is a session Grok 1.0.116 wrote, its texts replaced, with an
//! unknown kind of update added.

use plannotator_tui_hosts::{Role, grok};

use super::{OLD, fixture_home, pairs, replies};

#[test]
fn replies_come_with_their_prompts_and_without_thinking_tools_or_rewound_turns() {
    let path = grok::find_session_by_id(&fixture_home(), OLD).expect("lookup").expect("fixture");
    let messages = grok::messages(&path, 25).expect("read");
    let newest = messages.first().expect("a message");
    assert_eq!((newest.role, newest.at.as_deref()), (Role::Assistant, Some("2026-12-27T15:56:31.000Z")));
    assert_eq!(
        replies(messages),
        pairs(&[
            // Grok asked itself about the task; the person's last prompt is the one before.
            ("The background task finished.", "Rename it instead"),
            ("Renamed it to `journal.md`.", "Rename it instead"),
            // "Delete it" and its reply were rewound.
            ("The largest is `notes.md`.", "Which is the largest?"),
            ("There are:\n\n- three files\n- one folder", "Count them for me"),
            ("Counting them now.", "Count them for me"),
            ("Run `ls`.\n\nAdd `-a` to see **hidden** files.", "How do I list the files here?"),
        ])
    );
    assert_eq!(
        replies(grok::messages(&path, 3).expect("read")).last(),
        pairs(&[("The largest is `notes.md`.", "Which is the largest?")]).last(),
        "the oldest reply asked for keeps its prompt"
    );
}

fn read(lines: &[&str]) -> Vec<(String, Option<String>)> {
    let dir = std::env::temp_dir().join(format!("grok lines {}-{}", std::process::id(), lines.len()));
    std::fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("updates.jsonl");
    std::fs::write(&path, lines.join("\n")).expect("updates");
    let read = replies(grok::messages(&path, 25).expect("read"));
    std::fs::remove_dir_all(dir).expect("cleanup");
    read
}

#[test]
fn chunks_in_a_row_are_one_message_and_a_cut_last_line_is_skipped() {
    let read = read(&[
        r#"{"params":{"update":{"sessionUpdate":"user_message_chunk","content":{"type":"text","text":"look at "},"_meta":{"promptIndex":0}}}}"#,
        r#"{"params":{"update":{"sessionUpdate":"user_message_chunk","content":{"type":"image","data":"AA"},"_meta":{"promptIndex":0}}}}"#,
        r#"{"params":{"update":{"sessionUpdate":"user_message_chunk","content":{"type":"text","text":"this"},"_meta":{"promptIndex":0}}}}"#,
        r#"{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"half "}}"#,
        r#"{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"and half"}}"#,
        r#"{"params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"te"#,
    ]);
    assert_eq!(read, pairs(&[("half and half", "look at this")]));
}

#[test]
fn an_expanded_prompt_reads_as_it_was_typed() {
    let read = read(&[
        r#"{"params":{"update":{"sessionUpdate":"user_message_chunk","content":{"type":"text","text":"<skill>long</skill>","_meta":{"displayText":"/review src"}},"_meta":{"promptIndex":0}}}}"#,
        r#"{"params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"reviewed"}}}}"#,
        r#"{"params":{"update":{"sessionUpdate":"user_message_chunk","content":{"type":"text","text":"<fork-context>earlier</fork-context>\n\ngo on"},"_meta":{"promptIndex":1}}}}"#,
        r#"{"params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"went on"}}}}"#,
    ]);
    assert_eq!(read, pairs(&[("went on", "go on"), ("reviewed", "/review src")]));
}

/// As `persist_synthetic_user_message_with_model` in Grok's source writes them: the framed text
/// with what was typed beside it, then its images.
#[test]
fn messages_typed_while_grok_works_stay_apart() {
    let read = read(&[
        r#"{"params":{"update":{"sessionUpdate":"user_message_chunk","content":{"type":"text","text":"fix it"},"_meta":{"promptIndex":0}}}}"#,
        r#"{"params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"on it"}}}}"#,
        r#"{"params":{"update":{"sessionUpdate":"user_message_chunk","content":{"type":"text","text":"<user_query>use tabs</user_query>","_meta":{"displayText":"use tabs"}},"_meta":{"modelId":"m","interjection":true}}}}"#,
        r#"{"params":{"update":{"sessionUpdate":"user_message_chunk","content":{"type":"text","text":"<user_query>skip the docs</user_query>","_meta":{"displayText":"skip the docs"}},"_meta":{"modelId":"m","interjection":true}}}}"#,
        r#"{"params":{"update":{"sessionUpdate":"user_message_chunk","content":{"type":"image","data":"AA"},"_meta":{"modelId":"m","interjection":true}}}}"#,
        r#"{"params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"done"}}}}"#,
    ]);
    assert_eq!(read, pairs(&[("done", "skip the docs"), ("on it", "fix it")]));
}
