//! Which host launched us.

#![allow(clippy::expect_used, reason = "tests assert by panicking")]

use plannotator_tui_hosts::{Host, HostError, detect_host};

fn env<'a>(vars: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
    move |k| vars.iter().find(|(name, _)| *name == k).map(|(_, v)| (*v).to_owned())
}

#[test]
fn claude_code_is_the_default() {
    assert_eq!(detect_host(env(&[])).expect("host"), Host::ClaudeCode);
}

#[test]
fn the_override_wins_when_it_names_a_known_host_and_is_ignored_otherwise() {
    assert_eq!(
        detect_host(env(&[("PLANNOTATOR_TUI_HOST", "Codex"), ("CODEX_THREAD_ID", "")])).expect("host"),
        Host::Codex
    );
    assert_eq!(
        detect_host(env(&[("PLANNOTATOR_TUI_HOST", "claude-code"), ("CODEX_THREAD_ID", "t")])).expect("host"),
        Host::ClaudeCode
    );
    assert_eq!(
        detect_host(env(&[("PLANNOTATOR_TUI_HOST", "mystery"), ("CODEX_THREAD_ID", "t")])).expect("host"),
        Host::Codex
    );
}

#[test]
fn codex_marker_beats_unsupported_markers_which_are_reported_not_hidden() {
    assert_eq!(detect_host(env(&[("CODEX_THREAD_ID", "t"), ("OMPCODE", "1")])).expect("host"), Host::Codex);
    assert!(matches!(detect_host(env(&[("GEMINI_CLI", "1")])), Err(HostError::Unsupported(_))));
    assert_eq!(detect_host(env(&[("OPENCODE", "1")])).expect("opencode"), Host::OpenCode);
}

#[test]
fn omp_is_selected_by_its_name_first_and_by_ompcode_last() {
    // OMP reuses pi's flag, so its name must win over pi's marker.
    assert_eq!(
        detect_host(env(&[("AI_AGENT", "omp"), ("PI_CODING_AGENT", "true")])).expect("host"),
        Host::Omp
    );
    assert_eq!(detect_host(env(&[("OMPCODE", "1")])).expect("host"), Host::Omp);
    // ...but OMPCODE alone is checked after every other marker (it leaks into every shell).
    assert_eq!(detect_host(env(&[("OMPCODE", "1"), ("PI_CODING_AGENT", "true")])).expect("host"), Host::Pi);
    assert!(matches!(
        detect_host(env(&[("OMPCODE", "1"), ("GEMINI_CLI", "1")])),
        Err(HostError::Unsupported(_))
    ));
    assert_eq!(detect_host(env(&[("PLANNOTATOR_TUI_HOST", "oh-my-pi")])).expect("host"), Host::Omp);
    assert_eq!(detect_host(env(&[("PLANNOTATOR_TUI_HOST", "hermes")])).expect("host"), Host::Hermes);
    assert_eq!(detect_host(env(&[("PLANNOTATOR_TUI_HOST", "opencode")])).expect("host"), Host::OpenCode);
}

#[test]
fn command_code_is_selected_by_herdrs_label_or_its_names_only() {
    for name in ["cmd", "command-code", "Command_Code", "commandcode"] {
        assert_eq!(detect_host(env(&[("PLANNOTATOR_TUI_HOST", name)])).expect("host"), Host::CommandCode);
    }
    // A runtime name is not an agent: `node` stays unknown and the default applies.
    assert_eq!(detect_host(env(&[("PLANNOTATOR_TUI_HOST", "node")])).expect("host"), Host::ClaudeCode);
}

#[test]
fn antigravity_is_selected_by_herdrs_label_or_its_names() {
    for name in ["agy", "Antigravity", "antigravity-cli", "antigravity_cli"] {
        assert_eq!(detect_host(env(&[("PLANNOTATOR_TUI_HOST", name)])).expect("host"), Host::Antigravity);
    }
}

