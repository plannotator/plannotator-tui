#![allow(clippy::expect_used, reason = "tests assert by panicking")]

use super::*;
use crate::config::Config;
use crate::herdr::context::HerdrContext;

fn env(pane_id: Option<&str>, context: Option<HerdrContext>) -> HerdrEnv {
    HerdrEnv { in_herdr: true, pane_id: pane_id.map(str::to_owned), context, ..HerdrEnv::default() }
}

fn temp_folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("plannotator-tui-launch-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("docs")).expect("temp dir");
    std::fs::write(dir.join("docs/plan.md"), "# plan\n").expect("file");
    dir
}

#[test]
fn human_keybind_opens_the_focused_folder_and_delivers_to_its_agent() {
    let root = temp_folder("keybind");
    let context = HerdrContext {
        focused_pane_id: Some("w1:p1".into()),
        focused_pane_cwd: Some(root.display().to_string()),
        focused_pane_agent: Some("claude".into()),
        workspace_cwd: Some("/elsewhere".into()),
        invocation_source: Some("keybinding".into()),
        ..HerdrContext::default()
    };
    let launch = plan(&env(None, Some(context)), &Config::default(), OpenArgs::default(), Path::new("/"))
        .expect("plans");
    assert_eq!(launch.file, root);
    assert_eq!(launch.cwd, root, "a folder is its own cwd");
    assert_eq!(launch.placement, Placement::Overlay);
    assert_eq!(launch.deliver, Some(Target { pane: "w1:p1".into(), agent: Some("claude".into()) }));
    assert_eq!(
        argv(&launch),
        vec![
            "plugin",
            "pane",
            "open",
            "--plugin",
            "annotate",
            "--entrypoint",
            "doc",
            "--placement",
            "overlay",
            "--focus",
            "--cwd",
            &root.display().to_string(),
            "--env",
            &format!("PLANNOTATOR_TUI_FILE={}", root.display()),
            "--env",
            "PLANNOTATOR_TUI_DELIVER_TO=w1:p1",
            "--env",
            "PLANNOTATOR_TUI_DELIVER_AGENT=claude",
        ]
    );
    std::fs::remove_dir_all(&root).expect("cleanup");
}

#[test]
fn agent_skill_delivers_to_and_splits_beside_the_calling_pane() {
    let root = temp_folder("skill");
    let config = Config::parse("[herdr]\nplacement = \"split\"\n").expect("config");
    let args = OpenArgs { path: Some(PathBuf::from("docs/plan.md")), ..OpenArgs::default() };
    let launch = plan(&env(Some("w2:p4"), None), &config, args, &root).expect("plans");
    assert_eq!(launch.file, root.join("docs/plan.md"), "relative paths resolve against the caller's cwd");
    assert_eq!(launch.cwd, root.join("docs"), "a file's cwd is its folder");
    assert_eq!(launch.deliver, Some(Target { pane: "w2:p4".into(), agent: None }));
    assert_eq!(launch.target_pane.as_deref(), Some("w2:p4"));
    let args = argv(&launch);
    let after_placement: Vec<&str> = args.iter().map(String::as_str).skip(7).take(6).collect();
    assert_eq!(after_placement, ["--placement", "split", "--direction", "right", "--target-pane", "w2:p4"]);
    assert!(args.iter().any(|a| a == "PLANNOTATOR_TUI_DELIVER_TO=w2:p4"));
    assert!(!args.iter().any(|a| a.starts_with("PLANNOTATOR_TUI_DELIVER_AGENT")));
    std::fs::remove_dir_all(&root).expect("cleanup");
}

