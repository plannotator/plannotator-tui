//! What a review compares, and the names each consumer needs for it.

use serde::{Deserialize, Serialize};

/// What a review compares. Refs are resolved before a scope is built (see
/// [`crate::Repo::open`]): `base` is a ref name such as `origin/main`, `sha` a full commit id.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Scope {
    /// HEAD against the working tree, untracked files included.
    Uncommitted,
    /// HEAD against the index.
    Staged,
    /// The index against the working tree, untracked files included: what `git add` would
    /// stage next.
    Unstaged,
    /// merge-base(base, HEAD) against the working tree, untracked files included.
    Branch { base: String },
    /// A commit against its first parent.
    Commit { sha: String },
    /// Several commits as one diff: the parent of `from` (the oldest, or the empty tree when
    /// it is a root commit) against `to` (the newest), both full ids. Merge commits inside
    /// show as their net change.
    Range { from: String, to: String },
    /// A GitHub pull request: merge-base(base, head) against its head commit, what GitHub
    /// shows. The commits are looked up again on every capture, so a push moves the notes
    /// the way a local edit does; only the PR itself is the scope.
    PullRequest { url: String, number: u64 },
}

impl Scope {
    /// The record key: `uncommitted`, `staged`, `unstaged`, `branch-<base>`, `commit-<sha12>`,
    /// `range-<from12>-<to12>` or `pr-<number>` (beside the PR's repository, which keys the
    /// record too).
    pub fn id(&self) -> String {
        match self {
            Self::Uncommitted => "uncommitted".to_owned(),
            Self::Staged => "staged".to_owned(),
            Self::Unstaged => "unstaged".to_owned(),
            Self::Branch { base } => format!("branch-{base}"),
            Self::Commit { sha } => format!("commit-{}", sha.get(..12).unwrap_or(sha)),
            Self::Range { from, to } => {
                format!("range-{}-{}", from.get(..12).unwrap_or(from), to.get(..12).unwrap_or(to))
            }
            Self::PullRequest { number, .. } => format!("pr-{number}"),
        }
    }

    /// The browser's `diffType` for the same comparison, for the feedback archive's
    /// `target.review.diffType`. Branch is the browser's `since-base` (merge-base to the
    /// working tree, untracked included), not its `branch` (`base..HEAD`). A pull request is
    /// the browser's `merge-base` (merge-base(base, head) to head, committed only); the
    /// browser's own PR review records no diff type of its own, and names the PR in the
    /// archive's `gitRef` and `pr` fields instead, as this app does too. The browser has no
    /// range of commits: a range is this app's own `range:<from>..<to>`, both included.
    pub fn diff_type(&self) -> String {
        match self {
            Self::Uncommitted => "uncommitted".to_owned(),
            Self::Staged => "staged".to_owned(),
            Self::Unstaged => "unstaged".to_owned(),
            Self::Branch { .. } => "since-base".to_owned(),
            Self::Commit { sha } => format!("commit:{sha}"),
            Self::Range { from, to } => format!("range:{from}..{to}"),
            Self::PullRequest { .. } => "merge-base".to_owned(),
        }
    }

    pub fn base(&self) -> Option<&str> {
        match self {
            Self::Branch { base } => Some(base),
            _ => None,
        }
    }

    /// The feedback's `**Diff:**` line: the browser's `describeDiff` for the same diff type.
    /// A range, which the browser has not, names both ends ([`crate::Capture::describe`] adds
    /// how many commits it holds).
    pub fn describe(&self, commit_subject: Option<&str>) -> String {
        match self {
            Self::Uncommitted => "Uncommitted changes".to_owned(),
            Self::Staged => "Staged changes".to_owned(),
            Self::Unstaged => "Unstaged changes".to_owned(),
            Self::Branch { base } => {
                format!("All changes since `{base}` (committed + uncommitted + untracked)")
            }
            Self::Commit { sha } => {
                let subject = commit_subject.filter(|s| !s.is_empty()).map(|s| format!(" — {s}"));
                format!("Commit `{}`{} (diff vs its parent)", short(sha), subject.unwrap_or_default())
            }
            Self::Range { from, to } => describe_range(from, to, None),
            Self::PullRequest { url, number } => format!("PR #{number} ({url})"),
        }
    }

