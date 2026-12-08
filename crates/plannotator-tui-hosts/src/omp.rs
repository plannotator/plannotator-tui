//! Oh My Pi (OMP): a pi harness with pi's session format and layout, rooted at
//! `~/.omp/agent/sessions` (`PI_CODING_AGENT_SESSION_DIR` / `PI_CODING_AGENT_DIR` apply
//! unchanged: OMP reuses pi's variable names, `oh-my-pi/packages/coding-agent/src/cli/args.ts`).
//! Under Herdr, the exact transcript path arrives as `agent_session` and no discovery runs.

use std::path::{Path, PathBuf};

use crate::{Message, pi};

/// The agent directory relative to `$HOME`.
pub const DEFAULT_AGENT_DIR: &str = ".omp/agent";

/// The exact OMP session id, preferring OMP's current home/temp/absolute cwd bucket.
pub fn find_transcript_by_id(
    sessions_dir: &Path,
    cwd: &Path,
    home: &Path,
    temp: &Path,
    session_id: &str,
) -> Result<Option<PathBuf>, crate::HostError> {
    let preferred: Vec<PathBuf> =
        encoded_dirs(cwd, home, temp).into_iter().map(|dir| sessions_dir.join(dir)).collect();
    pi::find_transcript_by_id_in(sessions_dir, &preferred, session_id)
}

/// The buckets OMP files `cwd` under, current name first (`getDefaultSessionDirName` in
/// `packages/coding-agent/src/session/session-paths.ts`): `-tmp-<rel>` under the temp root,
/// checked first because it nests inside home on Windows, else `-<rel>` under home, else
/// `--<abs>--`. A temp cwd inside home also lists the `-<rel>` name OMP wrote before it
/// checked temp first. All three paths are compared as real paths, as OMP does, so a
/// symlinked home or macOS's `/var` → `/private/var` land in the same bucket.
fn encoded_dirs(cwd: &Path, home: &Path, temp: &Path) -> Vec<String> {
    let normalized =
        |path: &Path| real(path).to_string_lossy().replace('\\', "/").trim_end_matches('/').to_owned();
    let cwd = normalized(cwd);
    let relative = |root: &Path| {
        let root = normalized(root);
        let compare = |value: &str| {
            if cfg!(windows) { value.to_ascii_lowercase() } else { value.to_owned() }
        };
        if compare(&cwd) == compare(&root) {
            return Some(String::new());
        }
        let prefix = format!("{root}/");
        compare(&cwd)
            .strip_prefix(&compare(&prefix))
            .and_then(|suffix| cwd.get(cwd.len().saturating_sub(suffix.len())..))
            .map(str::to_owned)
    };
    let encode = |prefix: &str, relative: &str| {
        let relative = relative.replace(['/', '\\', ':'], "-");
        if relative.is_empty() {
            prefix.to_owned()
        } else if prefix.ends_with('-') {
            format!("{prefix}{relative}")
        } else {
            format!("{prefix}-{relative}")
        }
    };
    match (relative(temp), relative(home)) {
        (Some(in_temp), Some(in_home)) => vec![encode("-tmp", &in_temp), encode("-", &in_home)],
        (Some(in_temp), None) => vec![encode("-tmp", &in_temp)],
        (None, Some(in_home)) => vec![encode("-", &in_home)],
        (None, None) => {
            vec![format!("--{}--", cwd.strip_prefix('/').unwrap_or(&cwd).replace(['/', '\\', ':'], "-"))]
        }
    }
}

/// OMP's `resolveEquivalentPath`: the real path, a missing tail joined to its nearest
/// existing ancestor's real path, else the path as given; without the verbatim prefix
/// `canonicalize` adds on Windows and `realpathSync` does not.
fn real(path: &Path) -> PathBuf {
    let mut missing = Vec::new();
    let mut current = path;
    loop {
        if let Ok(found) = std::fs::canonicalize(current) {
            let mut found = without_verbatim_prefix(found);
            found.extend(missing.iter().rev());
            return found;
        }
        match (current.parent(), current.file_name()) {
            (Some(parent), Some(name)) => {
                missing.push(name);
                current = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

fn without_verbatim_prefix(path: PathBuf) -> PathBuf {
    if !cfg!(windows) {
        return path;
    }
    let plain = match path.to_string_lossy().strip_prefix(r"\\?\") {
        Some(rest) if rest.get(..4).is_some_and(|unc| unc.eq_ignore_ascii_case(r"UNC\")) => {
            rest.get(4..).map(|share| PathBuf::from(format!(r"\\{share}")))
        }
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => Some(PathBuf::from(rest)),
        _ => None,
    };
    plain.unwrap_or(path)
}

/// The newest OMP session for `cwd`; pi's rules over OMP's root.
pub fn find_transcript(sessions_dir: &Path, cwd: &Path) -> Option<PathBuf> {
    pi::find_transcript(sessions_dir, cwd)
}

/// The newest OMP session for `cwd`, preferring OMP's temp/home/absolute cwd buckets
/// before pi's `--<cwd>--` bucket, legacy flat files, and the newest session anywhere.
pub fn find_transcript_for(sessions_dir: &Path, cwd: &Path, home: &Path, temp: &Path) -> Option<PathBuf> {
    let mut preferred: Vec<PathBuf> =
        encoded_dirs(cwd, home, temp).into_iter().map(|dir| sessions_dir.join(dir)).collect();
    preferred.push(sessions_dir.join(pi::encoded_dir(cwd)));
    pi::find_transcript_in(sessions_dir, &preferred, cwd)
}

/// OMP writes pi's entries; the same reader applies.
pub fn parse_messages(jsonl: &str, n: usize) -> Vec<Message> {
    pi::parse_messages(jsonl, n)
}
