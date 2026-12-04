//! The command that reopens a code review, for Program Resume ([`crate::program_resume`]).

use std::path::Path;

use super::cli::ReviewArgs;
use crate::program_resume::Command;

/// The review as it was launched, with its folder made absolute. A terminal trusts a resume
/// command only when its flags are the ones the process started with, so a scope picked
/// later is never reported. `None` when gated, since the caller is gone after a restart, and
/// under Pi, which resumes itself.
pub(crate) fn launch_command(
    args: &[String],
    parsed: &ReviewArgs,
    env: impl Fn(&str) -> Option<String>,
) -> Option<Command> {
    if parsed.gate || crate::pi::target::PiSession::from_lookup(&env, &crate::pi::root()).is_some() {
        return None;
    }
    let folder = parsed.dir.as_deref();
    let words = args.iter().map(|arg| match folder {
        Some(dir) if Path::new(arg) == dir => {
            crate::workspace_paths::absolute(dir).into_os_string().into_string().ok()
        }
        _ => Some(arg.clone()),
    });
    let words: Option<Vec<String>> = std::iter::once(Some("review".to_owned())).chain(words).collect();
    Command::this_program(words?)
}

#[cfg(test)]
#[allow(clippy::expect_used, reason = "tests assert by panicking")]
mod tests {
    use super::*;

    fn launched(args: &[&str], env: impl Fn(&str) -> Option<String>) -> Option<Vec<String>> {
        let args: Vec<String> = args.iter().map(ToString::to_string).collect();
        let parsed = ReviewArgs::parse(&args).expect("parses");
        launch_command(&args, &parsed, env).map(|command| command.argv.into_iter().skip(1).collect())
    }

    #[test]
    fn a_code_review_resumes_as_launched_with_its_folder_absolute() {
        let app = std::env::current_dir().expect("cwd").join("app").to_string_lossy().into_owned();
        assert_eq!(
            launched(&["--staged", "app"], |_| None),
            Some(vec!["review".into(), "--staged".into(), app])
        );
        assert_eq!(launched(&["12"], |_| None), Some(vec!["review".to_owned(), "12".to_owned()]));
    }

    #[test]
    fn a_gated_or_pi_review_reports_nothing() {
        assert_eq!(launched(&["--gate"], |_| None), None);
        let pi = |key: &str| (key == "PLANNOTATOR_TUI_PI_PID").then(|| "1".to_owned());
        assert_eq!(launched(&["--staged"], pi), None);
    }
}