#[test]
fn mirror_defaults_to_a_split_next_to_the_remote_invoking_pane() {
    let context = HerdrContext {
        focused_pane_id: Some("w2:p4".into()),
        focused_pane_agent: Some("codex".into()),
        invocation_source: Some("mirror".into()),
        ..HerdrContext::default()
    };
    let env = env(None, Some(context));
    let launch = plan(&env, &Config::default(), OpenArgs::default(), Path::new("/"))
        .expect("plans a mirrored document");
    assert_eq!(launch.placement, Placement::Split);
    assert!(argv(&launch).windows(2).any(|pair| pair == ["--target-pane", "w2:p4"]));
    let agent = r#"{"result":{"agent":{"agent":"codex","agent_session":{"kind":"path","value":"/sessions/exact.jsonl"}}}}"#;
    let last = plan_last(&env, &Config::default(), OpenArgs::default(), Path::new("/"), None, Some(agent))
        .expect("plans the same pane's reply");
    assert_eq!(last.placement, Placement::Split);
    assert_eq!(last.target_pane.as_deref(), Some("w2:p4"));
    assert_eq!(last.session, Some(AgentSession::Path("/sessions/exact.jsonl".into())));
}

#[test]
fn explicit_placement_still_wins_over_the_mirror_default() {
    let mut env =
        env(None, Some(HerdrContext { invocation_source: Some("mirror".into()), ..HerdrContext::default() }));
    env.placement = Some("popup".into());
    let launch =
        plan(&env, &Config::default(), OpenArgs::default(), Path::new("/")).expect("environment placement");
    assert_eq!(launch.placement, Placement::Popup);
    let args = OpenArgs { placement: Some(Placement::Overlay), ..OpenArgs::default() };
    let launch = plan(&env, &Config::default(), args, Path::new("/")).expect("explicit argument placement");
    assert_eq!(launch.placement, Placement::Overlay);
}

#[test]
fn ctrl_click_opens_the_linked_file() {
    let root = temp_folder("click");
    // `file:///abs/path` on Unix; `file:///C:/abs/path` on Windows.
    let url = format!(
        "file:///{}/docs/plan.md",
        root.display().to_string().replace('\\', "/").trim_start_matches('/')
    );
    let context = HerdrContext {
        focused_pane_id: Some("w1:p1".into()),
        focused_pane_agent: Some("claude".into()),
        focused_pane_cwd: Some("/should/not/win".into()),
        clicked_url: Some(url),
        ..HerdrContext::default()
    };
    let launch = plan(&env(None, Some(context)), &Config::default(), OpenArgs::default(), Path::new("/"))
        .expect("plans");
    assert_eq!(launch.file, root.join("docs/plan.md"));
    assert_eq!(launch.cwd, root.join("docs"));
    assert_eq!(launch.deliver.map(|t| t.pane), Some("w1:p1".into()));
    std::fs::remove_dir_all(&root).expect("cleanup");
}

#[test]
fn only_file_urls_are_opened() {
    assert_eq!(file_url_path("file:///a/b%20c.md"), Some(PathBuf::from("/a/b c.md")));
    assert_eq!(file_url_path("file://localhost/a.md"), Some(PathBuf::from("/a.md")));
    assert_eq!(file_url_path("https://github.com/x/README.md"), None);
    assert_eq!(file_url_path("file://host/a.md"), None);
}

#[test]
fn popup_placement_emits_size_and_no_target_pane() {
    let config = Config::parse("[herdr]\npopup_width = \"100%\"\npopup_height = \"100%\"\n").expect("config");
    let args = OpenArgs {
        placement: Some(Placement::Popup),
        deliver_to: Some("w1:p1".into()),
        ..OpenArgs::default()
    };
    let launch = plan(&env(Some("w1:p9"), None), &config, args, Path::new("/tmp")).expect("plans");
    assert_eq!(launch.deliver, Some(Target { pane: "w1:p1".into(), agent: None }), "--deliver-to wins");
    let args = argv(&launch);
    assert!(args.windows(2).any(|w| w == ["--width", "100%"]));
    assert!(args.windows(2).any(|w| w == ["--height", "100%"]));
    assert!(!args.iter().any(|a| a == "--target-pane"));
}

