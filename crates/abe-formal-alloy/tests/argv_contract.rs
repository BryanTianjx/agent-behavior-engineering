//! argv contract (QA-002): the argv actually built by `AlloyRunner` must match
//! the `invocation` in `tools/alloy/tool.lock.json` token by token.
//!
//! This test does **not** depend on whether a real tool is installed.

use std::path::{Path, PathBuf};

use abe_formal_alloy::{AlloyLaunch, AlloyRunner};
#[cfg(unix)]
use abe_ir::CanonicalIrPackage;
// The verification half of this contract only runs where a POSIX shell stub can
// stand in for the JVM launcher (the launcher is spawned by the runner, so the
// stub is a shell script). On Windows those items are unreachable, and an
// un-gated import would be a `dead_code`/`unused_imports` warning there —
// which is exactly what a Windows clippy gate must not turn into a red build.
#[cfg(unix)]
use abe_formal_alloy::AlloyVerifier;
#[cfg(unix)]
use abe_model::{FormalVerifier, Property, VerificationLimits, VerificationOutcome};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn lock_manifest() -> serde_json::Value {
    let path = repo_root().join("tools/alloy/tool.lock.json");
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    serde_json::from_str(&raw).expect("tool.lock.json is valid json")
}

#[cfg(unix)]
fn example_ir() -> CanonicalIrPackage {
    let path = repo_root().join("examples/tool-agent/canonical-ir.json");
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    CanonicalIrPackage::from_json(&raw).expect("example IR parses")
}

#[cfg(unix)]
fn property(id: &str, kind: &str) -> Property {
    Property {
        property_id: id.to_string(),
        name: id.to_string(),
        expression: "TRUE".to_string(),
        property_type: Some(kind.to_string()),
    }
}

