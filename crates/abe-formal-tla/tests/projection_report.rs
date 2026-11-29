//! Property projection, VerificationReport evidence fields, and counterexample archiving (ABE-E3-02).
//!
//! Three hard constraints are pinned here, one by one:
//! 1. the projection must be traceable to the IR's states / transitions / invariants and explicitly declare omitted semantic dimensions;
//! 2. the report must record the tool version, model input digest, resource limits, and assumption boundary;
//! 3. when the tool is unavailable the outcome is `UNKNOWN`, **never** `VERIFIED`; counterexample archiving is reproducible.

use std::path::{Path, PathBuf};

use abe_core::Digest;
use abe_formal_tla::{counterexample, project_to_tla, TlaVerifier, TlcRunner};
use abe_ir::CanonicalIrPackage;
use abe_model::{
    FormalVerifier, Property, VerificationLimits, VerificationOutcome, UNENCODED_MODEL_DISCLOSURE,
};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn load_ir(relative: &str) -> CanonicalIrPackage {
    let path = repo_root().join(relative);
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    CanonicalIrPackage::from_json(&raw).expect("IR parses")
}

/// Example IR (8 states / 8 transitions).
fn example_ir() -> CanonicalIrPackage {
    load_ir("examples/tool-agent/canonical-ir.json")
}

/// Fixture IR with invariants (the CV-007 negative case's IR is itself valid input).
fn invariant_ir() -> CanonicalIrPackage {
    load_ir("fixtures/cross-model/cv007-stale-module.ir.json")
}

fn property(id: &str, kind: &str) -> Property {
    Property {
        property_id: id.to_string(),
        name: id.to_string(),
        expression: "TRUE".to_string(),
        property_type: Some(kind.to_string()),
    }
}

fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("abe-tla-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

#[test]
fn projection_is_traceable_and_declares_omitted_semantics() {
    let ir = invariant_ir();
    let projection = project_to_tla(&ir, &[property("I2", "invariant")]);

    // 1. omitted semantic dimensions must be explicitly declared and written into the module.
    assert!(
        !projection.omitted_semantics.is_empty(),
        "the projection must declare omitted semantics"
    );
    assert!(projection
        .omitted_semantics
        .iter()
        .any(|dimension| dimension.contains("guard evaluation semantics")));
    assert!(projection.module.contains("Omitted semantics (declared"));
    for dimension in &projection.omitted_semantics {
        assert!(
            projection.module.contains(dimension),
            "omitted dimension `{dimension}` must be declared inside the module"
        );
    }

    // 2. state variable mapping: every IR state must have a traceable TLA+ value and element reference.
    assert_eq!(projection.state_variables.len(), ir.states.len());
    for (mapping, state) in projection.state_variables.iter().zip(ir.states.iter()) {
        assert_eq!(mapping.state_id, state.state_id.as_str());
        assert_eq!(mapping.ir_element_ref, format!("state:{}", state.state_id));
        assert!(
            projection
                .module
                .contains(&format!("\"{}\"", mapping.tla_value)),
            "state `{}` must appear in the module",
            state.state_id
        );
    }

    // 3. action mapping: every IR transition must have a traceable TLA+ action and source/target states.
    assert_eq!(projection.actions.len(), ir.transitions.len());
    for (mapping, transition) in projection.actions.iter().zip(ir.transitions.iter()) {
        assert_eq!(mapping.transition_id, transition.transition_id.as_str());
        assert_eq!(
            mapping.ir_element_ref,
            format!("transition:{}", transition.transition_id)
        );
        assert_eq!(mapping.source_state, transition.source_state.as_str());
        assert_eq!(mapping.target_state, transition.target_state.as_str());
        assert!(
            projection
                .module
                .contains(&format!("\"{}\"", mapping.transition_id)),
            "transition `{}` must appear in the module",
            transition.transition_id
        );
    }

    // 4. invariant mapping: traceable verbatim.
    assert!(
        !projection.invariant_mappings.is_empty(),
        "the fixture IR declares transition invariants"
    );
    for mapping in &projection.invariant_mappings {
        assert!(
            projection.module.contains(&mapping.projected_as),
            "the projected invariant line must be present verbatim"
        );
        assert!(
            projection.module.contains(&mapping.invariant),
            "the IR invariant text must be traceable in the module"
        );
    }

    // 5. CV-007 skeleton: source digest + Init/Next + States/Actions sets.
    assert!(projection.module.contains(ir.digest().as_str()));
    assert!(projection.module.contains("States =="));
    assert!(projection.module.contains("Actions =="));
    assert!(projection.module.contains("Init =="));
    assert!(projection.module.contains("Next =="));

    // 6. the model input digest is bound to the actual module text.
    assert_eq!(projection.input_digest, ir.digest());
    assert_eq!(
        projection.model_digest(),
        Digest::of_str(&projection.module)
    );
}

#[test]
fn projection_is_reproducible_for_the_same_input() {
    let first = project_to_tla(&example_ir(), &[property("P-default", "invariant")]);
    let second = project_to_tla(&example_ir(), &[property("P-default", "invariant")]);
    assert_eq!(first, second, "the two projections must be identical");
    assert_eq!(first.model_digest(), second.model_digest());
}

#[test]
fn report_records_tool_version_input_digest_assumptions_and_boundary() {
    let verifier = TlaVerifier::new(TlcRunner::new("abe-nonexistent-tlc-for-tests"));
    let artifact = verifier
        .project(&example_ir(), &[property("I2", "invariant")])
        .expect("projection must succeed");
    let limits = VerificationLimits {
        timeout_seconds: 45,
        memory_limit_mb: Some(512),
        max_states: Some(10_000),
    };
    let reports = verifier
        .verify(&artifact, &limits)
        .expect("verify returns reports even when the tool is missing");
    assert_eq!(reports.len(), 1);

    let report = &reports[0];
    assert!(!report.tool_version.trim().is_empty(), "tool_version");
    assert!(!report.assumptions.is_empty(), "assumptions");
    let boundary = report
        .model_boundary
        .as_deref()
        .expect("model_boundary must be recorded");
    assert!(
        !boundary.trim().is_empty(),
        "model_boundary must be non-empty"
    );
    assert!(
        boundary.contains("omitted dimensions"),
        "the boundary must disclose omitted dimensions, got: {boundary}"
    );

    assert_eq!(
        report.input_digest,
        Some(Digest::of_str(&artifact.content)),
        "input_digest must bind the actual tool input"
    );
    assert_eq!(report.source_ir_digest, Some(artifact.input_digest.clone()));
    assert_eq!(report.resource_limits.timeout_seconds, 45);
    assert_eq!(report.resource_limits.memory_limit_mb, Some(512));
    assert_eq!(report.resource_limits.max_states, Some(10_000));
    assert_eq!(report.omitted_semantics, artifact.omitted_semantics);
    assert!(
        report.has_reproducible_evidence(),
        "the report must carry complete reproducibility evidence"
    );
}

#[test]
fn unavailable_tool_is_unknown_and_never_verified() {
    let verifier = TlaVerifier::new(TlcRunner::new("abe-nonexistent-tlc-for-tests"));
    let artifact = verifier
        .project(&example_ir(), &[property("I2", "invariant")])
        .expect("projection must succeed");
    let reports = verifier
        .verify(&artifact, &VerificationLimits::default())
        .expect("verify returns UNKNOWN instead of failing");

    for report in &reports {
        assert_eq!(report.outcome, VerificationOutcome::Unknown);
        assert_ne!(report.outcome, VerificationOutcome::Verified);
        assert!(!report.is_verified(), "UNKNOWN must never be a pass");
        assert!(report.counterexample.is_none());
        assert_eq!(
            report.diagnostics.len(),
            1,
            "the report must explain why it is UNKNOWN"
        );
    }
}

#[test]
fn same_input_twice_yields_the_same_projection_and_report_digest() {
    let run = || {
        let verifier = TlaVerifier::new(TlcRunner::new("abe-nonexistent-tlc-for-tests"));
        let artifact = verifier
            .project(&example_ir(), &[property("I2", "invariant")])
            .expect("projection must succeed");
        let reports = verifier
            .verify(&artifact, &VerificationLimits::default())
            .expect("verify returns reports");
        (
            artifact.content.clone(),
            artifact.input_digest.clone(),
            reports
                .iter()
                .map(|report| report.report_digest())
                .collect::<Vec<_>>(),
        )
    };

    let first = run();
    let second = run();
    assert_eq!(first.0, second.0, "module text must be identical");
    assert_eq!(first.1, second.1, "input digest must be identical");
    assert_eq!(first.2, second.2, "report digests must be identical");
}

const TLC_OUTPUT: &str = "\
TLC2 Version 2.19 (rev: 3a1c4b2)
Starting... (2026-11-28 22:00:00)
Progress(1) at 1s: 2 states generated, 1 distinct states found, 0 states left on queue.
Error: Invariant I2 is violated.
Error: The behavior up to this point is:
STATE 1: <Initial predicate>
/\\ state = \"CREATED\"
STATE 2: <Action line 1>
/\\ state = \"RUNNING\"
Finished in 02s at (2026-11-28 22:00:02)
2 states generated, 2 distinct states found, 0 states left on queue.
";

#[test]
fn counterexample_parsing_and_archive_are_reproducible() {
    let dir = scratch_dir("archive");
    let first = counterexample::parse_output("I2", "1.7.4", TLC_OUTPUT);
    let second = counterexample::parse_output("I2", "1.7.4", TLC_OUTPUT);
    assert_eq!(first.canonical_json(), second.canonical_json());
    assert_eq!(first.digest(), second.digest());
    assert!(!first.render().trim().is_empty());
    assert_eq!(first.trace.len(), 2);

    let first_path = counterexample::write_archive(&first, &dir).expect("archive");
    let first_bytes = std::fs::read(&first_path).expect("read archive");
    let second_path = counterexample::write_archive(&second, &dir).expect("archive");
    let second_bytes = std::fs::read(&second_path).expect("read archive");
    assert_eq!(first_path, second_path);
    assert_eq!(
        first_bytes, second_bytes,
        "the archive must be byte-for-byte reproducible"
    );

    let parsed: serde_json::Value = serde_json::from_slice(&first_bytes).expect("archive is json");
    assert_eq!(parsed["schema"], "abe.counterexample/v1");
    assert_eq!(parsed["property_id"], "I2");
    assert_eq!(parsed["trace"].as_array().map(Vec::len), Some(2));
    assert_eq!(
        parsed["trace"][1]["assignments"]["state"], "\"RUNNING\"",
        "the archive must be readable: the state sequence is written line by line"
    );
    let text = String::from_utf8_lossy(&first_bytes).to_string();
    assert!(
        !text.contains(&dir.to_string_lossy().to_string()),
        "the archive must not embed local paths (reproducibility)"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn verifier_archives_the_counterexample_reported_by_the_tool() {
    use std::os::unix::fs::PermissionsExt;

    let dir = scratch_dir("fake-tool");
    let archive = dir.join("archive");
    let work = dir.join("work");
    let script = dir.join("fake-tlc.sh");
    let body = format!(
        "#!/bin/sh\nif [ \"$1\" = \"-help\" ]; then exit 0; fi\ncat <<'TLC_OUT'\n{TLC_OUTPUT}TLC_OUT\n"
    );
    std::fs::write(&script, body).expect("write fake tool");
    let mut permissions = std::fs::metadata(&script).expect("metadata").permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&script, permissions).expect("chmod");

    let verifier = TlaVerifier::new(
        TlcRunner::new(script.to_string_lossy().to_string())
            .with_workdir(&work)
            .with_archive_dir(&archive),
    );
    let artifact = verifier
        .project(&example_ir(), &[property("I2", "invariant")])
        .expect("projection must succeed");

    let first = verifier
        .verify(&artifact, &VerificationLimits::default())
        .expect("verify with a reporting tool");
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].outcome, VerificationOutcome::CounterexampleFound);
    let rendered = first[0]
        .counterexample
        .as_deref()
        .expect("counterexample must be non-empty");
    assert!(rendered.contains("state = \"RUNNING\""), "got: {rendered}");
    assert!(!first[0].is_verified());

    let archived = archive.join("I2.counterexample.json");
    let first_bytes = std::fs::read(&archived).expect("the trace must be archived on disk");
    let parsed: serde_json::Value = serde_json::from_slice(&first_bytes).expect("json");
    assert_eq!(parsed["trace"].as_array().map(Vec::len), Some(2));

    let second = verifier
        .verify(&artifact, &VerificationLimits::default())
        .expect("second verify");
    assert_eq!(
        first[0].counterexample, second[0].counterexample,
        "two verifications of the same input must produce the same counterexample"
    );
    assert_eq!(
        std::fs::read(&archived).expect("read archive"),
        first_bytes,
        "the archive must be byte-for-byte reproducible"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn hanging_tool_times_out_and_never_verifies() {
    use std::os::unix::fs::PermissionsExt;

    let dir = scratch_dir("hanging-tool");
    let script = dir.join("slow-tlc.sh");
    // `-help` returns immediately (availability probe), but hangs on a real run.
    let body = "#!/bin/sh\nif [ \"$1\" = \"-help\" ]; then exit 0; fi\nsleep 30\necho 'Model checking completed. No error has been found'\n";
    std::fs::write(&script, body).expect("write slow tool");
    let mut permissions = std::fs::metadata(&script).expect("metadata").permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&script, permissions).expect("chmod");

    let verifier = TlaVerifier::new(
        TlcRunner::new(script.to_string_lossy().to_string()).with_workdir(dir.join("work")),
    );
    let artifact = verifier
        .project(&example_ir(), &[property("I2", "invariant")])
        .expect("projection must succeed");
    let limits = VerificationLimits {
        timeout_seconds: 1,
        memory_limit_mb: None,
        max_states: None,
    };

    let started = std::time::Instant::now();
    let reports = verifier.verify(&artifact, &limits).expect("verify");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(15),
        "the adapter must enforce the wall-clock timeout, elapsed: {:?}",
        started.elapsed()
    );
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].outcome, VerificationOutcome::Timeout);
    assert!(!reports[0].is_verified(), "TIMEOUT must never be a pass");
    assert!(reports[0].counterexample.is_none());
    assert_eq!(reports[0].resource_limits.timeout_seconds, 1);

    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------
