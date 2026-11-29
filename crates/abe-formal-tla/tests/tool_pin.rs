//! External tool version registration tests (ABE-ENG-001 §4, §11).
//!
//! Assert three things:
//! 1. `external_tool_version` comes from `tools/tla/tool.lock.json`, **not** a code literal;
//! 2. when the tool is unavailable, `verify` gives `UNKNOWN` for every property (with a structured diagnostic),
//!    never returning a pass;
//! 3. an unregistered version cannot fabricate a fake version number.

use std::path::{Path, PathBuf};

use abe_formal_tla::toolchain;
use abe_formal_tla::{TlaVerifier, TlcRunner};
use abe_ir::CanonicalIrPackage;
use abe_model::{FormalVerifier, Property, VerificationLimits, VerificationOutcome};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn lock_manifest() -> serde_json::Value {
    let path = repo_root().join("tools/tla/tool.lock.json");
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    serde_json::from_str(&raw).expect("tool.lock.json is valid json")
}

fn sample_ir() -> CanonicalIrPackage {
    let path = repo_root().join("examples/tool-agent/canonical-ir.json");
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    CanonicalIrPackage::from_json(&raw).expect("example IR parses")
}

fn property(kind: &str) -> Property {
    Property {
        property_id: kind.to_string(),
        name: kind.to_string(),
        expression: "TRUE".to_string(),
        property_type: Some(kind.to_string()),
    }
}

#[test]
fn descriptor_version_comes_from_the_lock_manifest() {
    let manifest = lock_manifest();
    let expected = manifest["version"].as_str().expect("version is a string");
    assert_ne!(expected, "pinned", "the manifest must pin a real version");

    let descriptor = TlaVerifier::with_default_runner().descriptor();
    assert_eq!(
        descriptor.external_tool_version.as_deref(),
        Some(expected),
        "external_tool_version must be read from tools/tla/tool.lock.json"
    );
    assert_eq!(
        descriptor.external_tool.as_deref(),
        manifest["launcher"].as_str(),
        "external_tool must be the registered launcher"
    );
}

#[test]
fn default_runner_uses_the_registered_launcher_and_version() {
    let runner = TlcRunner::default();
    let manifest = lock_manifest();
    assert_eq!(runner.tool_version, manifest["version"].as_str().unwrap());
    assert_eq!(runner.binary, manifest["launcher"].as_str().unwrap());
    assert!(toolchain::pinned_tool().is_some());
}

#[test]
fn unregistered_version_is_reported_as_unknown_not_as_pinned() {
    // Without presupposing a tool really on PATH: point directly at a non-existent launcher.
    let runner = TlcRunner::new("abe-nonexistent-tlc-for-tests");
    assert!(!runner.is_available(), "the test launcher must not exist");
    assert_ne!(runner.tool_version, "pinned");
}

#[test]
fn unavailable_tool_yields_unknown_for_every_property() {
    let verifier = TlaVerifier::new(TlcRunner::new("abe-nonexistent-tlc-for-tests"));
    let artifact = verifier
        .project(&sample_ir(), &[property("safety"), property("deadlock")])
        .expect("projection is pure text generation and must succeed");

    let reports = verifier
        .verify(&artifact, &VerificationLimits::default())
        .expect("verification returns reports even when the tool is missing");

    assert_eq!(reports.len(), 2, "one report per property");
    for report in &reports {
        assert_eq!(
            report.outcome,
            VerificationOutcome::Unknown,
            "a missing tool must never be mapped to a pass"
        );
        assert!(!report.is_verified());
        assert_eq!(
            report.diagnostics.len(),
            1,
            "the report must explain why the outcome is UNKNOWN"
        );
        assert!(report.diagnostics[0]
            .message
            .contains("not available on this machine"));
    }
}
