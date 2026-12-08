//! OMP reads exactly like pi, from its own root.

#![allow(clippy::expect_used, reason = "tests assert by panicking")]

use std::path::{Path, PathBuf};

use plannotator_tui_hosts::{Role, omp, pi};

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

#[test]
fn omp_sessions_resolve_and_parse_with_pis_rules() {
    let root = fixtures().join("pi-sessions");
    let found = omp::find_transcript(&root, Path::new("/work/project")).expect("a session for the cwd");
    assert_eq!(found, pi::find_transcript(&root, Path::new("/work/project")).expect("pi agrees"));
    let text = std::fs::read_to_string(&found).expect("session");
    let messages = omp::parse_messages(&text, 25);
    assert_eq!(messages, pi::parse_messages(&text, 25));
    assert!(messages.iter().any(|m| m.role == Role::Assistant));
    assert_eq!(omp::DEFAULT_AGENT_DIR, ".omp/agent");
}

/// OMP discovery is pi's function, so the last-written session wins here too.
#[test]
fn omp_ranks_candidates_by_last_write_like_pi() {
    let root = std::env::temp_dir().join(format!("plannotator-tui-omp-mtime-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let bucket = root.join(pi::encoded_dir(Path::new("/work/project")));
    std::fs::create_dir_all(&bucket).expect("bucket");
    let session = |id: &str| {
        format!(
            concat!(
                r#"{{"type":"session","version":3,"id":"{0}","cwd":"/work/project"}}"#,
                "\n",
                r#"{{"type":"message","id":"m-{0}","parentId":null,"#,
                r#""message":{{"role":"assistant","content":[{{"type":"text","text":"{0}"}}]}}}}"#,
                "\n",
            ),
            id
        )
    };
    let resumed = bucket.join("2026-08-28T10-00-00-000Z_01a00000-0000-7000-8000-00000000000a.jsonl");
    let idle = bucket.join("2026-08-29T10-00-00-000Z_01a00000-0000-7000-8000-00000000000b.jsonl");
    std::fs::write(&resumed, session("a")).expect("write");
    std::fs::write(&idle, session("b")).expect("write");
    let at = |seconds: u64| std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
    let set = |path: &PathBuf, seconds: u64| {
        std::fs::File::options()
            .write(true)
            .open(path)
            .expect("open")
            .set_modified(at(seconds))
            .expect("mtime");
    };
    set(&idle, 1_000_000);
    set(&resumed, 1_000_060);

    assert_eq!(omp::find_transcript(&root, Path::new("/work/project")).expect("found"), resumed);
    std::fs::remove_dir_all(&root).expect("cleanup");
}

#[test]
fn omp_prefers_its_home_relative_cwd_bucket_over_newer_sessions_elsewhere() {
    let root = std::env::temp_dir().join(format!("plannotator-tui-omp-bucket-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let home = Path::new("/Users/me");
    let temp = Path::new("/tmp");
    let cwd = Path::new("/Users/me/dev/proj");
    let matching_bucket = root.join("-dev-proj");
    let other_bucket = root.join("-dev-other");
    std::fs::create_dir_all(&matching_bucket).expect("matching bucket");
    std::fs::create_dir_all(&other_bucket).expect("other bucket");
    let session = |id: &str, dir: &str| {
        format!(
            concat!(
                r#"{{"type":"session","version":3,"id":"{0}","cwd":"{1}"}}"#,
                "\n",
                r#"{{"type":"message","id":"m-{0}","parentId":null,"#,
                r#""message":{{"role":"assistant","content":[{{"type":"text","text":"{0}"}}]}}}}"#,
                "\n",
            ),
            id, dir
        )
    };
    let mine = matching_bucket.join("2026-08-28T10-00-00-000Z_01a00000-0000-7000-8000-00000000000a.jsonl");
    let newer_other =
        other_bucket.join("2026-08-29T10-00-00-000Z_01a00000-0000-7000-8000-00000000000b.jsonl");
    std::fs::write(&mine, session("mine", "/Users/me/dev/proj")).expect("write");
    std::fs::write(&newer_other, session("other", "/Users/me/dev/other")).expect("write");
    let at = |seconds: u64| std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
    let set = |path: &PathBuf, seconds: u64| {
        std::fs::File::options()
            .write(true)
            .open(path)
            .expect("open")
            .set_modified(at(seconds))
            .expect("mtime");
    };
    set(&mine, 1_000_000);
    set(&newer_other, 1_000_060);

    assert_eq!(omp::find_transcript_for(&root, cwd, home, temp).as_deref(), Some(mine.as_path()));
    std::fs::remove_dir_all(&root).expect("cleanup");
}

fn write_session(path: &Path, cwd: &str, seconds: u64) {
    std::fs::create_dir_all(path.parent().expect("bucket")).expect("bucket");
    let header = serde_json::json!({ "type": "session", "version": 3, "id": "s", "cwd": cwd });
    let reply = serde_json::json!({
        "type": "message", "id": "m", "parentId": null,
        "message": { "role": "assistant", "content": [{ "type": "text", "text": cwd }] },
    });
    std::fs::write(path, format!("{header}\n{reply}\n")).expect("write");
    let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
    std::fs::File::options().write(true).open(path).expect("open").set_modified(at).expect("mtime");
}

/// Windows puts the temp root inside home; current OMP checks temp first and files a cwd
/// there under `-tmp-<rel>`, while OMP before that filed it under `-<rel from home>`.
#[test]
fn omp_files_a_temp_cwd_inside_home_under_tmp_before_its_older_home_name() {
    let root = std::env::temp_dir().join(format!("plannotator-tui-omp-temp-in-home-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let home = Path::new("/Users/me");
    let temp = Path::new("/Users/me/AppData/Local/Temp");
    let cwd = Path::new("/Users/me/AppData/Local/Temp/scratch");
    let current =
        root.join("-tmp-scratch/2026-08-28T10-00-00-000Z_01a00000-0000-7000-8000-00000000000a.jsonl");
    let older_name = root.join(
        "-AppData-Local-Temp-scratch/2026-08-27T10-00-00-000Z_01a00000-0000-7000-8000-00000000000c.jsonl",
    );
    let newer_other =
        root.join("-dev-other/2026-08-29T10-00-00-000Z_01a00000-0000-7000-8000-00000000000b.jsonl");
    write_session(&older_name, "/Users/me/AppData/Local/Temp/scratch", 1_000_000);
    write_session(&newer_other, "/Users/me/dev/other", 1_000_120);
    assert_eq!(omp::find_transcript_for(&root, cwd, home, temp).as_deref(), Some(older_name.as_path()));
    write_session(&current, "/Users/me/AppData/Local/Temp/scratch", 1_000_060);
    assert_eq!(omp::find_transcript_for(&root, cwd, home, temp).as_deref(), Some(current.as_path()));
    std::fs::remove_dir_all(&root).expect("cleanup");
}

/// OMP names buckets from real paths: with `$HOME` a symlink, the cwd the agent reports
/// (its real path) is still home-relative.
#[cfg(unix)]
#[test]
fn omp_resolves_a_symlinked_home_before_naming_the_bucket() {
    let root = std::env::temp_dir().join(format!("plannotator-tui-omp-linked-home-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let real_home = root.join("real home");
    let linked_home = root.join("linked home");
    let cwd = real_home.join("dev/proj");
    std::fs::create_dir_all(&cwd).expect("cwd");
    std::os::unix::fs::symlink(&real_home, &linked_home).expect("symlink");
    let cwd = cwd.canonicalize().expect("real cwd");
    let sessions = root.join("sessions");
    let mine = sessions.join("-dev-proj/2026-08-28T10-00-00-000Z_01a00000-0000-7000-8000-00000000000a.jsonl");
    let newer_other =
        sessions.join("-dev-other/2026-08-29T10-00-00-000Z_01a00000-0000-7000-8000-00000000000b.jsonl");
    write_session(&mine, &cwd.to_string_lossy(), 1_000_000);
    write_session(&newer_other, "/elsewhere", 1_000_060);
    let temp = root.join("no temp here");
    assert_eq!(
        omp::find_transcript_for(&sessions, &cwd, &linked_home, &temp).as_deref(),
        Some(mine.as_path())
    );
    std::fs::remove_dir_all(&root).expect("cleanup");
}
