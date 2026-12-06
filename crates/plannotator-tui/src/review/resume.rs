//! The command that reopens a code review, for Program Resume ([`crate::program_resume`]).

use plannotator_tui_review::Request;

use super::cli::{ReviewArgs, Target};
use crate::program_resume::Command;

/// The review as it was launched, as `review <absolute folder> <scope flags>`. Rex matches a
/// report against a rule with flags only when the flags come after the rule's words, and the
/// record keeps the flags the process started with, whatever the report says, so a scope
/// picked later is not reported. `None` without a terminal to tell, when gated, since the
/// caller is gone after a restart, and under Pi, which resumes itself. `None` too for a pull
/// request given without `--pr` (`12`, `#12`, a link): Rex would drop the `--pr` the process
/// did not start with and bring back a review of the uncommitted changes.
pub(crate) fn launch_command(
    args: &[String],
    parsed: &ReviewArgs,
    env: impl Fn(&str) -> Option<String>,
) -> Option<Command> {
    crate::program_resume::Token::from_lookup(&env)?;
    if parsed.gate || crate::pi::target::PiSession::from_lookup(&env, &crate::pi::root()).is_some() {
        return None;
    }
    let pull = matches!(parsed.target, Target::Review(Request::PullRequest { .. }));
    if pull && !args.iter().any(|arg| arg == "--pr") {
        return None;
    }
    let folder = match &parsed.dir {
        Some(dir) => crate::workspace_paths::absolute(dir),
        None => std::env::current_dir().ok()?,
    };
    let words = ["review".to_owned(), folder.into_os_string().into_string().ok()?];
    Command::this_program(words.into_iter().chain(scope_flags(&parsed.target)?))
}

/// The flags [`ReviewArgs::parse`] reads back as `target`. `None` for a target it never
/// produces, which would report a flag the process did not start with.
pub(crate) fn scope_flags(target: &Target) -> Option<Vec<String>> {
    let flag = |flag: &str, value: &str| Some(vec![flag.to_owned(), value.to_owned()]);
    match target {
        Target::Pick => Some(vec!["--pick".to_owned()]),
        Target::Review(request) => match request {
            Request::Uncommitted { base: None } => Some(Vec::new()),
            Request::Staged => Some(vec!["--staged".to_owned()]),
            Request::Unstaged => Some(vec!["--unstaged".to_owned()]),
            Request::Branch { base: Some(base) } => flag("--base", base),
            Request::Commit { rev } => flag("--commit", rev),
            Request::PullRequest { pr } => flag("--pr", pr),
            Request::Uncommitted { base: Some(_) } | Request::Branch { base: None } => None,
        },
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, reason = "tests assert by panicking")]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// A terminal that turned reporting on.
    fn rex(key: &str) -> Option<String> {
        (key == crate::program_resume::TOKEN_VAR).then(|| "a".repeat(22))
    }

    fn reported(args: &[&str], env: impl Fn(&str) -> Option<String>) -> Option<Vec<String>> {
        let args: Vec<String> = args.iter().map(ToString::to_string).collect();
        let parsed = ReviewArgs::parse(&args).expect("parses");
        launch_command(&args, &parsed, env).map(|command| command.argv.into_iter().skip(1).collect())
    }

    #[test]
    fn a_code_review_reports_its_folder_then_flags_that_parse_back_to_the_same_review() {
        let targets = [
            Target::Review(Request::Uncommitted { base: None }),
            Target::Review(Request::Staged),
            Target::Review(Request::Unstaged),
            Target::Review(Request::Branch { base: Some("origin/main".into()) }),
            Target::Review(Request::Commit { rev: "abc123".into() }),
            Target::Review(Request::PullRequest { pr: "https://github.com/o/r/pull/12".into() }),
            Target::Pick,
        ];
        for target in targets {
            let launched = ReviewArgs { target: target.clone(), dir: Some("/repo".into()), gate: false };
            let argv =
                launch_command(&["--pr".to_owned()], &launched, rex).map(|c| c.argv).unwrap_or_default();
            assert_eq!(argv.get(1..3), Some(["review".to_owned(), "/repo".to_owned()].as_slice()));
            let parsed = ReviewArgs::parse(argv.get(2..).unwrap_or_default()).expect("parses");
            assert_eq!((parsed.target, parsed.dir), (target, Some(PathBuf::from("/repo"))), "{argv:?}");
        }
        let cwd = std::env::current_dir().expect("cwd").to_string_lossy().into_owned();
        assert_eq!(reported(&["--pick"], rex), Some(vec!["review".into(), cwd, "--pick".into()]));
    }

    #[test]
    fn only_the_folder_is_made_absolute_not_a_flag_value_with_its_name() {
        let main = std::env::current_dir().expect("cwd").join("main").to_string_lossy().into_owned();
        assert_eq!(
            reported(&["--base", "main", "main"], rex),
            Some(vec!["review".into(), main, "--base".into(), "main".into()])
        );
    }

    #[test]
    fn a_pull_request_given_without_pr_reports_nothing() {
        for pr in ["12", "#12", "https://github.com/o/r/pull/12"] {
            assert_eq!(reported(&[pr], rex), None, "{pr}");
        }
        assert!(
            reported(&["--pr", "12"], rex).is_some_and(|argv| argv.ends_with(&["--pr".into(), "12".into()]))
        );
    }

    #[test]
    fn a_gated_or_pi_review_or_one_without_a_token_reports_nothing() {
        assert_eq!(reported(&["--gate"], rex), None);
        let pi = |key: &str| match key {
            "PLANNOTATOR_TUI_PI_PID" => Some("1".to_owned()),
            _ => rex(key),
        };
        assert_eq!(reported(&["--staged"], pi), None);
        assert_eq!(reported(&["--staged"], |_| None), None);
    }
}
