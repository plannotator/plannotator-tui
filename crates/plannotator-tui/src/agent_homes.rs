//! The variables that say where an agent keeps its transcripts. A review pane starts in its
//! terminal server's environment (Rex's, Herdr's, hc's), not the agent's, so a launcher passes
//! these on to a pane that reads the agent's transcripts.

/// Every variable `last` reads to find an agent's transcripts (`last/roots.rs`). `XDG_DATA_HOME`
/// is left out: it also moves this program's own data.
pub(crate) const VARS: [&str; 10] = [
    "CLAUDE_CONFIG_DIR",
    "CODEX_HOME",
    "COPILOT_HOME",
    "FACTORY_CONFIG_DIR",
    "PI_CODING_AGENT_DIR",
    "PI_CODING_AGENT_SESSION_DIR",
    "ANTIGRAVITY_CLI_HOME",
    "ANTIGRAVITY_APP_DATA_DIR",
    "HERMES_HOME",
    "OPENCODE_DB",
];

/// `NAME=value` for the pane's environment, for each of [`VARS`] this launcher has.
pub(crate) fn for_agent() -> Vec<String> {
    assignments(|name| std::env::var(name).ok())
}

/// `NAME=value` for each of [`VARS`] `own` sets to something.
fn assignments(own: impl Fn(&str) -> Option<String>) -> Vec<String> {
    VARS.iter()
        .filter_map(|name| own(name).filter(|value| !value.is_empty()).map(|value| format!("{name}={value}")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup<'a>(pairs: &'a [(&str, &str)]) -> impl Fn(&str) -> Option<String> + 'a {
        |name| pairs.iter().find(|(key, _)| *key == name).map(|(_, value)| (*value).to_owned())
    }

    #[test]
    fn the_launchers_agent_homes_are_passed_on_and_nothing_else() {
        let own = [
            ("CLAUDE_CONFIG_DIR", "/Users/me/.config/claude"),
            ("PI_CODING_AGENT_SESSION_DIR", "/p/pi sessions ü"),
            ("CODEX_HOME", ""),
            ("XDG_DATA_HOME", "/x"),
            ("PATH", "/bin"),
        ];
        assert_eq!(
            assignments(lookup(&own)),
            ["CLAUDE_CONFIG_DIR=/Users/me/.config/claude", "PI_CODING_AGENT_SESSION_DIR=/p/pi sessions ü"],
            "an empty value is no home, and other variables stay the server's"
        );
    }
}
