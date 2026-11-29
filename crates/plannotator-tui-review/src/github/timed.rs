//! Running `gh` with a deadline. A `gh` that stops answering (a stalled connection, say)
//! is killed once the deadline passes, so its caller can say what happened instead of
//! waiting for ever. Its input is written, and its output read, on threads of their own, so
//! neither a `gh` that does not read nor one that writes a lot can hold the wait up.

use std::io::Write as _;
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How a timed run ended.
#[derive(Debug)]
pub(crate) enum Ran {
    /// `gh` exited; `written` is how handing it `input` went.
    Done { output: Output, written: std::io::Result<()> },
    /// The deadline passed and `gh` was killed.
    TimedOut,
}

/// Run `cmd` with `input` on its stdin (none: no stdin), giving up after `timeout`.
pub(crate) fn run(mut cmd: Command, input: Option<Vec<u8>>, timeout: Duration) -> std::io::Result<Ran> {
    cmd.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn()?;
    let writer = child
        .stdin
        .take()
        .zip(input)
        .map(|(mut stdin, bytes)| std::thread::spawn(move || stdin.write_all(&bytes)));
    let stdout = child.stdout.take().map(|mut out| std::thread::spawn(move || read_all(&mut out)));
    let stderr = child.stderr.take().map(|mut err| std::thread::spawn(move || read_all(&mut err)));
    let Some(status) = wait(&mut child, timeout)? else {
        // The readers end once the killed `gh` closes its pipes; nothing waits for them.
        return Ok(Ran::TimedOut);
    };
    let written =
        writer.map_or(Ok(()), |w| w.join().unwrap_or_else(|_| Err(std::io::Error::other("panicked"))));
    let output = Output { status, stdout: joined(stdout), stderr: joined(stderr) };
    Ok(Ran::Done { output, written })
}

/// The child's exit status, or `None` once `timeout` passes, after killing it.
fn wait(child: &mut Child, timeout: Duration) -> std::io::Result<Option<ExitStatus>> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if start.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn read_all(from: &mut impl std::io::Read) -> Vec<u8> {
    let mut bytes = Vec::new();
    let _ = from.read_to_end(&mut bytes);
    bytes
}

fn joined(reader: Option<JoinHandle<Vec<u8>>>) -> Vec<u8> {
    reader.and_then(|r| r.join().ok()).unwrap_or_default()
}

#[cfg(all(test, unix))]
#[allow(clippy::expect_used, clippy::panic, reason = "tests assert by panicking")]
mod tests {
    use super::*;

    fn sh(script: &str) -> Command {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", script]);
        cmd
    }

    #[test]
    fn a_gh_that_does_not_answer_is_stopped_at_the_deadline() {
        let start = Instant::now();
        let ran = run(sh("exec sleep 30"), Some(b"{}".to_vec()), Duration::from_millis(200)).expect("runs");
        assert!(matches!(ran, Ran::TimedOut), "{ran:?}");
        assert!(start.elapsed() < Duration::from_secs(10), "{:?}", start.elapsed());
    }

    #[test]
    fn input_reaches_it_and_its_output_comes_back() {
        let ran = run(sh("cat; echo oops >&2"), Some(b"{\"a\":1}".to_vec()), Duration::from_secs(30))
            .expect("runs");
        let Ran::Done { output, written } = ran else { panic!("finished") };
        assert!(output.status.success() && written.is_ok());
        assert_eq!((output.stdout.as_slice(), output.stderr.as_slice()), (&b"{\"a\":1}"[..], &b"oops\n"[..]));
    }
}
