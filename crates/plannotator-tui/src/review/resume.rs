//! The arguments that reopen a code review, for Program Resume ([`crate::program_resume`]).

use plannotator_tui_review::{DEFAULT_BASE, Request, Scope};

use super::cli::Target;

impl Target {
    /// The review a displayed scope is, or `None` for a range, which no flag names.
    pub(crate) fn of_scope(scope: &Scope) -> Option<Self> {
        Some(Self::Review(match scope {
            Scope::Uncommitted => Request::Uncommitted { base: None },
            Scope::Staged => Request::Staged,
            Scope::Unstaged => Request::Unstaged,
            Scope::Branch { base } => Request::Branch { base: Some(base.clone()) },
            Scope::Commit { sha } => Request::Commit { rev: sha.clone() },
            Scope::PullRequest { url, .. } => Request::PullRequest { pr: url.clone() },
            Scope::Range { .. } => return None,
        }))
    }

    /// The arguments [`ReviewArgs::parse`] reads back as this target, before any folder.
    pub(crate) fn resume_args(&self) -> Vec<String> {
        let flag = |flag: &str, value: &str| vec![flag.to_owned(), value.to_owned()];
        match self {
            Self::Pick => vec!["--pick".to_owned()],
            Self::Review(request) => match request {
                Request::Uncommitted { .. } => Vec::new(),
                Request::Staged => vec!["--staged".to_owned()],
                Request::Unstaged => vec!["--unstaged".to_owned()],
                Request::Branch { base } => flag("--base", base.as_deref().unwrap_or(DEFAULT_BASE)),
                Request::Commit { rev } => flag("--commit", rev),
                Request::PullRequest { pr } => flag("--pr", pr),
            },
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, reason = "tests assert by panicking")]
mod tests {
    use std::path::PathBuf;

    use plannotator_tui_review::{DEFAULT_BASE, Request};

    use crate::review::cli::{ReviewArgs, Target};

    #[test]
    fn a_resume_argv_parses_back_to_the_same_review() {
        let link = "https://github.com/o/r/pull/12";
        let targets = [
            Target::Review(Request::Uncommitted { base: None }),
            Target::Review(Request::Staged),
            Target::Review(Request::Unstaged),
            Target::Review(Request::Branch { base: Some("origin/main".into()) }),
            Target::Review(Request::Commit { rev: "abc123".into() }),
            Target::Review(Request::PullRequest { pr: link.into() }),
            Target::Pick,
        ];
        for target in targets {
            let mut args = target.resume_args();
            args.push("/repo".into());
            let parsed = ReviewArgs::parse(&args).expect("parses");
            assert_eq!((parsed.target, parsed.dir), (target, Some(PathBuf::from("/repo"))), "{args:?}");
        }
        let mut args = Target::Review(Request::Branch { base: None }).resume_args();
        args.push("/repo".into());
        let parsed = ReviewArgs::parse(&args).expect("parses");
        assert_eq!(parsed.target, Target::Review(Request::Branch { base: Some(DEFAULT_BASE.into()) }));
    }
}
