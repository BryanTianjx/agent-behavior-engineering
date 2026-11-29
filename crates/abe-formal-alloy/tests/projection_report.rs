//! Alloy property projection, VerificationReport evidence fields, and counterexample archiving (ABE-E3-02).

use std::path::{Path, PathBuf};

use abe_core::Digest;
use abe_formal_alloy::{counterexample, project_to_alloy, AlloyRunner, AlloyVerifier};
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

fn example_ir() -> CanonicalIrPackage {
    load_ir("examples/tool-agent/canonical-ir.json")
}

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
    let dir = std::env::temp_dir().join(format!("abe-alloy-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

#[test]
fn projection_is_traceable_and_declares_omitted_semantics() {
    let ir = invariant_ir();
    let projection = project_to_alloy(&ir, &[property("structural", "structural")]);

    assert!(!projection.omitted_semantics.is_empty());
    assert!(projection
        .omitted_semantics
        .iter()
        .any(|dimension| dimension.contains("guard evaluation semantics")));
    assert!(projection.model.contains("Omitted semantics (declared"));
    for dimension in &projection.omitted_semantics {
        assert!(
            projection.model.contains(dimension),
            "omitted dimension `{dimension}` must be declared inside the model"
        );
    }

    assert_eq!(projection.state_variables.len(), ir.states.len());
    for (mapping, state) in projection.state_variables.iter().zip(ir.states.iter()) {
        assert_eq!(mapping.state_id, state.state_id.as_str());
        assert_eq!(mapping.ir_element_ref, format!("state:{}", state.state_id));
        assert!(
            projection.model.contains(&mapping.alloy_sig),
            "state atom `{}` must appear in the model",
            mapping.alloy_sig
        );
    }

    assert_eq!(projection.transitions.len(), ir.transitions.len());
    for (mapping, transition) in projection.transitions.iter().zip(ir.transitions.iter()) {
        assert_eq!(mapping.transition_id, transition.transition_id.as_str());
        assert_eq!(
            mapping.ir_element_ref,
            format!("transition:{}", transition.transition_id)
        );
        assert!(projection
            .model
            .contains(&format!("{}_wiring", mapping.alloy_sig)));
        assert!(projection.model.contains(&format!(
            "{}.from = {} and {}.to = {}",
            mapping.alloy_sig, mapping.source_sig, mapping.alloy_sig, mapping.target_sig
        )));
    }

    assert!(!projection.invariant_mappings.is_empty());
    for mapping in &projection.invariant_mappings {
        assert!(projection.model.contains(&mapping.projected_as));
        assert!(projection.model.contains(&mapping.invariant));
    }

    assert!(projection.model.contains(ir.digest().as_str()));
    assert_eq!(projection.input_digest, ir.digest());
    assert_eq!(projection.model_digest(), Digest::of_str(&projection.model));
}

#[test]
fn projection_is_reproducible_for_the_same_input() {
    let first = project_to_alloy(&example_ir(), &[property("structural", "structural")]);
    let second = project_to_alloy(&example_ir(), &[property("structural", "structural")]);
    assert_eq!(first, second);
    assert_eq!(first.model_digest(), second.model_digest());
}

#[test]
fn report_records_tool_version_input_digest_assumptions_and_boundary() {
    let verifier = AlloyVerifier::new(AlloyRunner::new("abe-nonexistent-java-for-tests"));
    let artifact = verifier
        .project(&example_ir(), &[property("structural", "structural")])
        .expect("projection must succeed");
    let limits = VerificationLimits {
        timeout_seconds: 30,
        memory_limit_mb: Some(1024),
        max_states: Some(4),
    };
    let reports = verifier
        .verify(&artifact, &limits)
        .expect("verify returns reports even when the analyzer is missing");
    assert_eq!(reports.len(), 1);

    let report = &reports[0];
    assert!(!report.tool_version.trim().is_empty());
    assert!(!report.assumptions.is_empty());
    let boundary = report.model_boundary.as_deref().expect("model_boundary");
    assert!(!boundary.trim().is_empty());
    assert!(boundary.contains("omitted dimensions"));
    assert_eq!(report.input_digest, Some(Digest::of_str(&artifact.content)));
    assert_eq!(report.source_ir_digest, Some(artifact.input_digest.clone()));
    assert_eq!(report.resource_limits.timeout_seconds, 30);
    assert_eq!(report.resource_limits.memory_limit_mb, Some(1024));
    assert_eq!(report.resource_limits.max_states, Some(4));
    assert_eq!(report.omitted_semantics, artifact.omitted_semantics);
    assert!(report.has_reproducible_evidence());
}

#[test]
fn unavailable_tool_is_unknown_and_never_verified() {
    let verifier = AlloyVerifier::new(AlloyRunner::new("abe-nonexistent-java-for-tests"));
    let artifact = verifier
        .project(&example_ir(), &[property("structural", "structural")])
        .expect("projection must succeed");
    let reports = verifier
        .verify(&artifact, &VerificationLimits::default())
        .expect("verify returns UNKNOWN instead of failing");

    for report in &reports {
        assert_eq!(report.outcome, VerificationOutcome::Unknown);
        assert_ne!(report.outcome, VerificationOutcome::Verified);
        assert!(!report.is_verified());
        assert!(report.counterexample.is_none());
        assert_eq!(report.diagnostics.len(), 1);
    }
}

#[test]
fn same_input_twice_yields_the_same_projection_and_report_digest() {
    let run = || {
        let verifier = AlloyVerifier::new(AlloyRunner::new("abe-nonexistent-java-for-tests"));
        let artifact = verifier
            .project(&example_ir(), &[property("structural", "structural")])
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
    assert_eq!(first.0, second.0);
    assert_eq!(first.1, second.1);
    assert_eq!(first.2, second.2);
}

const ALLOY_OUTPUT: &str = "\
Executing \"Run check$1 for 4\"
   Solver=sat4j Bitwidth=0 MaxSeq=0 SkolemDepth=1 Symmetry=20
   2 vars. 3 primary vars. 4 clauses. 26ms.
   Instance found. Predicate is consistent. 1ms.
---INSTANCE---
integers={}
State={S1$0, S2$0}
Transition.from={T1$0->S1$0}
Transition.to={T1$0->S2$0}
";

#[test]
fn counterexample_parsing_and_archive_are_reproducible() {
    let dir = scratch_dir("archive");
    let first = counterexample::parse_output("structural", "6.2.0", ALLOY_OUTPUT);
    let second = counterexample::parse_output("structural", "6.2.0", ALLOY_OUTPUT);
    assert_eq!(first.canonical_json(), second.canonical_json());
    assert_eq!(first.digest(), second.digest());
    assert!(!first.render().trim().is_empty());

    let path = counterexample::write_archive(&first, &dir).expect("archive");
    let first_bytes = std::fs::read(&path).expect("read archive");
    let path_again = counterexample::write_archive(&second, &dir).expect("archive");
    let second_bytes = std::fs::read(&path_again).expect("read archive");
    assert_eq!(path, path_again);
    assert_eq!(first_bytes, second_bytes);

    let parsed: serde_json::Value = serde_json::from_slice(&first_bytes).expect("json");
    assert_eq!(parsed["schema"], "abe.counterexample/v1");
    assert_eq!(parsed["verifier_id"], "alloy");
    assert_eq!(
        parsed["trace"][0]["assignments"]["Transition.from"],
        "{T1$0->S1$0}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn verifier_archives_the_counterexample_reported_by_the_analyzer() {
    use std::os::unix::fs::PermissionsExt;

    let dir = scratch_dir("fake-tool");
    let archive = dir.join("archive");
    let work = dir.join("work");
    let script = dir.join("fake-alloy.sh");
    let body = format!(
        "#!/bin/sh\nif [ \"$1\" = \"-version\" ]; then exit 0; fi\ncat <<'ALLOY_OUT'\n{ALLOY_OUTPUT}ALLOY_OUT\n"
    );
    std::fs::write(&script, body).expect("write fake analyzer");
    let mut permissions = std::fs::metadata(&script).expect("metadata").permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&script, permissions).expect("chmod");

    let verifier = AlloyVerifier::new(
        AlloyRunner::new(script.to_string_lossy().to_string())
            .with_workdir(&work)
            .with_archive_dir(&archive),
    );
    let artifact = verifier
        .project(&example_ir(), &[property("structural", "structural")])
        .expect("projection must succeed");

    let first = verifier
        .verify(&artifact, &VerificationLimits::default())
        .expect("verify with a reporting analyzer");
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].outcome, VerificationOutcome::CounterexampleFound);
    let rendered = first[0].counterexample.as_deref().expect("counterexample");
    assert!(rendered.contains("Transition.from"), "got: {rendered}");
    assert!(!first[0].is_verified());

    let archived = archive.join("structural.counterexample.json");
    let first_bytes = std::fs::read(&archived).expect("the instance must be archived on disk");
    let parsed: serde_json::Value = serde_json::from_slice(&first_bytes).expect("json");
    assert_eq!(parsed["trace"].as_array().map(Vec::len), Some(1));

    let second = verifier
        .verify(&artifact, &VerificationLimits::default())
        .expect("second verify");
    assert_eq!(first[0].counterexample, second[0].counterexample);
    assert_eq!(std::fs::read(&archived).expect("read archive"), first_bytes);

    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn hanging_analyzer_times_out_and_never_verifies() {
    use std::os::unix::fs::PermissionsExt;

    let dir = scratch_dir("hanging-tool");
    let script = dir.join("slow-alloy.sh");
    let body = "#!/bin/sh\nif [ \"$1\" = \"-version\" ]; then exit 0; fi\nsleep 30\necho 'No counterexample found'\n";
    std::fs::write(&script, body).expect("write slow analyzer");
    let mut permissions = std::fs::metadata(&script).expect("metadata").permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&script, permissions).expect("chmod");

    let verifier = AlloyVerifier::new(
        AlloyRunner::new(script.to_string_lossy().to_string()).with_workdir(dir.join("work")),
    );
    let artifact = verifier
        .project(&example_ir(), &[property("structural", "structural")])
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
    assert!(!reports[0].is_verified());
    assert!(reports[0].counterexample.is_none());

    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------
// QA-001: the projection must **declare** that property/invariant bodies are not checked, and must not forge `assert`
// ------------------------------------------------------------------

#[cfg(unix)]
fn executable_script(dir: &Path, name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let path = dir.join(name);
    std::fs::write(&path, body).expect("write fake analyzer");
    let mut permissions = std::fs::metadata(&path).expect("metadata").permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&path, permissions).expect("chmod");
    path
}

#[test]
fn projection_labels_obligations_as_unencoded_instead_of_assertions() {
    let ir = invariant_ir();
    let projection = project_to_alloy(&ir, &[property("structural", "structural")]);

    assert!(
        !projection.properties_encoded,
        "the Alloy projection evaluates no property body, so it must say so"
    );
    assert!(
        projection
            .model
            .contains("Unencoded obligations (declared, NOT evaluated)"),
        "the block must be labelled as unencoded:\n{}",
        projection.model
    );
    assert!(
        projection.model.contains(UNENCODED_MODEL_DISCLOSURE),
        "the model must carry the disclosure:\n{}",
        projection.model
    );
    assert!(
        projection
            .model
            .contains("traceability skeleton, not a checkable specification"),
        "the disclosure wording is pinned literally, got:\n{}",
        projection.model
    );
    // No assertion means no `check`: do not pretend anything was checked.
    assert!(
        !projection.model.contains("assert "),
        "an unencoded obligation must not be declared as an `assert`:\n{}",
        projection.model
    );
    assert!(
        !projection.model.contains("check "),
        "no `check` command may be generated while nothing is encoded:\n{}",
        projection.model
    );
    for mapping in &projection.invariant_mappings {
        assert!(projection.model.contains(&mapping.projected_as));
        assert!(projection.model.contains(&mapping.invariant));
        assert!(mapping.projected_as.starts_with("// "));
    }
    assert!(projection
        .model
        .contains("// property structural [structural]: TRUE"));
}

#[test]
fn report_discloses_that_property_and_invariant_bodies_are_not_evaluated() {
    let verifier = AlloyVerifier::new(AlloyRunner::new("abe-nonexistent-java-for-tests"));
    let artifact = verifier
        .project(&invariant_ir(), &[property("structural", "structural")])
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
fn a_clean_analyzer_run_is_unknown_while_no_property_body_is_encoded() {
    let dir = scratch_dir("no-counterexample-tool");
    let script = executable_script(
        &dir,
        "clean-alloy.sh",
        "#!/bin/sh\nif [ \"$1\" = \"-version\" ]; then exit 0; fi\necho 'No counterexample found. Assertion may be valid.'\n",
    );
    let verifier = AlloyVerifier::new(
        AlloyRunner::new(script.to_string_lossy().to_string()).with_workdir(dir.join("work")),
    );
    let artifact = verifier
        .project(&example_ir(), &[property("structural", "structural")])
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
    let script = executable_script(&dir, "clean-alloy.sh", "#!/bin/sh\nexit 0\n");
    // blocker is a regular file: the parent path of workdir is not a directory, so `create_dir_all` is bound to fail.
    let blocker = dir.join("blocker");
    std::fs::write(&blocker, b"not a directory").expect("write blocker");
    let archive = dir.join("archive");

    let verifier = AlloyVerifier::new(
        AlloyRunner::new(script.to_string_lossy().to_string())
            .with_workdir(blocker.join("work"))
            .with_archive_dir(&archive),
    );
    let artifact = verifier
        .project(&example_ir(), &[property("structural", "structural")])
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
fn an_analyzer_that_disappears_after_the_probe_is_unknown_not_verified() {
    let dir = scratch_dir("vanishing-tool");
    // The `-version` probe succeeds and deletes itself: the executable disappears before it is really run.
    let script = executable_script(
        &dir,
        "vanishing-alloy.sh",
        "#!/bin/sh\nif [ \"$1\" = \"-version\" ]; then rm -f \"$0\"; exit 0; fi\nexit 0\n",
    );
    let verifier = AlloyVerifier::new(
        AlloyRunner::new(script.to_string_lossy().to_string()).with_workdir(dir.join("work")),
    );
    let artifact = verifier
        .project(&example_ir(), &[property("structural", "structural")])
        .expect("projection must succeed");

    let reports = verifier
        .verify(&artifact, &VerificationLimits::default())
        .expect("verify reports instead of failing");
    assert_eq!(reports.len(), 1);
    assert_eq!(
        reports[0].outcome,
        VerificationOutcome::Unknown,
        "a vanished analyzer must be UNKNOWN"
    );
    assert!(!reports[0].is_verified());
    assert!(reports[0].counterexample.is_none());
    assert!(
        reports[0]
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("could not be executed")),
        "the report must explain that the analyzer could not be executed, got: {:?}",
        reports[0].diagnostics
    );
    assert!(!script.exists(), "the probe must have removed the tool");

    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn an_encoded_model_can_still_be_verified() {
    // The guard is "fail-closed when unencoded", not "never pass".
    let dir = scratch_dir("encoded-model");
    let script = executable_script(
        &dir,
        "clean-alloy.sh",
        "#!/bin/sh\nif [ \"$1\" = \"-version\" ]; then exit 0; fi\necho 'No counterexample found. Assertion may be valid.'\n",
    );
    let verifier = AlloyVerifier::new(
        AlloyRunner::new(script.to_string_lossy().to_string()).with_workdir(dir.join("work")),
    );
    let mut artifact = verifier
        .project(&example_ir(), &[property("structural", "structural")])
        .expect("projection must succeed");

    // Simulate a model whose properties are "really encoded" (the current Alloy projection is always false).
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