// QA-001: the projection must **declare** that property/invariant bodies are not checked, and must not forge checkable definitions
// ------------------------------------------------------------------

#[cfg(unix)]
fn executable_script(dir: &Path, name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let path = dir.join(name);
    std::fs::write(&path, body).expect("write fake tool");
    let mut permissions = std::fs::metadata(&path).expect("metadata").permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&path, permissions).expect("chmod");
    path
}

#[test]
fn projection_labels_obligations_as_unencoded_instead_of_fake_definitions() {
    let ir = invariant_ir();
    let projection = project_to_tla(&ir, &[property("P-default", "invariant")]);

    assert!(
        !projection.properties_encoded,
        "the TLA+ projection evaluates no property body, so it must say so"
    );
    assert!(
        !projection.module.contains("== TRUE"),
        "a vacuous `== TRUE` definition looks checkable and always passes:\n{}",
        projection.module
    );
    assert!(
        projection
            .module
            .contains("Unencoded obligations (declared, NOT evaluated)"),
        "the block must be labelled as unencoded:\n{}",
        projection.module
    );
    assert!(
        projection.module.contains(UNENCODED_MODEL_DISCLOSURE),
        "the module must carry the disclosure:\n{}",
        projection.module
    );
    // The wording is pinned literally: the constant itself must not be quietly weakened.
    assert!(
        projection
            .module
            .contains("traceability skeleton, not a checkable specification"),
        "got:\n{}",
        projection.module
    );

    // The original text is still traceable verbatim (CV-007), but only as comments, not definitions.
    assert!(!projection.invariant_mappings.is_empty());
    for mapping in &projection.invariant_mappings {
        assert!(projection.module.contains(&mapping.projected_as));
        assert!(projection.module.contains(&mapping.invariant));
        assert!(
            mapping.projected_as.starts_with("invariant "),
            "unencoded invariants are labelled as such, got: {}",
            mapping.projected_as
        );
        assert!(
            !mapping.projected_as.contains("=="),
            "an unencoded invariant must not look like a definition, got: {}",
            mapping.projected_as
        );
    }
    // Properties are likewise "declared unencoded", not bare expressions.
    assert!(
        projection
            .module
            .contains("property P-default [invariant]: TRUE"),
        "got:\n{}",
        projection.module
    );
}

