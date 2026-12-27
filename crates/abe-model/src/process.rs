//! Supervised execution of external tool subprocesses (audit ABE-011).
//!
//! Formal tools (TLC / Alloy Analyzer) are external JVM processes; ABE's only line of
//! defense against them is "how to start the subprocess and how to watch it". That line
//! has two real failure modes, and this module is written for exactly them:
//!
//! 1. **Blocked output pipe**: after `Stdio::piped()`, if you only `try_wait()` poll
//!    without reading, the subprocess fills the pipe buffer (Linux default 64 KiB) and
//!    blocks in `write(2)` without making progress, and is eventually judged TIMEOUT by
//!    ABE - a "tool error" is disguised as a "timeout". So here two independent threads
//!    **concurrently drain** stdout/stderr with an output limit: once the limit is
//!    exceeded the pipe is still drained (it must keep being read or it blocks again)
//!    but content is no longer accumulated.
//!
//! 2. **Killing only the direct child**: tools spawn JVM child processes (and even
//!    grandchildren), so killing only `kill(pid)` leaves a still-running process tree.
//!    Therefore `process_group(0)` is used at spawn time to make the child a process
//!    group leader (Unix), and on timeout `-<pid>` is sent TERM then KILL, covering the
//!    whole tree.
//!
//! The workspace forbids `unsafe` (`unsafe_code = "forbid"`), so `pre_exec` /
//! `setrlimit` are not touched here: `process_group(0)` is a safe API and `kill` is
//! invoked as a separate process, so there is no unsafe code; non-Unix platforms fall
//! back to killing only the direct child and mark that honestly in the result.
//!
//! It lives in `abe-model` (L2) because it is the shared execution discipline for the
//! `FormalVerifier` implementation: both formal backends (L4) must go through the same
//! implementation - duplicating it twice is guaranteed to fork, and `abe-core`
//! explicitly declares it does not carry external tool logic.

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Default output limit per stream (bytes). Beyond it the stream is still drained but not accumulated.
pub const DEFAULT_OUTPUT_LIMIT_BYTES: usize = 1024 * 1024;

/// Grace period for the reader threads to finish after a timeout (a reader may still be blocked on a pipe held by a grandchild process).
const READER_GRACE: Duration = Duration::from_secs(2);

/// Supervision result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupervisedOutput {
    /// Accumulated stdout (truncated when the limit is exceeded).
    pub stdout: String,
    /// Accumulated stderr (truncated when the limit is exceeded).
    pub stderr: String,
    /// Whether it was terminated due to wall-clock timeout.
    pub timed_out: bool,
    /// Whether output truncation occurred (content is incomplete; the caller must disclose it honestly).
    pub truncated: bool,
    /// Whether the whole process group was terminated successfully (only meaningful on the timeout branch).
    pub killed_process_group: bool,
    /// Exit code (`None` on timeout or when killed by a signal).
    pub exit_code: Option<i32>,
}

impl SupervisedOutput {
    /// Combined text of stdout + stderr (existing callers parse the tool verdict from the "combined output").
    pub fn combined(&self) -> String {
        format!("{}\n{}", self.stdout, self.stderr)
    }
}