#[test]
fn env_placement_beats_config_and_arg_beats_env() {
    let config = Config::parse("[herdr]\nplacement = \"popup\"\n").expect("config");
    let mut env = env(None, None);
    env.placement = Some("split".into());
    let launch = plan(&env, &config, OpenArgs::default(), Path::new("/tmp")).expect("plans");
    assert_eq!(launch.placement, Placement::Split);
    let args = OpenArgs { placement: Some(Placement::Overlay), ..OpenArgs::default() };
    assert_eq!(plan(&env, &config, args, Path::new("/tmp")).expect("plans").placement, Placement::Overlay);
    env.placement = Some("floating".into());
    assert!(plan(&env, &config, OpenArgs::default(), Path::new("/tmp")).is_err());
}

#[test]
fn run_refuses_outside_herdr() {
    let launch = plan(&HerdrEnv::default(), &Config::default(), OpenArgs::default(), Path::new("/tmp"))
        .expect("plans");
    let err = run(&HerdrEnv::default(), &launch).expect_err("refused");
    assert!(err.to_string().contains("not inside Herdr"));
}

#[test]
fn a_human_in_a_plain_shell_pane_gets_no_agent_target() {
    // A manifest action always carries a context; a focused pane without an agent is not a
    // target, and HERDR_PANE_ID (set for the action too) must not become one either.
    let context = HerdrContext { focused_pane_id: Some("w1:p2".into()), ..HerdrContext::default() };
    let env = env(Some("w1:p2"), Some(context));
    let launch = plan(&env, &Config::default(), OpenArgs::default(), Path::new("/tmp")).expect("plan");
    assert_eq!(launch.deliver, None);
    assert_eq!(launch.target_pane.as_deref(), Some("w1:p2"), "a split still opens beside the caller");
}

#[test]
fn the_plugin_id_comes_from_the_environment() {
    let env = HerdrEnv { in_herdr: true, plugin_id: Some("annotate".into()), ..HerdrEnv::default() };
    let launch = plan(&env, &Config::default(), OpenArgs::default(), Path::new("/tmp")).expect("plan");
    let args = argv(&launch);
    let plugin = args.iter().position(|a| a == "--plugin").and_then(|i| args.get(i + 1));
    assert_eq!(plugin.map(String::as_str), Some("annotate"));
}

const PROCESS_INFO: &str = r#"{"id":"cli:pane:process_info","result":{"process_info":{"foreground_process_group_id":91279,"foreground_processes":[{"argv":["claude"],"argv0":"claude","cmdline":"claude","cwd":"/w","name":"claude","pid":91279}],"pane_id":"w1:p1","shell_pid":84211},"type":"pane_process_info"}}"#;