/// `agy` exports `ANTIGRAVITY_AGENT=1` and the conversation id into the shells it runs.
#[test]
fn antigravitys_shell_markers_select_it_ahead_of_markers_that_leak_into_every_shell() {
    let id = "4f1c9e2a-7b3d-4c8e-9a10-2b6d8e0f1a3c";
    assert_eq!(detect_host(env(&[("ANTIGRAVITY_AGENT", "1")])).expect("host"), Host::Antigravity);
    assert_eq!(detect_host(env(&[("ANTIGRAVITY_CONVERSATION_ID", id)])).expect("host"), Host::Antigravity);
    assert_eq!(
        detect_host(env(&[("ANTIGRAVITY_AGENT", "1"), ("GEMINI_CLI", "1"), ("OMPCODE", "1")])).expect("host"),
        Host::Antigravity
    );
    assert_eq!(
        detect_host(env(&[("ANTIGRAVITY_AGENT", " ")])).expect("host"),
        Host::ClaudeCode,
        "blank is unset"
    );
    assert_eq!(
        detect_host(env(&[("PLANNOTATOR_TUI_HOST", "codex"), ("ANTIGRAVITY_AGENT", "1")])).expect("host"),
        Host::Codex,
        "the override still wins"
    );
}

#[test]
fn grok_and_devin_are_selected_by_herdrs_label_or_their_names() {
    for (names, host) in [
        (["grok", "Grok-Build", "grok_build"], Host::Grok),
        (["devin", "Devin-CLI", "devin_cli"], Host::Devin),
    ] {
        for name in names {
            assert_eq!(detect_host(env(&[("PLANNOTATOR_TUI_HOST", name)])).expect("host"), host);
        }
    }
}

/// Grok exports `GROK_AGENT=1` and the session id into the shells it runs. People set
/// `GROK_AGENT` themselves to choose an agent by name.
#[test]
fn groks_shell_markers_select_it_and_an_agent_chosen_by_name_does_not() {
    let id = "01a2b836-b091-77d2-9c65-2b2b94c1384e";
    assert_eq!(detect_host(env(&[("GROK_SESSION_ID", id)])).expect("host"), Host::Grok);
    assert_eq!(detect_host(env(&[("GROK_AGENT", "1"), ("OMPCODE", "1")])).expect("host"), Host::Grok);
    assert_eq!(detect_host(env(&[("GROK_AGENT", "reviewer")])).expect("host"), Host::ClaudeCode);
    assert_eq!(
        detect_host(env(&[("GROK_SESSION_ID", id), ("CODEX_THREAD_ID", "t")])).expect("host"),
        Host::Codex
    );
}

#[test]
fn the_copilot_marker_selects_copilot_and_droid_needs_the_override() {
    assert_eq!(detect_host(env(&[("COPILOT_CLI", "1")])).expect("host"), Host::Copilot);
    assert_eq!(
        detect_host(env(&[("CODEX_THREAD_ID", "t"), ("COPILOT_CLI", "1")])).expect("host"),
        Host::Codex
    );
    assert_eq!(detect_host(env(&[("PLANNOTATOR_TUI_HOST", "droid")])).expect("host"), Host::Droid);
    assert_eq!(detect_host(env(&[("PLANNOTATOR_TUI_HOST", "copilot-cli")])).expect("host"), Host::Copilot);
}

#[test]
fn labels_are_the_short_names_herdr_uses() {
    assert_eq!(Host::ClaudeCode.label(), "claude");
    assert_eq!(Host::Codex.label(), "codex");
    assert_eq!(Host::Copilot.label(), "copilot");
    assert_eq!(Host::Droid.label(), "droid");
    assert_eq!(Host::Pi.label(), "pi");
    assert_eq!(Host::Omp.label(), "omp");
    assert_eq!(Host::Hermes.label(), "hermes");
    assert_eq!(Host::OpenCode.label(), "opencode");
    assert_eq!(Host::CommandCode.label(), "cmd");
    assert_eq!(Host::Antigravity.label(), "agy");
    assert_eq!(Host::Grok.label(), "grok");
    assert_eq!(Host::Devin.label(), "devin");
    assert_eq!(Host::ALL.len(), 12);
}