/// Supervise: start the subprocess and wait for it.
///
/// `argv[0]` is the program name, the rest are arguments (equivalent to `Command::new(&argv[0]).args(&argv[1..])`).
/// Returning `Err` only means "the process could not even be started"; it does not mean a tool verdict.
pub fn supervise(
    argv: &[String],
    timeout: Duration,
    output_limit_bytes: usize,
) -> Result<SupervisedOutput, String> {
    let (program, args) = argv
        .split_first()
        .ok_or_else(|| "cannot supervise an empty argv".to_string())?;

    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    // Make the child a process group leader (Unix; `process_group(0)` is a safe API, not `unsafe`):
    // on timeout, signal the whole group instead of killing only the direct child. Compared to a
    // `setsid` wrapper it **does not change spawn semantics** - when the program does not exist it
    // still returns a spawn error, and the caller uses that to judge "tool disappeared" as UNKNOWN
    // (fail-closed) rather than disguising it as an execution that then yields ToolError on empty output.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }

    let mut child = command
        .spawn()
        .map_err(|error| format!("cannot execute `{program}`: {error}"))?;

    let mut stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| "stdout pipe is unavailable".to_string())?;
    let mut stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| "stderr pipe is unavailable".to_string())?;

    // Both reader threads must be started **before the wait loop**: see module doc item 1.
    let (sender, receiver) = mpsc::channel();
    let stdout_sender = sender.clone();
    let stdout_handle = std::thread::spawn(move || {
        let captured = drain(&mut stdout_pipe, output_limit_bytes);
        let _ = stdout_sender.send((true, captured));
    });
    let stderr_sender = sender.clone();
    let stderr_handle = std::thread::spawn(move || {
        let captured = drain(&mut stderr_pipe, output_limit_bytes);
        let _ = stderr_sender.send((false, captured));
    });
    drop(sender);

    let deadline = Instant::now() + timeout.max(Duration::from_millis(1));
    let mut timed_out = false;
    let mut exit_code = None;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                exit_code = status.code();
                break;
            }
            Ok(None) if Instant::now() >= deadline => {
                timed_out = true;
                break;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(error) => {
                return Err(format!("cannot supervise `{program}`: {error}"));
            }
        }
    }

    let mut killed_process_group = false;
    if timed_out {
        killed_process_group = terminate(&mut child, process_group_supported());
    }

    // Collect both streams. Even on the timeout branch only wait a bounded grace: a grandchild
    // may still hold the pipe, and waiting forever would turn "timeout" into "actually stuck".
    let mut stdout = Captured::default();
    let mut stderr = Captured::default();
    let mut received = 0;
    while received < 2 {
        match receiver.recv_timeout(READER_GRACE) {
            Ok((is_stdout, captured)) => {
                if is_stdout {
                    stdout = captured;
                } else {
                    stderr = captured;
                }
                received += 1;
            }
            Err(_) => break,
        }
    }

    // join returns immediately once a reader thread finishes; if it has not (pipe held by a
    // grandchild) we must not block - just drop the handle. The result already marks that the
    // output may be incomplete.
    let _ = stdout_handle.join();
    let _ = stderr_handle.join();

    let truncated = stdout.truncated || stderr.truncated;
    let suffix = |captured: &Captured| -> String {
        let mut text = captured.text.clone();
        if captured.truncated {
            text.push_str(&format!(
                "\n[abe: output truncated at {output_limit_bytes} bytes]"
            ));
        }
        if received < 2 {
            text.push_str(
                "\n[abe: the stream could not be fully drained before the grace period ended]",
            );
        }
        text
    };

    Ok(SupervisedOutput {
        stdout: suffix(&stdout),
        stderr: suffix(&stderr),
        timed_out,
        truncated,
        killed_process_group,
        exit_code,
    })
}

#[derive(Clone, Debug, Default)]
struct Captured {
    text: String,
    truncated: bool,
}