#[test]
fn report_discloses_that_property_and_invariant_bodies_are_not_evaluated() {
    let verifier = TlaVerifier::new(TlcRunner::new("abe-nonexistent-tlc-for-tests"));
    let artifact = verifier
        .project(&invariant_ir(), &[property("P-default", "invariant")])
        .expect("projection must succeed");
    assert!(
        !artifact.properties_encoded,
        "the artifact must carry the semantic-completeness flag"
    );

    let reports = verifier
        .verify(&artifact, &VerificationLimits::default())
        .expect("verify returns UNKNOWN instead of failing");
    assert_eq!(reports.len(), 1);
    let report = &reports[0];
    assert!(!report.properties_encoded);
    assert!(
        report
            .assumptions
            .iter()
            .any(|assumption| assumption == UNENCODED_MODEL_DISCLOSURE),
        "assumptions must state the gap verbatim, got: {:?}",
        report.assumptions
    );
    let boundary = report.model_boundary.as_deref().expect("boundary");
    assert!(
        boundary.contains(UNENCODED_MODEL_DISCLOSURE),
        "model_boundary must state the gap, got: {boundary}"
    );
    assert!(
        boundary.contains("traceability skeleton, not a checkable specification"),
        "the disclosure wording is pinned literally, got: {boundary}"
    );
    assert!(report.has_reproducible_evidence());
}

