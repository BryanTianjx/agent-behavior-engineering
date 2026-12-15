//! Entry-level acceptance tests for `abe conformance --payload-root`.
//!
//! Cover four behaviors of t_19e646b0:
//! - with a payload root → recompute `integrity_digest`: a forged payload → `ABE-CONF-016` + `NON_CONFORMANT`;
//! - without a payload root → keep envelope-level checks and disclose in `assurance_note` that the digest was not recomputed;
//! - bytes covered by the declared digest (honest payload) → no forgery reported;
//! - payload root present but a `payload_ref` missing → `PARTIAL` + `ABE-CONF-016` (evidence incomplete);
//! - payload root absent → fail explicitly, never disguise "payload unreadable" as a check result.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture_dir() -> PathBuf {
    repo_root().join("fixtures/conformance/forged-digest")
}

fn run_conformance(payload_root: Option<&Path>) -> Output {
    let contract = repo_root().join("examples/tool-agent/generated/tool-agent.contract.json");
    let fixture = fixture_dir();
    let mut command = Command::new(env!("CARGO_BIN_EXE_abe"));
    command
        .arg("conformance")
        .arg("--contract")
        .arg(contract)
        .arg("--events")
        .arg(fixture.join("events.json"))
        .arg("--evidence")
        .arg(fixture.join("evidence.json"))
        .arg("--json");
    if let Some(root) = payload_root {
        command.arg("--payload-root").arg(root);
    }
    command.output().expect("the abe binary is runnable")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// AC3: with a payload root, an altered payload must be judged non-conformant.
#[test]
fn forged_payload_is_non_conformant_with_a_payload_root() {
    let output = run_conformance(Some(&fixture_dir()));
    let text = stdout(&output);
    assert!(
        output.status.success(),
        "the conformance command should exit normally, stderr: {}",
        stderr(&output)
    );
    assert!(
        text.contains("\"status\": \"NON_CONFORMANT\""),
        "with a payload root the verdict should be NON_CONFORMANT, actual output:\n{text}"
    );
    assert!(
        text.contains("ABE-EVID-004"),
        "with a payload root it should report ABE-EVID-004, actual output:\n{text}"
    );
}

/// AC1: without a payload root, behavior is unchanged and the non-recomputation of the digest must be disclosed.
#[test]
fn absent_payload_root_discloses_unverified_digest() {
    let output = run_conformance(None);
    let text = stdout(&output);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(
        text.contains("NOT re-verified"),
        "without a payload root, non-recomputation of the digest must be disclosed, actual output:\n{text}"
    );
    assert!(
        !text.contains("ABE-CONF-016"),
        "without a payload root, a digest mismatch must not be reported out of thin air, actual output:\n{text}"
    );
}

/// AC4 reverse guarantee: an honest payload must not be reported forged, but producer-only
/// evidence still leaves the verdict PARTIAL until the consumer verifies it.
#[test]
fn digest_matching_payload_does_not_forge_but_evidence_needs_verification() {
    let root = fixture_dir().join("digest-matching-payload");
    let output = run_conformance(Some(&root));
    let text = stdout(&output);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(
        !text.contains("ABE-CONF-016"),
        "when the payload matches the declared digest, no forgery may be reported, actual output:\\n{text}"
    );
    assert!(
        text.contains("\"status\": \"PARTIAL\""),
        "producer-only evidence must yield PARTIAL until the consumer verifies it, actual output:\\n{text}"
    );
    assert!(
        text.contains("verification"),
        "the report must name the consumer-verification gap, actual output:\\n{text}"
    );
}

/// Payload root present but a `payload_ref` missing: evidence incomplete → `PARTIAL` + `ABE-CONF-016`.
///
/// Pins down "payload unavailable ≠ digest mismatch": a missing payload yields only an error-level diagnostic and "partial conformance",
/// and must not be escalated to `NON_CONFORMANT` (regression guard against QA-001 documentation drift).
#[test]
fn missing_payload_reference_is_partial_not_non_conformant() {
    let honest = fixture_dir().join("digest-matching-payload/payload");
    let root = std::env::temp_dir().join(format!(
        "abe-conformance-missing-payload-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("payload")).expect("temp payload root is creatable");
    // Both honest payloads are in place; only `payload/tool-result.json` referenced by `ev-tool-1` is missing.
    for name in ["capability.json", "acceptance.json"] {
        std::fs::copy(honest.join(name), root.join("payload").join(name))
            .expect("honest payload is copyable");
    }

    let output = run_conformance(Some(&root));
    let _ = std::fs::remove_dir_all(&root);

    let printed = stdout(&output);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(
        printed.contains("\"status\": \"PARTIAL\""),
        "a missing payload can only be judged PARTIAL, actual output:\n{printed}"
    );
    assert!(
        printed.contains("ABE-CONF-016"),
        "a missing payload must be reported as ABE-CONF-016, actual output:\n{printed}"
    );
    assert!(
        printed.contains("is unavailable"),
        "the diagnostic should state that the payload is unavailable, actual output:\n{printed}"
    );
    assert!(
        !printed.contains("NON_CONFORMANT"),
        "an unavailable payload is not a violation and must not be judged NON_CONFORMANT, actual output:\n{printed}"
    );
}

/// Payload root pointing to a nonexistent directory: a usage error must fail explicitly.
#[test]
fn missing_payload_root_is_a_usage_error() {
    let output = run_conformance(Some(Path::new("/nonexistent/abe-payload-root")));
    assert!(
        !output.status.success(),
        "a nonexistent payload root must not pass silently, stdout: {}",
        stdout(&output)
    );
    assert!(
        stderr(&output).contains("is not a directory"),
        "the error message should state that the payload root is invalid, stderr: {}",
        stderr(&output)
    );
}