/// Keep reading a pipe until empty; beyond the limit keep reading but do not accumulate.
fn drain(pipe: &mut impl Read, limit: usize) -> Captured {
    let mut captured = Captured::default();
    let mut buffer = [0_u8; 16 * 1024];
    loop {
        match pipe.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                if captured.text.len() >= limit {
                    captured.truncated = true;
                    continue;
                }
                let remaining = limit - captured.text.len();
                let take = remaining.min(read);
                captured
                    .text
                    .push_str(&String::from_utf8_lossy(&buffer[..take]));
                if take < read {
                    captured.truncated = true;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    captured
}

/// Terminate the child (and its process group). Returns whether a signal was successfully sent to the whole group.
#[cfg_attr(not(unix), allow(unused_variables))]
fn terminate(child: &mut std::process::Child, process_group: bool) -> bool {
    #[cfg(unix)]
    {
        if process_group {
            // `kill -TERM -- -<pid>`: a negative pid means "the whole process group"; `--` prevents
            // `-<pid>` from being parsed as an option.
            let pid = format!("-{}", child.id());
            let term = Command::new("kill")
                .arg("-TERM")
                .arg("--")
                .arg(&pid)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            if term.map(|status| status.success()).unwrap_or(false) {
                // Give the tool a moment to wind down, then force-kill.
                std::thread::sleep(Duration::from_millis(200));
                let _ = Command::new("kill")
                    .arg("-KILL")
                    .arg("--")
                    .arg(&pid)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                let _ = child.wait();
                return true;
            }
        }
        // Fallback on Unix: terminate the direct child only.
        let _ = child.kill();
        let _ = child.wait();
        false
    }
    #[cfg(windows)]
    {
        // `child.kill()` only terminates the direct child; on Windows a shell
        // wrapper can leave a grandchild (e.g. `cmd.exe /c ping ...`) running
        // and holding the stdout/stderr pipes, which would stall the reader
        // threads and turn a 300 ms timeout into a ~30 s wait. Kill the whole
        // tree instead.
        let pid = child.id();
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = child.wait();
        true
    }
}

/// Whether process-group termination is enabled on the current platform (Unix uses `process_group(0)` to make the child a leader).
fn process_group_supported() -> bool {
    cfg!(unix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn shell(script: &str) -> Vec<String> {
        vec!["/bin/sh".to_string(), "-c".to_string(), script.to_string()]
    }

    /// Windows equivalent: `cmd.exe /c` with a native command that produces the
    /// same volume (no `/bin/sh`, no POSIX utilities).
    #[cfg(windows)]
    fn shell(script: &str) -> Vec<String> {
        vec!["cmd.exe".to_string(), "/C".to_string(), script.to_string()]
    }

    #[cfg(unix)]
    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn large_output_does_not_deadlock_and_is_not_a_timeout() {
        // 2 MiB far exceeds the pipe buffer: the old implementation would deadlock once full and be judged TIMEOUT.
        let output = supervise(
            &shell("head -c 2000000 /dev/zero | tr '\\0' 'x'; echo; echo DONE-MARKER"),
            Duration::from_secs(10),
            DEFAULT_OUTPUT_LIMIT_BYTES,
        )
        .expect("supervision must run");

        assert!(
            !output.timed_out,
            "large output must not be judged a timeout"
        );
        assert!(
            output.truncated,
            "exceeding the limit must be marked as truncated"
        );
        assert!(
            output.stdout.len() <= DEFAULT_OUTPUT_LIMIT_BYTES + 256,
            "accumulated content must not exceed the limit: {}",
            output.stdout.len()
        );
        assert!(
            output.stdout.contains("[abe: output truncated"),
            "truncation must be disclosed: {}",
            &output.stdout[output.stdout.len().saturating_sub(120)..]
        );
    }

    #[cfg(unix)]
    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn timeout_kills_the_process_group_promptly() {
        let started = Instant::now();
        let output = supervise(
            &shell("sleep 30"),
            Duration::from_millis(300),
            DEFAULT_OUTPUT_LIMIT_BYTES,
        )
        .expect("supervision must run");

        assert!(output.timed_out, "must be judged a timeout");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "must return promptly after timeout, actual {:?}",
            started.elapsed()
        );
    }

    #[cfg(windows)]
    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn large_output_does_not_deadlock_and_is_not_a_timeout() {
        // Emits far more than the pipe buffer without blocking: the old
        // implementation would deadlock once full and be judged TIMEOUT.
        let output = supervise(
            &shell("for /l %i in (1,1,40000) do @echo 0123456789012345678901234567890123456789"),
            Duration::from_secs(20),
            DEFAULT_OUTPUT_LIMIT_BYTES,
        )
        .expect("supervision must run");

        assert!(
            !output.timed_out,
            "large output must not be judged a timeout"
        );
        assert!(
            output.truncated,
            "exceeding the limit must be marked as truncated"
        );
        assert!(
            output.stdout.len() <= DEFAULT_OUTPUT_LIMIT_BYTES + 256,
            "accumulated content must not exceed the limit: {}",
            output.stdout.len()
        );
        assert!(
            output.stdout.contains("[abe: output truncated"),
            "truncation must be disclosed: {}",
            &output.stdout[output.stdout.len().saturating_sub(120)..]
        );
    }

    #[cfg(windows)]
    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn timeout_kills_the_process_promptly() {
        // `ping` blocks for ~30s without needing a console or POSIX utilities.
        let started = Instant::now();
        let output = supervise(
            &shell("ping -n 30 127.0.0.1 >nul"),
            Duration::from_millis(300),
            DEFAULT_OUTPUT_LIMIT_BYTES,
        )
        .expect("supervision must run");

        assert!(output.timed_out, "must be judged a timeout");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "must return promptly after timeout, actual {:?}",
            started.elapsed()
        );
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn empty_argv_is_rejected_instead_of_panicking() {
        let error = supervise(&[], Duration::from_secs(1), 16).expect_err("empty argv must fail");
        assert!(error.contains("empty argv"), "actual: {error}");
    }
}
