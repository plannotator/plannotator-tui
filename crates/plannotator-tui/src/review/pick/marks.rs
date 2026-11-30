//! Marked commits: `mark-commit` (Space) marks the commit under the cursor or unmarks it,
//! and Enter then reviews every commit from the newest mark to the oldest, the rows between
//! included, as one review ([`Scope::Range`]). One mark is that commit alone. Marks are kept
//! by commit id, so they stay where they were through `r` and older pages.

use plannotator_tui_review::Scope;

use super::rows::{Kind, Row};

#[derive(Debug, Default, Clone)]
pub(super) struct Marks(Vec<String>);

/// The commit id of a commit row.
fn sha(row: &Row) -> Option<&str> {
    match &row.kind {
        Kind::Commit(commit) => Some(&commit.sha),
        _ => None,
    }
}

impl Marks {
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    /// Mark `row`'s commit, or unmark it. False when the row is not a commit.
    pub(super) fn toggle(&mut self, row: &Row) -> bool {
        let Some(sha) = sha(row) else { return false };
        if let Some(at) = self.0.iter().position(|marked| marked == sha) {
            self.0.remove(at);
        } else {
            self.0.push(sha.to_owned());
        }
        true
    }

    pub(super) fn has(&self, row: &Row) -> bool {
        sha(row).is_some_and(|sha| self.0.iter().any(|marked| marked == sha))
    }

    /// Forget the marks on commits no longer listed: amended or rebased away before a reload.
    pub(super) fn keep_listed(&mut self, rows: &[Row]) {
        self.0.retain(|marked| rows.iter().any(|row| sha(row) == Some(marked.as_str())));
    }

    /// The rows from the newest mark to the oldest, as `(first, last)` indexes into `rows`
    /// (newest first, so `first <= last`); `None` with no mark listed.
    pub(super) fn span(&self, rows: &[Row]) -> Option<(usize, usize)> {
        let mut marked = rows.iter().enumerate().filter(|(_, row)| self.has(row)).map(|(i, _)| i);
        let first = marked.next()?;
        Some((first, marked.next_back().unwrap_or(first)))
    }

    /// Whether `index` is in the span, between the marks or on one.
    pub(super) fn covers(&self, rows: &[Row], index: usize) -> bool {
        self.span(rows).is_some_and(|(first, last)| (first..=last).contains(&index))
    }

    /// The range Enter reviews when two or more commits are marked: from the oldest marked
    /// (the last row) to the newest (the first), and how many commit rows that spans.
    pub(super) fn range(&self, rows: &[Row]) -> Option<(Scope, usize)> {
        let (first, last) = self.span(rows)?;
        if first == last {
            return None;
        }
        let to = rows.get(first).and_then(sha)?.to_owned();
        let from = rows.get(last).and_then(sha)?.to_owned();
        let count =
            rows.get(first..=last).map_or(0, |span| span.iter().filter(|row| sha(row).is_some()).count());
        Some((Scope::Range { from, to }, count))
    }
}