#[test]
fn the_agent_pid_is_the_named_agent_process_else_the_group_leader() {
    assert_eq!(agent_pid(PROCESS_INFO), Some((91279, "claude".into())));
    let pi = PROCESS_INFO.replace(r#""name":"claude""#, r#""name":"pi""#);
    assert_eq!(agent_pid(&pi), Some((91279, "pi".into())));
    let unknown = PROCESS_INFO.replace(r#""name":"claude""#, r#""name":"aider""#);
    assert_eq!(agent_pid(&unknown), Some((91279, "aider".into())), "unknown agents keep their name");
    assert_eq!(agent_pid("{}"), None);
}

/// Windows reports `agy.exe`, sometimes with a `\`-separated path; every known agent and the
/// group leader's reported name are matched without either.
#[test]
fn windows_process_names_match_without_their_directory_or_exe_suffix() {
    for (name, host) in [
        ("agy.exe", "agy"),
        (r"C:\Users\me\AppData\Local\agy\agy.exe", "agy"),
        ("/usr/local/bin/agy", "agy"),
        ("claude.EXE", "claude"),
        (r"C:\tools\codex.exe", "codex"),
        ("opencode.exe", "opencode"),
        ("pi.exe", "pi"),
        ("devin", "devin"),
        ("/home/me/.local/share/devin/cli/_versions/current/bin/devin", "devin"),
        ("grok", "grok"),
        ("grok.exe", "grok"),
        ("/home/me/.grok/downloads/grok-linux-x86_64", "grok"),
        ("/Users/me/.grok/downloads/agent-host-2.0.25-macos-aarch64", "grok"),
    ] {
        let info =
            PROCESS_INFO.replace(r#""name":"claude""#, &format!(r#""name":{}"#, serde_json::json!(name)));
        assert_eq!(agent_pid(&info), Some((91279, host.into())), "{name}");
    }
    // Names other programs use too, or that only begin like Grok's.
    for name in ["agent", "agent-host", "agent-hosting", "gork", "grok-exporter", "devinci"] {
        let info = PROCESS_INFO.replace(r#""name":"claude""#, &format!(r#""name":"{name}""#));
        assert_eq!(agent_pid(&info), Some((91279, name.into())), "{name} is not a known agent");
    }
    let leader = PROCESS_INFO.replace(r#""name":"claude""#, r#""name":"C:\\bin\\aider.exe""#);
    assert_eq!(agent_pid(&leader), Some((91279, "aider".into())), "an unknown leader is named the same way");
    let dotted = PROCESS_INFO.replace(r#""name":"claude""#, r#""name":"agy.sh""#);
    assert_eq!(agent_pid(&dotted), Some((91279, "agy.sh".into())), "only .exe is a suffix to drop");
}

#[test]
fn a_last_launch_carries_the_pid_and_host_instead_of_a_file() {
    let context = HerdrContext {
        focused_pane_id: Some("w1:p1".into()),
        focused_pane_agent: Some("claude".into()),
        focused_pane_cwd: Some("/w".into()),
        ..HerdrContext::default()
    };
    let launch = plan_last(
        &env(None, Some(context)),
        &Config::default(),
        OpenArgs::default(),
        Path::new("/"),
        Some(PROCESS_INFO),
        None,
    )
    .expect("plans");
    assert_eq!(launch.message, Some(AgentMessage { host: "claude".into(), pid: Some(91279) }));
    assert_eq!(launch.deliver.as_ref().map(|t| t.pane.as_str()), Some("w1:p1"));
    let args = argv(&launch);
    assert!(args.contains(&"PLANNOTATOR_TUI_MESSAGE_PID=91279".to_owned()));
    assert!(args.contains(&"PLANNOTATOR_TUI_HOST=claude".to_owned()));
    assert!(!args.iter().any(|a| a.starts_with("PLANNOTATOR_TUI_FILE=")));
}

#[test]
fn only_a_pane_reading_the_agents_transcripts_is_told_where_they_are() {
    let context = HerdrContext {
        focused_pane_id: Some("w1:p1".into()),
        focused_pane_agent: Some("claude".into()),
        focused_pane_cwd: Some("/w".into()),
        ..HerdrContext::default()
    };
    let herdr = env(None, Some(context));
    let launch =
        plan_last(&herdr, &Config::default(), OpenArgs::default(), Path::new("/"), Some(PROCESS_INFO), None)
            .expect("plans");
    let mut args = argv(&launch);
    passing_homes(&mut args, &launch, || vec!["CLAUDE_CONFIG_DIR=/Users/me/.config/claude".to_owned()]);
    assert!(
        args.ends_with(&["--env".to_owned(), "CLAUDE_CONFIG_DIR=/Users/me/.config/claude".to_owned()]),
        "{args:?}"
    );
    let open = plan(&herdr, &Config::default(), OpenArgs::default(), Path::new("/")).expect("plans");
    let mut args = argv(&open);
    let before = args.clone();
    passing_homes(&mut args, &open, || unreachable!("a file review reads no transcript"));
    assert_eq!(args, before);
}

/// Command Code under Herdr: agent `cmd`, no session reported, `node` in the foreground.
#[test]
fn herdrs_cmd_label_selects_command_code_while_the_pid_comes_from_the_process() {
    let context = HerdrContext {
        focused_pane_id: Some("w1:p1".into()),
        focused_pane_agent: Some("cmd".into()),
        focused_pane_cwd: Some("/w".into()),
        ..HerdrContext::default()
    };
    let node = PROCESS_INFO.replace(r#""name":"claude""#, r#""name":"node""#);
    assert_eq!(agent_pid(&node), Some((91279, "node".into())), "node alone is not an agent");
    let agent_get =
        r#"{"id":"cli:agent:get","result":{"agent":{"agent":"cmd","pane_id":"w1:p1"},"type":"agent_info"}}"#;
    let launch = plan_last(
        &env(None, Some(context)),
        &Config::default(),
        OpenArgs::default(),
        Path::new("/"),
        Some(&node),
        Some(agent_get),
    )
    .expect("plans");
    assert_eq!(launch.message, Some(AgentMessage { host: "cmd".into(), pid: Some(91279) }));
    assert_eq!(launch.session, None);
    assert!(argv(&launch).contains(&"PLANNOTATOR_TUI_HOST=cmd".to_owned()));
}

/// Antigravity under Herdr: agent `agy` with the conversation id as its session.
#[test]
fn herdrs_agy_label_and_conversation_id_select_antigravity_exactly() {
    let agent_get = r#"{"id":"cli:agent:get","result":{"agent":{"agent":"agy","agent_session":{"agent":"agy","kind":"id","source":"herdr:antigravity_cli","value":"4f1c9e2a-7b3d-4c8e-9a10-2b6d8e0f1a3c"},"pane_id":"w1:p1"},"type":"agent_info"}}"#;
    let launch = plan_last(
        &env(Some("w1:p1"), None),
        &Config::default(),
        OpenArgs::default(),
        Path::new("/"),
        None,
        Some(agent_get),
    )
    .expect("plans");
    assert_eq!(launch.message, Some(AgentMessage { host: "agy".into(), pid: None }));
    let args = argv(&launch);
    assert!(args.contains(&"PLANNOTATOR_TUI_HOST=agy".to_owned()));
    assert!(args.contains(&"PLANNOTATOR_TUI_SESSION_ID=4f1c9e2a-7b3d-4c8e-9a10-2b6d8e0f1a3c".to_owned()));
}

/// Grok's and Devin's Herdr integrations report the session id under these labels.
#[test]
fn herdrs_grok_and_devin_labels_and_session_ids_select_the_session_exactly() {
    for (label, id) in [("grok", "01a2b836-b091-77d2-9c65-2b2b94c1384e"), ("devin", "plain-otter")] {
        let agent_get = format!(
            r#"{{"id":"cli:agent:get","result":{{"agent":{{"agent":"{label}","agent_session":{{"agent":"{label}","kind":"id","source":"herdr:{label}","value":"{id}"}},"pane_id":"w1:p1"}},"type":"agent_info"}}}}"#
        );
        let launch = plan_last(
            &env(Some("w1:p1"), None),
            &Config::default(),
            OpenArgs::default(),
            Path::new("/"),
            None,
            Some(&agent_get),
        )
        .expect("plans");
        assert_eq!(launch.message, Some(AgentMessage { host: label.into(), pid: None }));
        let args = argv(&launch);
        assert!(args.contains(&format!("PLANNOTATOR_TUI_HOST={label}")), "{args:?}");
        assert!(args.contains(&format!("PLANNOTATOR_TUI_SESSION_ID={id}")), "{args:?}");
    }
}

const AGENT_GET_PATH: &str = r#"{"id":"cli:agent:get","result":{"agent":{"agent":"omp","agent_session":{"agent":"omp","kind":"path","source":"herdr:omp","value":"~/.omp/agent/sessions/--w--/2026-08-29T01-00-00-000Z_0199.jsonl"},"pane_id":"w1:p1"},"type":"agent_info"}}"#;
const AGENT_GET_ID: &str = r#"{"id":"cli:agent:get","result":{"agent":{"agent":"hermes","agent_session":{"agent":"hermes","kind":"id","source":"herdr:hermes","value":"sess_abc123"},"pane_id":"w1:p1"},"type":"agent_info"}}"#;
const AGENT_GET_PI: &str = r#"{"id":"cli:agent:get","result":{"agent":{"agent":"pi","agent_session":{"agent":"pi","kind":"path","source":"herdr:pi","value":"~/.pi/agent/sessions/--w--/session.jsonl"},"pane_id":"w1:p1"},"type":"agent_info"}}"#;

#[test]
fn herdrs_exact_agent_identity_needs_no_process_info() {
    let context = HerdrContext {
        focused_pane_id: Some("w1:p1".into()),
        focused_pane_agent: Some("pi".into()),
        focused_pane_cwd: Some("/w".into()),
        ..HerdrContext::default()
    };
    let launch = plan_last(
        &env(None, Some(context)),
        &Config::default(),
        OpenArgs::default(),
        Path::new("/"),
        None,
        Some(AGENT_GET_PI),
    )
    .expect("plans");

    assert_eq!(launch.message, Some(AgentMessage { host: "pi".into(), pid: None }));
    assert!(!argv(&launch).iter().any(|arg| arg.starts_with("PLANNOTATOR_TUI_MESSAGE_PID=")));
    assert!(argv(&launch).contains(&"PLANNOTATOR_TUI_HOST=pi".to_owned()));
}

#[test]
fn herdrs_agent_session_is_passed_to_the_pane_as_a_path_or_an_id() {
    assert_eq!(
        agent_session(AGENT_GET_PATH),
        Some(AgentSession::Path("~/.omp/agent/sessions/--w--/2026-08-29T01-00-00-000Z_0199.jsonl".into()))
    );
    assert_eq!(agent_session(AGENT_GET_ID), Some(AgentSession::Id("sess_abc123".into())));
    assert_eq!(agent_session(r#"{"result":{"agent":{"agent":"pi"}}}"#), None);

    let context = HerdrContext {
        focused_pane_id: Some("w1:p1".into()),
        focused_pane_agent: Some("omp".into()),
        focused_pane_cwd: Some("/w".into()),
        ..HerdrContext::default()
    };
    let launch = plan_last(
        &env(None, Some(context.clone())),
        &Config::default(),
        OpenArgs::default(),
        Path::new("/"),
        None,
        Some(AGENT_GET_PATH),
    )
    .expect("plans");
    let args = argv(&launch);
    assert!(args.iter().any(|a| a.starts_with("PLANNOTATOR_TUI_SESSION=~/.omp/agent/sessions/")), "{args:?}");
    assert!(args.contains(&"PLANNOTATOR_TUI_HOST=omp".to_owned()));

    let launch = plan_last(
        &env(None, Some(context)),
        &Config::default(),
        OpenArgs::default(),
        Path::new("/"),
        None,
        Some(AGENT_GET_ID),
    )
    .expect("plans");
    let args = argv(&launch);
    assert!(args.contains(&"PLANNOTATOR_TUI_SESSION_ID=sess_abc123".to_owned()), "{args:?}");
}

#[test]
fn newest_reaches_the_pane_only_when_last_was_asked_for_it() {
    let context = HerdrContext {
        focused_pane_id: Some("w1:p1".into()),
        focused_pane_agent: Some("claude".into()),
        focused_pane_cwd: Some("/w".into()),
        ..HerdrContext::default()
    };
    let last = |args| {
        plan_last(
            &env(None, Some(context.clone())),
            &Config::default(),
            args,
            Path::new("/"),
            None,
            Some(AGENT_GET_PI),
        )
        .expect("plans")
    };
    let asked = OpenArgs { newest: true, ..OpenArgs::default() };
    assert!(argv(&last(asked)).contains(&"PLANNOTATOR_TUI_NEWEST=1".to_owned()));
    assert!(!argv(&last(OpenArgs::default())).iter().any(|a| a.starts_with("PLANNOTATOR_TUI_NEWEST")));

    // `herdr open` has no picker to skip, so a document launch never carries the flag.
    let open = plan(&env(None, Some(context)), &Config::default(), OpenArgs::default(), Path::new("/"))
        .expect("plans");
    assert!(!argv(&open).iter().any(|a| a.starts_with("PLANNOTATOR_TUI_NEWEST")));
}

#[test]
fn terminal_review_reads_the_focused_pane_and_delivers_to_its_agent() {
    let context = HerdrContext {
        focused_pane_id: Some("w1:p1".into()),
        focused_pane_agent: Some("claude".into()),
        focused_pane_cwd: Some("/w".into()),
        ..HerdrContext::default()
    };
    let read = TerminalRead { pane: "w1:p1".into(), lines: 200 };
    let launch = plan_terminal(
        &env(None, Some(context)),
        &Config::default(),
        OpenArgs::default(),
        Path::new("/"),
        read,
    )
    .expect("plans");
    let args = argv(&launch);
    assert!(args.contains(&"PLANNOTATOR_TUI_TERMINAL_PANE=w1:p1".to_owned()), "{args:?}");
    assert!(args.contains(&"PLANNOTATOR_TUI_TERMINAL_LINES=200".to_owned()), "{args:?}");
    assert!(args.contains(&"PLANNOTATOR_TUI_DELIVER_TO=w1:p1".to_owned()), "{args:?}");
    assert!(args.contains(&"PLANNOTATOR_TUI_DELIVER_AGENT=claude".to_owned()), "{args:?}");
    assert!(!args.iter().any(|a| a.starts_with("PLANNOTATOR_TUI_FILE=")), "a terminal review opens no file");
    assert!(!args.iter().any(|a| a.starts_with("PLANNOTATOR_TUI_HOST=")), "nor an agent message");
}

#[test]
fn terminal_review_of_a_shell_splits_beside_it_and_delivers_nowhere() {
    let context = HerdrContext {
        focused_pane_id: Some("w1:p4".into()),
        focused_pane_cwd: Some("/w".into()),
        ..HerdrContext::default()
    };
    let read = TerminalRead { pane: "w1:p4".into(), lines: 50 };
    let args = OpenArgs { placement: Some(Placement::Split), ..OpenArgs::default() };
    let launch =
        plan_terminal(&env(Some("w9:p9"), Some(context)), &Config::default(), args, Path::new("/"), read)
            .expect("plans");
    assert_eq!(launch.deliver, None, "no agent in the pane: the review falls back to the clipboard");
    let args = argv(&launch);
    let target = args.iter().position(|a| a == "--target-pane").and_then(|i| args.get(i + 1));
    assert_eq!(target.map(String::as_str), Some("w1:p4"));
    assert!(args.contains(&"PLANNOTATOR_TUI_TERMINAL_PANE=w1:p4".to_owned()), "{args:?}");
}

#[test]
fn a_gated_open_tells_the_pane_to_gate_and_where_to_publish() {
    let root = temp_folder("gate");
    let args = OpenArgs {
        path: Some(PathBuf::from("docs/plan.md")),
        gate: true,
        result_file: Some(root.join("decision.json")),
        ..OpenArgs::default()
    };
    let launch = plan(&env(Some("w2:p4"), None), &Config::default(), args, &root).expect("plans");
    let gated = argv(&launch);
    assert!(gated.windows(2).any(|pair| pair == ["--env", "PLANNOTATOR_TUI_GATE=1"]));
    let published = format!("PLANNOTATOR_TUI_RESULT_FILE={}", root.join("decision.json").display());
    assert!(gated.windows(2).any(|pair| pair == ["--env", published.as_str()]));

    let args = OpenArgs { path: Some(PathBuf::from("docs/plan.md")), ..OpenArgs::default() };
    let launch = plan(&env(Some("w2:p4"), None), &Config::default(), args, &root).expect("plans");
    assert!(
        !argv(&launch).iter().any(|a| a.contains("_GATE") || a.contains("RESULT_FILE")),
        "ungated: unchanged"
    );
    std::fs::remove_dir_all(&root).expect("cleanup");
}

#[test]
fn a_review_looks_in_the_focused_pane_then_the_workspace_then_the_cwd() {
    let both = HerdrContext {
        focused_pane_cwd: Some("/work/app/src".into()),
        workspace_cwd: Some("/work".into()),
        ..HerdrContext::default()
    };
    let workspace = HerdrContext { workspace_cwd: Some("/work".into()), ..HerdrContext::default() };
    let cwd = Path::new("/here");
    assert_eq!(review_folder(&env(None, Some(both)), cwd), PathBuf::from("/work/app/src"));
    assert_eq!(review_folder(&env(None, Some(workspace)), cwd), PathBuf::from("/work"));
    assert_eq!(review_folder(&env(Some("w1:p1"), None), cwd), PathBuf::from("/here"));
}

#[test]
fn a_review_opens_the_doc_pane_on_the_repository_with_its_scope() {
    let root = temp_folder("review");
    let context = HerdrContext {
        focused_pane_id: Some("w1:p1".into()),
        focused_pane_cwd: Some(root.join("docs").display().to_string()),
        focused_pane_agent: Some("claude".into()),
        ..HerdrContext::default()
    };
    let config = Config::parse("[herdr]\nplacement = \"split\"\n").expect("config");
    let launch =
        plan_review(&env(None, Some(context)), &config, OpenArgs::default(), &root, "base:main".into())
            .expect("plans");
    assert_eq!((launch.file.as_path(), launch.cwd.as_path()), (root.as_path(), root.as_path()));
    assert_eq!(launch.deliver, Some(Target { pane: "w1:p1".into(), agent: Some("claude".into()) }));
    let args = argv(&launch);
    let envs: Vec<&str> = args
        .windows(2)
        .filter_map(|pair| match pair {
            [flag, value] if flag == "--env" => Some(value.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        envs,
        [
            "PLANNOTATOR_TUI_REVIEW=base:main",
            &format!("PLANNOTATOR_TUI_REPO={}", root.display()),
            "PLANNOTATOR_TUI_DELIVER_TO=w1:p1",
            "PLANNOTATOR_TUI_DELIVER_AGENT=claude",
        ]
    );
    let after_placement: Vec<&str> = args.iter().map(String::as_str).skip(7).take(6).collect();
    assert_eq!(after_placement, ["--placement", "split", "--direction", "right", "--target-pane", "w1:p1"]);

    let popup = OpenArgs {
        placement: Some(Placement::Popup),
        deliver_to: Some("w3:p2".into()),
        ..OpenArgs::default()
    };
    let launch =
        plan_review(&env(Some("w1:p9"), None), &config, popup, &root, "staged".into()).expect("plans");
    assert_eq!(launch.placement, Placement::Popup, "--placement wins, as for open");
    assert_eq!(launch.deliver, Some(Target { pane: "w3:p2".into(), agent: None }), "--deliver-to wins");

    let gated = OpenArgs { gate: true, ..OpenArgs::default() };
    let launch =
        plan_review(&env(Some("w1:p9"), None), &config, gated, &root, "staged".into()).expect("plans");
    assert!(argv(&launch).contains(&"PLANNOTATOR_TUI_GATE=1".to_owned()), "the pane shows Approve");
    std::fs::remove_dir_all(&root).expect("cleanup");
}
