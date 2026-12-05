//! The command that reopens a code review, for Program Resume ([`crate::program_resume`]).

use super::cli::ReviewArgs;
use crate::program_resume::Command;

/// The review as it was launched, with its folder (the argument at `folder`) made absolute,
/// so a trust rule names the command the person typed. A scope picked later is not reported.
/// `None` without a terminal to tell, when gated, since the caller is gone after a restart,
/// and under Pi, which resumes itself.
pub(crate) fn launch_command(
    args: &[String],
    parsed: &ReviewArgs,
    folder: Option<usize>,
    env: impl Fn(&str) -> Option<String>,
) -> Option<Command> {
    crate::program_resume::Token::from_lookup(&env)?;
    if parsed.gate || crate::pi::target::PiSession::from_lookup(&env, &crate::pi::root()).is_some() {
        return None;
    }
    let mut words = args.to_vec();
    if let (Some(at), Some(dir)) = (folder, parsed.dir.as_deref()) {
        *words.get_mut(at)? = crate::workspace_paths::absolute(dir).into_os_string().into_string().ok()?;
    }
    Command::this_program(std::iter::once("review".to_owned()).chain(words))
}

#[cfg(test)]
#[allow(clippy::expect_used, reason = "tests assert by panicking")]
mod tests {
    use super::*;

    /// A terminal that turned reporting on.
    fn rex(key: &str) -> Option<String> {
        (key == crate::program_resume::TOKEN_VAR).then(|| "a".repeat(22))
    }

    fn launched(args: &[&str], env: impl Fn(&str) -> Option<String>) -> Option<Vec<String>> {
        let args: Vec<String> = args.iter().map(ToString::to_string).collect();
        let (parsed, folder) = ReviewArgs::parse_with_folder(&args).expect("parses");
        launch_command(&args, &parsed, folder, env).map(|command| command.argv.into_iter().skip(1).collect())
    }

    #[test]
    fn a_code_review_resumes_as_launched_with_its_folder_absolute() {
        let app = std::env::current_dir().expect("cwd").join("app").to_string_lossy().into_owned();
        assert_eq!(launched(&["--staged", "app"], rex), Some(vec!["review".into(), "--staged".into(), app]));
        assert_eq!(launched(&["12"], rex), Some(vec!["review".to_owned(), "12".to_owned()]));
    }

    #[test]
    fn only_the_folder_is_made_absolute_not_a_flag_value_with_its_name() {
        let main = std::env::current_dir().expect("cwd").join("main").to_string_lossy().into_owned();
        assert_eq!(
            launched(&["--base", "main", "main"], rex),
            Some(vec!["review".into(), "--base".into(), "main".into(), main.clone()])
        );
        assert_eq!(
            launched(&["main", "--commit", "main"], rex),
            Some(vec!["review".into(), main, "--commit".into(), "main".into()])
        );
    }

    #[test]
    fn a_gated_or_pi_review_or_one_without_a_token_reports_nothing() {
        assert_eq!(launched(&["--gate"], rex), None);
        let pi = |key: &str| match key {
            "PLANNOTATOR_TUI_PI_PID" => Some("1".to_owned()),
            _ => rex(key),
        };
        assert_eq!(launched(&["--staged"], pi), None);
        assert_eq!(launched(&["--staged"], |_| None), None);
    }
}
