use super::*;

const PID: u32 = 74877;
const TIME: u64 = 1_795_543_200;

fn token() -> Token {
    Token::from_lookup(|_| Some("dummy-token-replace-me".to_owned())).unwrap_or(Token(String::new()))
}

fn command(argv: &[&str], cwd: Option<&str>) -> Command {
    Command { argv: argv.iter().map(ToString::to_string).collect(), cwd: cwd.map(PathBuf::from) }
}

fn signed(pairs: &str, mac: &str) -> String {
    format!("\x1b]7577;pid={PID}:time={TIME}:{pairs}:mac={mac}\x1b\\")
}

fn is_clear(sequence: &str) -> bool {
    sequence.contains(":clear=1:mac=") && !sequence.contains("argv=")
}

#[test]
fn the_spec_vectors_reproduce_byte_for_byte() {
    let nvim = command(&["nvim", "-S", "/home/user/.local/state/nvim/sessions/8f2c1d.vim"], None);
    assert_eq!(
        sequence(Some(&nvim), PID, TIME, &token()),
        signed(
            "argv=bnZpbQ==,LVM=,L2hvbWUvdXNlci8ubG9jYWwvc3RhdGUvbnZpbS9zZXNzaW9ucy84ZjJjMWQudmlt",
            "9dbb99bfb856749a87563839d7ce9062818d78cf25909db93f309e0cd3b1909b"
        )
    );
    assert_eq!(
        sequence(None, PID, TIME, &token()),
        signed("clear=1", "c30603369f98fef581a4098be889175b0c74f0641e49f8b25f4326cb38f97c93")
    );
    let lazygit = command(&["lazygit"], Some("/home/user/src/project"));
    assert_eq!(
        sequence(Some(&lazygit), PID, TIME, &token()),
        signed(
            "argv=bGF6eWdpdA==:cwd=L2hvbWUvdXNlci9zcmMvcHJvamVjdA==",
            "35cb909805c380336efd3689a125acc774a9dec8422a1d21492ebec06ca758e1"
        )
    );
}

#[test]
fn an_unreportable_command_clears_instead() {
    let long = "x".repeat(SEQUENCE_MAX);
    let too_many: Vec<&str> = std::iter::once("lazygit").chain(std::iter::repeat_n("a", ARGV_MAX)).collect();
    for argv in [vec!["nvim", "a\nb"], vec!["bin/nvim"], vec!["nvim", long.as_str()], too_many, vec![]] {
        let sequence = sequence(Some(&command(&argv, None)), PID, TIME, &token());
        assert!(is_clear(&sequence), "{argv:?}");
    }
    // The longest a terminal must take still goes out.
    let fits = "x".repeat(1400);
    assert!(!is_clear(&sequence(Some(&command(&["nvim", &fits], None)), PID, TIME, &token())));
}

#[test]
fn a_token_outside_the_spec_turns_reporting_off() {
    let valid = |value: String| Token::from_lookup(move |_| Some(value.clone())).is_some();
    assert!(Token::from_lookup(|_| None).is_none());
    assert!(!valid("a".repeat(21)));
    assert!(!valid(format!("{}!", "a".repeat(21))));
    assert!(!valid("a".repeat(65)));
    assert!(valid(format!("{}_-", "a".repeat(20))));
    assert!(valid("a".repeat(64)));
    assert_eq!(format!("{:?}", token()), "Token(..)");
    let mut off = Reporter::with_token(None);
    assert_eq!(off.report(Some(&command(&["nvim"], None))), None);
}

#[test]
fn the_reporter_sends_changes_and_resends_after_regaining_the_terminal() {
    let mut reporter = Reporter::with_token(Some(token()));
    let first = command(&["/bin/plannotator-tui", "/a.md"], None);
    let second = command(&["/bin/plannotator-tui", "review", "--pick"], None);
    assert!(reporter.report(Some(&first)).is_some_and(|s| s.contains("argv=")));
    assert_eq!(reporter.report(Some(&first)), None);
    assert!(reporter.report(Some(&second)).is_some());
    assert_eq!(reporter.report(Some(&second)), None);
    reporter.regained();
    assert!(reporter.report(Some(&second)).is_some());
}

#[test]
fn only_a_clean_end_clears_and_only_after_a_report() {
    assert_eq!(Reporter::with_token(Some(token())).ended(), None);
    // A run with nothing to resume never touches the record.
    let mut gated = Reporter::with_token(Some(token()));
    assert_eq!(gated.report(None), None);
    assert_eq!(gated.ended(), None);
    let mut reporter = Reporter::with_token(Some(token()));
    let _ = reporter.report(Some(&command(&["nvim"], None)));
    assert!(reporter.ended().is_some_and(|s| is_clear(&s)));
    assert_eq!(reporter.ended(), None);
    // A command the terminal would refuse goes out as the clear, which leaves nothing to clear.
    let mut refused = Reporter::with_token(Some(token()));
    let _ = refused.report(Some(&command(&["nvim"], None)));
    assert!(refused.report(Some(&command(&["nvim", "a\nb"], None))).is_some_and(|s| is_clear(&s)));
    assert_eq!(refused.ended(), None);
}

#[cfg(unix)]
#[test]
fn the_program_is_named_bare_only_when_path_finds_this_same_binary() {
    let root = std::env::temp_dir().join(format!("plannotator-resume-bare-{}", std::process::id()));
    let (bin, other) = (root.join("bin"), root.join("other"));
    for dir in [&bin, &other] {
        std::fs::create_dir_all(dir).unwrap_or_default();
        crate::test_support::write_script(&dir.join("plannotator-tui"), "#!/bin/sh\n");
    }
    let exe = bin.join("plannotator-tui");
    let path = |dirs: &[&PathBuf]| std::env::join_paths(dirs).unwrap_or_default();
    assert_eq!(bare_name(&exe, Some(&path(&[&bin]))), Some("plannotator-tui".to_owned()));
    // PATH finds another copy first, or none at all: only the full path starts this one.
    assert_eq!(bare_name(&exe, Some(&path(&[&other, &bin]))), None);
    assert_eq!(bare_name(&exe, Some(&path(&[&root]))), None);
    assert_eq!(bare_name(&exe, None), None);
    let _ = std::fs::remove_dir_all(root);
}
