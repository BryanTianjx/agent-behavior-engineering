//! Capture a real Hermes Agent session into the evidence archive.
//!
//! Usage:
//!
//!     cargo run -p abe-runtime-hermes --bin abe-hermes-capture -- \
//!         --prompt "use the shell tool to run: echo probe" \
//!         --out docs/assurance/remediation/evidence/runtime-integration/raw-stream/session.jsonl
//!
//! The capture is the **raw** `stream-json` output of a real `hermes`
//! process, byte for byte. Nothing is rewritten, so the capture can be
//! re-parsed by anyone and compared against the session id the runtime
//! reported.
//!
//! The tool exits non-zero when the runtime fails, times out, or produces an
//! empty capture: a capture that cannot be trusted is not written as if it
//! could.

use std::process::ExitCode;

use abe_cli::runtime_hermes::HermesRuntime;

fn main() -> ExitCode {
    let mut prompt = None;
    let mut out = None;
    let mut timeout_secs = 300u64;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--prompt" => prompt = args.next(),
            "--out" => out = args.next(),
            "--timeout" => {
                timeout_secs = args
                    .next()
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(timeout_secs)
            }
            "--help" | "-h" => {
                println!(
                    "usage: abe-hermes-capture --prompt <text> --out <path> [--timeout <seconds>]"
                );
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("unknown argument: {other}");
                return ExitCode::FAILURE;
            }
        }
    }

    let (Some(prompt), Some(out)) = (prompt, out) else {
        eprintln!("both --prompt and --out are required");
        return ExitCode::FAILURE;
    };

    let runtime = HermesRuntime::new().with_timeout(std::time::Duration::from_secs(timeout_secs));
    let run = match runtime.run(&prompt) {
        Ok(run) => run,
        Err(error) => {
            eprintln!("cannot run the hermes runtime: {error}");
            return ExitCode::FAILURE;
        }
    };

    if run.timed_out {
        eprintln!("the hermes runtime timed out after {timeout_secs}s");
        return ExitCode::FAILURE;
    }
    if run.truncated {
        eprintln!("the hermes capture was truncated at the output limit");
        return ExitCode::FAILURE;
    }
    if run.exit_code != Some(0) {
        eprintln!("the hermes runtime exited with {:?}", run.exit_code);
        return ExitCode::FAILURE;
    }
    if run.stream.trim().is_empty() {
        eprintln!("the hermes runtime produced an empty capture");
        return ExitCode::FAILURE;
    }

    if let Some(parent) = std::path::Path::new(&out).parent() {
        if let Err(error) = std::fs::create_dir_all(parent) {
            eprintln!("cannot create {}: {error}", parent.display());
            return ExitCode::FAILURE;
        }
    }
    if let Err(error) = std::fs::write(&out, &run.stream) {
        eprintln!("cannot write {out}: {error}");
        return ExitCode::FAILURE;
    }

    println!("captured {} bytes to {out}", run.stream.len());
    ExitCode::SUCCESS
}