#[cfg(unix)]
#[test]
fn a_clean_tool_run_is_unknown_while_no_property_body_is_encoded() {
    let dir = scratch_dir("no-error-tool");
    let script = executable_script(
        &dir,
        "clean-tlc.sh",
        "#!/bin/sh\nif [ \"$1\" = \"-help\" ]; then exit 0; fi\necho 'Model checking completed. No error has been found'\n",
    );
    let verifier = TlaVerifier::new(
        TlcRunner::new(script.to_string_lossy().to_string()).with_workdir(dir.join("work")),
    );
    let artifact = verifier
        .project(&example_ir(), &[property("P-default", "invariant")])
        .expect("projection must succeed");

    let reports = verifier
        .verify(&artifact, &VerificationLimits::default())
        .expect("verify");
    assert_eq!(reports.len(), 1);
    assert_eq!(
        reports[0].outcome,
        VerificationOutcome::Unknown,
        "a clean run over a model with no encoded obligation is NOT a pass"
    );
    assert!(!reports[0].is_verified());
    assert!(reports[0].counterexample.is_none());
    assert!(
        reports[0].diagnostics.iter().any(|diagnostic| diagnostic
            .message
            .contains("no property or invariant body is encoded")),
        "the report must explain why this is not a pass, got: {:?}",
        reports[0].diagnostics
    );

    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------
// QA-004: two fail-closed branches (must be pinned by tests)
// ------------------------------------------------------------------

#[cfg(unix)]
#[test]
fn unwritable_workdir_is_unknown_and_never_a_pass() {
    let dir = scratch_dir("unwritable-workdir");
    let script = executable_script(&dir, "clean-tlc.sh", "#!/bin/sh\nexit 0\n");
    // blocker is a regular file: the parent path of workdir is not a directory, so `create_dir_all` is bound to fail.
    // It does not rely on permission bits, so it holds even as root.
    let blocker = dir.join("blocker");
    std::fs::write(&blocker, b"not a directory").expect("write blocker");
    let archive = dir.join("archive");

    let verifier = TlaVerifier::new(
        TlcRunner::new(script.to_string_lossy().to_string())
            .with_workdir(blocker.join("work"))
            .with_archive_dir(&archive),
    );
    let artifact = verifier
        .project(&example_ir(), &[property("P-default", "invariant")])
        .expect("projection must succeed");

    let reports = verifier
        .verify(&artifact, &VerificationLimits::default())
        .expect("verify reports instead of failing");
    assert_eq!(reports.len(), 1);
    assert_eq!(
        reports[0].outcome,
        VerificationOutcome::Unknown,
        "materialisation failure must be UNKNOWN"
    );
    assert!(!reports[0].is_verified());
    assert!(reports[0].counterexample.is_none());
    assert!(
        reports[0]
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("could not be written to disk")),
        "the report must explain the materialisation failure, got: {:?}",
        reports[0].diagnostics
    );
    assert!(
        !archive.exists(),
        "a failed materialisation must not create an archive directory"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn a_tool_that_disappears_after_the_probe_is_unknown_not_verified() {
    let dir = scratch_dir("vanishing-tool");
    // The `-help` probe succeeds and deletes itself: the executable disappears before it is really run,
    // so only the ToolUnavailable branch (fail-closed) can be taken.
    let script = executable_script(
        &dir,
        "vanishing-tlc.sh",
        "#!/bin/sh\nif [ \"$1\" = \"-help\" ]; then rm -f \"$0\"; exit 0; fi\nexit 0\n",
    );
    let verifier = TlaVerifier::new(
        TlcRunner::new(script.to_string_lossy().to_string()).with_workdir(dir.join("work")),
    );
    let artifact = verifier
        .project(&example_ir(), &[property("P-default", "invariant")])
        .expect("projection must succeed");

    let reports = verifier
        .verify(&artifact, &VerificationLimits::default())
        .expect("verify reports instead of failing");
    assert_eq!(reports.len(), 1);
    assert_eq!(
        reports[0].outcome,
        VerificationOutcome::Unknown,
        "a vanished tool must be UNKNOWN"
    );
    assert!(!reports[0].is_verified());
    assert!(reports[0].counterexample.is_none());
    assert!(
        reports[0]
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("could not be executed")),
        "the report must explain that the tool could not be executed, got: {:?}",
        reports[0].diagnostics
    );
    assert!(!script.exists(), "the probe must have removed the tool");

    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn an_encoded_model_can_still_be_verified() {
    // The guard is "fail-closed when unencoded", not "never pass": once the projection really encodes
    // the property bodies (`properties_encoded = true`), a "no error" report from the tool must revert to
    // `Verified`, and the report no longer declares "unevaluated".
    let dir = scratch_dir("encoded-model");
    let script = executable_script(
        &dir,
        "clean-tlc.sh",
        "#!/bin/sh\nif [ \"$1\" = \"-help\" ]; then exit 0; fi\necho 'Model checking completed. No error has been found'\n",
    );
    let verifier = TlaVerifier::new(
        TlcRunner::new(script.to_string_lossy().to_string()).with_workdir(dir.join("work")),
    );
    let mut artifact = verifier
        .project(&example_ir(), &[property("P-default", "invariant")])
        .expect("projection must succeed");

    // Simulate a projection whose properties are "really encoded" (the current TLA+ projection is always false).
    artifact.properties_encoded = true;

    let reports = verifier
        .verify(&artifact, &VerificationLimits::default())
        .expect("verify");
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].outcome, VerificationOutcome::Verified);
    assert!(reports[0].is_verified());
    assert!(reports[0].properties_encoded);
    assert!(
        reports[0].diagnostics.is_empty(),
        "an encoded model must not carry the unencoded-obligation diagnostic, got: {:?}",
        reports[0].diagnostics
    );
    assert!(
        !reports[0]
            .assumptions
            .iter()
            .any(|assumption| assumption == UNENCODED_MODEL_DISCLOSURE),
        "the disclosure must disappear once the properties are encoded, got: {:?}",
        reports[0].assumptions
    );

    let _ = std::fs::remove_dir_all(&dir);
}