#[cfg(unix)]
fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("abe-alloy-argv-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

#[cfg(unix)]
/// Register the placeholder artifact as a test double.
///
/// The runner verifies the artifact digest against the registration manifest
/// (`tools/alloy/tool.lock.json` by default). A test double is not the pinned artifact,
/// so it registers itself — the digest still has to match, it is simply registered for
/// that artifact.
fn register_test_double(runner: &mut AlloyRunner, bytes: &[u8]) {
    let digest = abe_core::Digest::of_bytes(bytes).as_str().to_string();
    runner.lock_manifest = Some(format!(
        r#"{{"schema":"abe.toolpin/v1","tool_id":"alloy-test-double","tool_name":"Alloy test double","launcher":"java","version":"6.2.0","artifact":{{"name":"org.alloytools.alloy.dist.jar","url":"file:///test-double/org.alloytools.alloy.dist.jar","checksum":{{"algorithm":"sha256","value":"{digest}"}}}}}}"#
    ));
}

fn expand_invocation(invocation: &str, workdir: &Path, model: &Path, heap_mb: u64) -> String {
    invocation
        .replace("<workdir>", &workdir.display().to_string())
        .replace("<model.als>", &model.display().to_string())
        .replace("<heap>", &heap_mb.to_string())
}

#[test]
fn argv_matches_the_lock_manifest_invocation_token_by_token() {
    let manifest = lock_manifest();
    let invocation = manifest["invocation"]
        .as_str()
        .expect("the manifest must declare an invocation");
    let workdir = PathBuf::from("/tmp/abe-argv-contract/alloy");
    let runner = AlloyRunner::default().with_workdir(&workdir);
    assert_eq!(
        runner.launch,
        AlloyLaunch::Pinned,
        "the default runner must use the registered launcher form"
    );

    let model = workdir.join("alloy_pkg_tool-agent.als");
    let argv = runner.command_argv(&model);

    let expected = expand_invocation(invocation, &workdir, &model, runner.memory_limit_mb);
    // The manifest uses `/` separators; Windows paths carry `\`. Compare with
    // separators normalized so the token contract holds on every platform.
    let norm = |s: &str| s.replace('\\', "/");
    assert_eq!(
        norm(&argv.join(" ")),
        norm(&expected),
        "the argv built by the runner must be exactly the registered invocation"
    );

    assert_eq!(argv[0], manifest["launcher"].as_str().expect("launcher"));
    assert_eq!(
        argv[1],
        format!("-Xmx{}M", runner.memory_limit_mb),
        "the JVM heap flag must follow the launcher (ABE-010)"
    );
    assert_eq!(argv[2], "-jar");
    assert_eq!(
        argv[3].replace('\\', "/"),
        workdir
            .join(manifest["artifact"]["name"].as_str().expect("artifact"))
            .to_string_lossy()
            .replace('\\', "/"),
        "`-jar` must receive the registered artifact, never the model"
    );
    assert_eq!(
        argv[4], "exec",
        "Alloy 6.x requires the exec subcommand before the model path"
    );
    assert_eq!(
        argv[5].replace('\\', "/"),
        model.to_string_lossy().replace('\\', "/"),
        "the model must be the last argument"
    );
}

#[cfg(unix)]
#[test]
fn pinned_launch_spawns_the_manifest_argv_against_a_fake_java() {
    use std::os::unix::fs::PermissionsExt;

    let dir = scratch_dir("pinned-spawn");
    let workdir = dir.join("work");
    std::fs::create_dir_all(&workdir).expect("workdir");
    let script = dir.join("fake-java.sh");
    let argv_file = dir.join("seen-argv.txt");
    let body = format!(
        "#!/bin/sh\nif [ \"$1\" = \"-version\" ]; then exit 0; fi\nprintf '%s\\n' \"$@\" > '{}'\ncat <<'ALLOY_OUT'\nNo counterexample found\nALLOY_OUT\n",
        argv_file.display()
    );
    std::fs::write(&script, body).expect("write fake launcher");
    let mut permissions = std::fs::metadata(&script).expect("metadata").permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&script, permissions).expect("chmod");

    let mut runner = AlloyRunner::default().with_workdir(&workdir);
    runner.binary = script.to_string_lossy().to_string();
    std::fs::write(runner.jar_path(), b"jar placeholder").expect("write jar placeholder");
    register_test_double(&mut runner, b"jar placeholder");
    assert!(
        runner.is_available(),
        "launcher + jar on disk must report the tool as available"
    );

    let verifier = AlloyVerifier::new(runner);
    let artifact = verifier
        .project(&example_ir(), &[property("structural", "structural")])
        .expect("projection");
    let reports = verifier
        .verify(&artifact, &VerificationLimits::default())
        .expect("verify with the fake launcher");
    assert_eq!(reports.len(), 1);
    // The projection does **not** encode the property bodies as `assert`/`check` (`properties_encoded == false`),
    // so "No counterexample found" can only mean "an empty specification has no counterexample": the outcome must be
    // `Unknown` with a diagnostic, **not** mapped to `Verified` (ABE-E3 hard constraint).
    assert!(
        !artifact.properties_encoded,
        "the Alloy projection must not claim property bodies are encoded"
    );
    assert_eq!(reports[0].outcome, VerificationOutcome::Unknown);
    assert!(
        reports[0]
            .diagnostics
            .iter()
            .any(|d| d.message.contains("this is NOT a pass")),
        "the report must explain why a clean run is not a pass, got: {:?}",
        reports[0].diagnostics
    );

    let seen: Vec<String> = std::fs::read_to_string(&argv_file)
        .expect("the fake launcher must record its argv")
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(
        seen[0],
        format!("-Xmx{}M", AlloyRunner::default().memory_limit_mb),
        "the JVM heap flag must be the first option after the launcher (ABE-010)"
    );
    assert_eq!(seen[1], "-jar", "the launcher must receive a jar");
    assert_eq!(
        seen[2],
        workdir
            .join("org.alloytools.alloy.dist.jar")
            .to_string_lossy(),
        "the jar must be the registered artifact under the workdir"
    );
    assert_eq!(seen[3], "exec", "Alloy 6.x requires the exec subcommand");
    assert!(
        seen[4].ends_with(".als"),
        "the model must be the last argument, got: {}",
        seen[4]
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// The guard does **not leak**: when the property bodies really are encoded (`properties_encoded == true`),
/// a "no counterexample found" report from the tool must still map to `Verified`.
/// Same fake launcher, same output; the only change is the encoding flag.
#[cfg(unix)]
#[test]
fn an_encoded_model_is_verified_through_the_fake_launcher() {
    use std::os::unix::fs::PermissionsExt;

    let dir = scratch_dir("pinned-encoded");
    let workdir = dir.join("work");
    std::fs::create_dir_all(&workdir).expect("workdir");
    let script = dir.join("fake-java.sh");
    let body = "#!/bin/sh\nif [ \"$1\" = \"-version\" ]; then exit 0; fi\ncat <<'ALLOY_OUT'\nNo counterexample found\nALLOY_OUT\n";
    std::fs::write(&script, body).expect("write fake launcher");
    let mut permissions = std::fs::metadata(&script).expect("metadata").permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&script, permissions).expect("chmod");

    let mut runner = AlloyRunner::default().with_workdir(&workdir);
    runner.binary = script.to_string_lossy().to_string();
    std::fs::write(runner.jar_path(), b"jar placeholder").expect("write jar placeholder");
    register_test_double(&mut runner, b"jar placeholder");

    let verifier = AlloyVerifier::new(runner);
    let mut artifact = verifier
        .project(&example_ir(), &[property("structural", "structural")])
        .expect("projection");
    artifact.properties_encoded = true;
    let reports = verifier
        .verify(&artifact, &VerificationLimits::default())
        .expect("verify with the fake launcher");
    assert_eq!(reports.len(), 1);
    assert_eq!(
        reports[0].outcome,
        VerificationOutcome::Verified,
        "an encoded model must still be verifiable: {:?}",
        reports[0].diagnostics
    );
    assert!(
        reports[0]
            .diagnostics
            .iter()
            .all(|d| !d.message.contains("this is NOT a pass")),
        "the unencoded guard must not leak into an encoded model, got: {:?}",
        reports[0].diagnostics
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// ABE-010: the caller-supplied `memory_limit_mb` must actually enter the tool argv (`-Xmx`),
/// and match the effective value recorded in the report — no "report says 1024, actually runs at 2048" lying guarantee.
#[cfg(unix)]
#[test]
fn caller_memory_limit_is_enforced_in_the_spawned_argv() {
    use std::os::unix::fs::PermissionsExt;

    let dir = scratch_dir("heap-enforced");
    let workdir = dir.join("work");
    std::fs::create_dir_all(&workdir).expect("workdir");
    let script = dir.join("fake-java.sh");
    let argv_file = dir.join("seen-argv.txt");
    let body = format!(
        "#!/bin/sh\nif [ \"$1\" = \"-version\" ]; then exit 0; fi\nprintf '%s\\n' \"$@\" > '{}'\ncat <<'ALLOY_OUT'\nNo counterexample found\nALLOY_OUT\n",
        argv_file.display()
    );
    std::fs::write(&script, body).expect("write fake launcher");
    let mut permissions = std::fs::metadata(&script).expect("metadata").permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&script, permissions).expect("chmod");

    let mut runner = AlloyRunner::default().with_workdir(&workdir);
    runner.binary = script.to_string_lossy().to_string();
    std::fs::write(runner.jar_path(), b"jar placeholder").expect("write jar placeholder");
    register_test_double(&mut runner, b"jar placeholder");

    let verifier = AlloyVerifier::new(runner);
    let artifact = verifier
        .project(&example_ir(), &[property("structural", "structural")])
        .expect("projection");
    let limits = VerificationLimits {
        memory_limit_mb: Some(1234),
        ..VerificationLimits::default()
    };
    let reports = verifier.verify(&artifact, &limits).expect("verify");

    // The effective value recorded in the report matches the caller-supplied value (no longer the hard-coded 2048).
    assert_eq!(reports[0].resource_limits.memory_limit_mb, Some(1234));

    // The argv actually spawned must carry `-Xmx1234M`, immediately after the launcher.
    let seen: Vec<String> = std::fs::read_to_string(&argv_file)
        .expect("fake launcher must record argv")
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(seen[0], "-Xmx1234M", "got: {seen:?}");

    let _ = std::fs::remove_dir_all(&dir);
}
