//! `abe trace` end-to-end acceptance (ABE-VIS-001 §9 Phase 3).
//!
//! Coverage:
//! - reconstruct the timeline from real event files and output five kinds of derived views;
//! - out-of-order events keep the existing verdict (`ABE-CONF-013` + `PARTIAL`), not escalated because of visualization;
//! - `--store` idempotently persists the execution trace; `--out-dir` writes views to disk;
//! - unknown views / nonexistent payload roots fail explicitly.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("abe-trace-cli-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir is creatable");
    dir
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_abe"))
        .args(args)
        .current_dir(repo_root())
        .output()
        .expect("the abe binary is runnable")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn fixture(name: &str, file: &str) -> String {
    repo_root()
        .join("fixtures/conformance")
        .join(name)
        .join(file)
        .to_string_lossy()
        .to_string()
}

const CONTRACT: &str = "examples/tool-agent/generated/tool-agent.contract.json";

#[test]
fn json_output_carries_timeline_and_existing_judgement() {
    let output = run(&[
        "trace",
        "--contract",
        CONTRACT,
        "--events",
        &fixture("out-of-order-events", "events.json"),
        "--evidence",
        &fixture("out-of-order-events", "evidence.json"),
        "--view",
        "timeline",
        "--json",
    ]);
    assert!(
        output.status.success(),
        "abe trace failed: {}",
        stderr(&output)
    );

    let value: serde_json::Value =
        serde_json::from_str(&stdout(&output)).expect("stdout is valid JSON");
    assert_eq!(value["collection"]["accepted"], 7);
    assert_eq!(value["collection"]["duplicates"], 0);
    let timeline = &value["timelines"][0];
    assert_eq!(timeline["execution_id"], "exec-1");
    assert_eq!(timeline["events"], 7);
    assert_eq!(timeline["out_of_order"], true);
    assert_eq!(timeline["late_events"], 3);
    assert_eq!(timeline["status"], "PARTIAL");
    assert_eq!(timeline["duration_seconds"], 6);
    assert!(
        timeline["diagnostics"]
            .as_array()
            .expect("diagnostics is an array")
            .iter()
            .any(|code| code == "ABE-CONF-013"),
        "the existing out-of-order judgement must be preserved: {timeline}"
    );

    let view = &value["views"][0];
    assert_eq!(view["kind"], "timeline");
    assert_eq!(view["is_derived_view"], true);
    assert_eq!(
        view["rule_set_version"],
        abe_conformance::RUNTIME_VIEW_RULE_SET_VERSION
    );
    assert!(view["content"]
        .as_str()
        .expect("content is a string")
        .starts_with("flowchart LR"));
    assert!(!view["known_semantic_losses"]
        .as_array()
        .expect("losses is an array")
        .is_empty());
}

#[test]
fn out_dir_and_store_are_written_idempotently() {
    let out = scratch_dir("views");
    let store = out.join("trace.sqlite");
    let out_dir = out.join("views");
    let base_args = [
        "trace",
        "--contract",
        CONTRACT,
        "--events",
        &fixture("out-of-order-events", "events.json"),
        "--view",
        "all",
        "--out-dir",
        out_dir.to_str().expect("utf-8 path"),
        "--store",
        store.to_str().expect("utf-8 path"),
    ];

    let first = run(&base_args);
    assert!(
        first.status.success(),
        "abe trace failed: {}",
        stderr(&first)
    );
    assert!(
        stdout(&first).contains("trace store: 7 new event(s) persisted"),
        "stdout: {}",
        stdout(&first)
    );
    for view in [
        "timeline",
        "sequence",
        "agent_state",
        "tool_trace",
        "recovery",
    ] {
        let path = out_dir.join(format!("exec-1.{view}.mmd"));
        let content = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("missing {}: {e}", path.display()));
        assert!(!content.trim().is_empty());
    }
    let recovery =
        std::fs::read_to_string(out_dir.join("exec-1.recovery.mmd")).expect("recovery readable");
    assert!(recovery.contains("no durable recovery boundary observed"));
    let state =
        std::fs::read_to_string(out_dir.join("exec-1.agent_state.mmd")).expect("state readable");
    assert!(state.starts_with("stateDiagram-v2"));

    // Write the same trace again: idempotent, no new events.
    let second = run(&base_args);
    assert!(
        second.status.success(),
        "second run failed: {}",
        stderr(&second)
    );
    assert!(
        stdout(&second).contains("trace store: 0 new event(s) persisted"),
        "stdout: {}",
        stdout(&second)
    );
    assert!(std::fs::metadata(&store).expect("store exists").len() > 0);
}

#[test]
fn source_trace_digest_is_identical_across_two_cli_runs() {
    // QA-004's original observation: two `abe trace` runs on the same events once produced different digests (collection time was wall-clock).
    // The digest is now the event-set identity; two real CLI runs must agree, and each view's digest must match the timeline's.
    let events = fixture("out-of-order-events", "events.json");
    let args = [
        "trace",
        "--contract",
        CONTRACT,
        "--events",
        &events,
        "--json",
    ];

    let first = run(&args);
    assert!(
        first.status.success(),
        "first run failed: {}",
        stderr(&first)
    );
    // The collection timestamp is a wall clock with second precision: the two runs must cross a one-second boundary for this case to truly distinguish
    // "digest includes collection time" from "digest = event-set identity". Otherwise both timestamps are the same and the case is insensitive to the former.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let second = run(&args);
    assert!(
        second.status.success(),
        "second run failed: {}",
        stderr(&second)
    );

    let first_value: serde_json::Value =
        serde_json::from_str(&stdout(&first)).expect("first stdout is valid JSON");
    let second_value: serde_json::Value =
        serde_json::from_str(&stdout(&second)).expect("second stdout is valid JSON");
    let digest_of = |value: &serde_json::Value| -> String {
        value["timelines"][0]["source_trace_digest"]
            .as_str()
            .expect("the timeline carries a source trace digest")
            .to_string()
    };
    let first_digest = digest_of(&first_value);
    assert!(!first_digest.is_empty(), "the digest must not be empty");
    assert_eq!(
        first_digest,
        digest_of(&second_value),
        "the trace digest is the event-set identity: it must be reproducible across runs"
    );

    for view in first_value["views"].as_array().expect("views is an array") {
        assert_eq!(
            view["source_trace_digest"]
                .as_str()
                .expect("view digest is a string"),
            first_digest,
            "view {} must carry the timeline digest",
            view["kind"]
        );
    }
}

#[test]
fn unknown_view_and_missing_payload_root_fail_explicitly() {
    let output = run(&[
        "trace",
        "--contract",
        CONTRACT,
        "--events",
        &fixture("out-of-order-events", "events.json"),
        "--view",
        "does-not-exist",
    ]);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("unknown view `does-not-exist`"),
        "stderr: {}",
        stderr(&output)
    );

    let output = run(&[
        "trace",
        "--contract",
        CONTRACT,
        "--events",
        &fixture("out-of-order-events", "events.json"),
        "--payload-root",
        "/definitely/not/a/directory",
    ]);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("is not a directory"),
        "stderr: {}",
        stderr(&output)
    );
}