    /// A short name for a header: `Uncommitted`, `Staged`, `Unstaged`, `Branch vs origin/main`,
    /// `Commit 1a2b3c4`, `Commits 1a2b3c4..9f8e7d6` (oldest to newest, both included), `PR #12`.
    pub fn title(&self) -> String {
        match self {
            Self::Uncommitted => "Uncommitted".to_owned(),
            Self::Staged => "Staged".to_owned(),
            Self::Unstaged => "Unstaged".to_owned(),
            Self::Branch { base } => format!("Branch vs {base}"),
            Self::Commit { sha } => format!("Commit {}", short(sha)),
            Self::Range { from, to } => format!("Commits {}..{}", short(from), short(to)),
            Self::PullRequest { number, .. } => format!("PR #{number}"),
        }
    }
}

fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

/// A range's `**Diff:**` line: `Commits `1a2b3c4` through `9f8e7d6` (3 commits, diff vs the
/// parent of `1a2b3c4`)`, the count left out when it is not known.
pub(crate) fn describe_range(from: &str, to: &str, commits: Option<usize>) -> String {
    let count = commits.map(|n| format!("{}, ", commit_count(n))).unwrap_or_default();
    let (from, to) = (short(from), short(to));
    format!("Commits `{from}` through `{to}` ({count}diff vs the parent of `{from}`)")
}

/// `1 commit`, `3 commits`.
pub(crate) fn commit_count(n: usize) -> String {
    if n == 1 { "1 commit".to_owned() } else { format!("{n} commits") }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b";

    #[test]
    fn ids_name_the_record_directory() {
        assert_eq!(Scope::Uncommitted.id(), "uncommitted");
        assert_eq!(Scope::Staged.id(), "staged");
        assert_eq!(
            (Scope::Unstaged.id(), Scope::Unstaged.title(), Scope::Unstaged.diff_type()),
            ("unstaged".into(), "Unstaged".into(), "unstaged".into())
        );
        assert_eq!(Scope::Branch { base: "origin/main".into() }.id(), "branch-origin/main");
        assert_eq!(Scope::Commit { sha: SHA.into() }.id(), "commit-1a2b3c4d5e6f");
        let pr = Scope::PullRequest { url: "https://github.com/o/r/pull/12".into(), number: 12 };
        assert_eq!(
            (pr.id(), pr.title(), pr.diff_type()),
            ("pr-12".into(), "PR #12".into(), "merge-base".into())
        );
    }

    #[test]
    fn descriptions_match_the_browsers_describe_diff() {
        // packages/review-editor/utils/exportFeedback.ts `describeDiff`.
        assert_eq!(Scope::Uncommitted.describe(None), "Uncommitted changes");
        assert_eq!(Scope::Staged.describe(None), "Staged changes");
        assert_eq!(Scope::Unstaged.describe(None), "Unstaged changes");
        assert_eq!(
            Scope::Branch { base: "origin/main".into() }.describe(None),
            "All changes since `origin/main` (committed + uncommitted + untracked)"
        );
        let commit = Scope::Commit { sha: SHA.into() };
        assert_eq!(commit.describe(Some("fix: login")), "Commit `1a2b3c4` — fix: login (diff vs its parent)");
        assert_eq!(commit.describe(None), "Commit `1a2b3c4` (diff vs its parent)");
        assert_eq!(commit.diff_type(), format!("commit:{SHA}"));
    }

    #[test]
    fn a_range_is_its_own_record_named_by_both_ends_and_its_count() {
        let newer = "9f8e7d6c5b4a39281706f5e4d3c2b1a098765432";
        let range = Scope::Range { from: SHA.into(), to: newer.into() };
        assert_eq!(range.id(), "range-1a2b3c4d5e6f-9f8e7d6c5b4a");
        assert_ne!(range.id(), Scope::Commit { sha: SHA.into() }.id());
        assert_ne!(range.id(), Scope::Commit { sha: newer.into() }.id());
        assert_eq!(range.title(), "Commits 1a2b3c4..9f8e7d6");
        assert_eq!(range.diff_type(), format!("range:{SHA}..{newer}"));
        assert_eq!(
            range.describe(None),
            "Commits `1a2b3c4` through `9f8e7d6` (diff vs the parent of `1a2b3c4`)"
        );
        assert_eq!(
            describe_range(SHA, newer, Some(3)),
            "Commits `1a2b3c4` through `9f8e7d6` (3 commits, diff vs the parent of `1a2b3c4`)"
        );
        let json = serde_json::to_string(&range).unwrap_or_default();
        assert_eq!(json, format!(r#"{{"kind":"range","from":"{SHA}","to":"{newer}"}}"#));
    }

    #[test]
    fn scopes_serialize_as_tagged_objects() {
        let json = serde_json::to_string(&Scope::Branch { base: "origin/main".into() }).unwrap_or_default();
        assert_eq!(json, r#"{"kind":"branch","base":"origin/main"}"#);
    }
}
