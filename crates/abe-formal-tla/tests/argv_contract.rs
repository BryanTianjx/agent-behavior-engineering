//! argv contract (QA-002): the argv actually built by `TlcRunner` must match
//! the `invocation` in `tools/tla/tool.lock.json` token by token.
//!
//! This test does **not** depend on whether a real tool is installed: it only compares content construction, so "tool not installed"
//! neither invalidates the contract nor makes it a no-op.

use std::path::{Path, PathBuf};

use abe_formal_tla::{declared_module_name, module_name, project_to_tla, TlcLaunch, TlcRunner};
// The verification half of this contract only runs where a POSIX shell stub can
// stand in for the JVM launcher. On Windows those items are unreachable, and an
// un-gated import would be an `unused_imports` warning there — which is exactly
// what a Windows clippy gate must not turn into a red build.
#[cfg(unix)]
use abe_formal_tla::{TlaVerifier, TlcOutcome};
use abe_ir::CanonicalIrPackage;
use abe_model::Property;
#[cfg(unix)]
use abe_model::{FormalVerifier, VerificationLimits, VerificationOutcome};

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

fn example_ir() -> CanonicalIrPackage {
    let path = repo_root().join("examples/tool-agent/canonical-ir.json");
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    CanonicalIrPackage::from_json(&raw).expect("example IR parses")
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
    let dir = std::env::temp_dir().join(format!("abe-tla-argv-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

#[cfg(unix)]
/// Register the placeholder artifact as a test double.
///
/// The runner verifies the artifact digest against the registration manifest
/// (`tools/tla/tool.lock.json` by default). A test double is not the pinned artifact,
/// so it registers itself — the digest still has to match, it is simply registered for
/// that artifact.
fn register_test_double(runner: &mut TlcRunner, bytes: &[u8]) {
    let digest = abe_core::Digest::of_bytes(bytes).as_str().to_string();
    runner.lock_manifest = Some(format!(
        r#"{{"schema":"abe.toolpin/v1","tool_id":"tlc-test-double","tool_name":"TLC test double","launcher":"java","version":"1.7.4","artifact":{{"name":"tla2tools.jar","url":"file:///test-double/tla2tools.jar","checksum":{{"algorithm":"sha256","value":"{digest}"}}}}}}"#
    ));
}

/// Expand the manifest's own placeholders to obtain "the invocation form declared by the manifest".
fn expand_invocation(
    invocation: &str,
    workdir: &Path,
    config: &Path,
    module: &Path,
    heap_mb: u64,
) -> String {
    invocation
        .replace("<workdir>", &workdir.display().to_string())
        .replace("<spec>", &config.display().to_string())
        .replace("<module.tla>", &module.display().to_string())
        .replace("<heap>", &heap_mb.to_string())
}

#[test]
fn argv_matches_the_lock_manifest_invocation_token_by_token() {
    let manifest = lock_manifest();
    let invocation = manifest["invocation"]
        .as_str()
        .expect("the manifest must declare an invocation");
    let workdir = PathBuf::from("/tmp/abe-argv-contract/tla");
    let runner = TlcRunner::default().with_workdir(&workdir);
    assert_eq!(
        runner.launch,
        TlcLaunch::Pinned,
        "the default runner must use the registered launcher form"
    );

    let module = workdir.join("tla_pkg_tool_agent.tla");
    let config = workdir.join("tla_pkg_tool_agent.cfg");
    let argv = runner.command_argv(&config, &module);

    let expected = expand_invocation(
        invocation,
        &workdir,
        &config,
        &module,
        runner.memory_limit_mb,
    );
    // The manifest uses `/` separators; Windows paths carry `\\`. Compare with
    // separators normalized so the token contract holds on every platform.
    let norm = |s: &str| s.replace('\\', "/");
    assert_eq!(
        norm(&argv.join(" ")),
        norm(&expected),
        "the argv built by the runner must be exactly the registered invocation"
    );

    // Smoke assertion: every token in the manifest really is in the argv; more intuitive to read than a concatenated string.
    let tokens: Vec<&str> = invocation.split_whitespace().collect();
    assert!(!tokens.is_empty());
    assert_eq!(argv[0], manifest["launcher"].as_str().expect("launcher"));
    assert_eq!(
        argv[4],
        manifest["main_class"].as_str().expect("main_class"),
        "the registered main class must be passed to the launcher"
    );
    assert_eq!(
        argv[1],
        format!("-Xmx{}M", runner.memory_limit_mb),
        "the JVM heap flag must follow the launcher (ABE-010)"
    );
}

/// QA-002: `-deadlock` in TLC means "**do not** check for deadlock". Once it appears in a real
/// invocation, the `Deadlock reached` branch ABE relies on becomes unreachable, and a deadlock specification may be judged
/// "no error". Here both "absent from the manifest" and "absent from the argv" are pinned.
#[test]
fn neither_the_manifest_nor_the_argv_disables_deadlock_checking() {
    let manifest = lock_manifest();
    let invocation = manifest["invocation"]
        .as_str()
        .expect("the manifest must declare an invocation");
    assert!(
        !invocation.split_whitespace().any(|token| token == "-deadlock"),
        "`-deadlock` means DO NOT CHECK FOR DEADLOCK; it must not be in the registered invocation: {invocation}"
    );
    // QA-003: `-timeout` is not in TLC 1.7.4's parameter list; the wall-clock timeout is enforced by ABE.
    assert!(
        !invocation.split_whitespace().any(|token| token == "-timeout"),
        "`-timeout` is not a TLC 1.7.4 CLI option; the wall-clock limit is enforced by ABE: {invocation}"
    );
    let notes = manifest["invocation_notes"]
        .as_array()
        .expect("the manifest must explain the invocation");
    let notes = notes
        .iter()
        .filter_map(|note| note.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        notes.contains("-deadlock"),
        "the omission must be documented:\n{notes}"
    );
    assert!(
        notes.contains("-timeout"),
        "the omission must be documented:\n{notes}"
    );

    let runner = TlcRunner::default().with_workdir("/tmp/abe-argv-contract/tla");
    let argv = runner.command_argv(Path::new("/tmp/x.cfg"), Path::new("/tmp/x.tla"));
    assert!(
        !argv.iter().any(|token| token == "-deadlock"),
        "got: {argv:?}"
    );
    assert!(
        !argv.iter().any(|token| token == "-timeout"),
        "got: {argv:?}"
    );
}

#[test]
fn config_argument_is_the_generated_cfg_not_the_property_id() {
    let dir = scratch_dir("cfg-arg");
    let properties = vec![property("P-default", "invariant")];
    let projection = project_to_tla(&example_ir(), &properties);
    let runner = TlcRunner::default().with_workdir(&dir);

    let materialized = runner
        .materialize(&projection.projection_id, &projection.module, &properties)
        .expect("materialize writes module and config");
    assert!(materialized.module.exists(), "the .tla module must exist");
    assert!(
        materialized.config.exists(),
        "`-config` needs a real .cfg file on disk"
    );
    assert!(
        materialized.config.to_string_lossy().ends_with(".cfg"),
        "the config path must be a .cfg file"
    );

    let config_text = std::fs::read_to_string(&materialized.config).expect("read cfg");
    assert!(
        config_text.contains("SPECIFICATION Spec"),
        "the cfg must point TLC at the projected spec, got:\n{config_text}"
    );
    assert!(
        projection.module.contains("Spec == Init /\\ [][Next]_vars"),
        "the module must define the Spec operator the cfg refers to"
    );

    let argv = runner.command_argv(&materialized.config, &materialized.module);
    let index = argv
        .iter()
        .position(|arg| arg == "-config")
        .expect("argv must carry -config");
    assert_eq!(
        argv[index + 1].replace('\\', "/"),
        materialized.config.to_string_lossy().replace('\\', "/"),
        "`-config` must receive the cfg path"
    );
    assert!(
        !argv[index + 1].contains("P-default"),
        "the property id is not a file and must never be handed to -config"
    );

    let _ = std::fs::remove_dir_all(&dir);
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
        "#!/bin/sh\nif [ \"$1\" = \"-version\" ]; then exit 0; fi\nprintf '%s\\n' \"$@\" > '{}'\ncat <<'TLC_OUT'\nModel checking completed. No error has been found\nTLC_OUT\n",
        argv_file.display()
    );
    std::fs::write(&script, body).expect("write fake launcher");
    let mut permissions = std::fs::metadata(&script).expect("metadata").permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&script, permissions).expect("chmod");

    let mut runner = TlcRunner::default().with_workdir(&workdir);
    runner.binary = script.to_string_lossy().to_string();
    std::fs::write(runner.jar_path(), b"jar placeholder").expect("write jar placeholder");
    register_test_double(&mut runner, b"jar placeholder");
    assert!(
        runner.is_available(),
        "launcher + jar on disk must report the tool as available"
    );

    // Assert only the **runner layer**: tool output "no error" -> `TlcOutcome::Verified`.
    // Whether the upper-layer verifier promotes this conclusion to `VerificationReport::Verified`
    // depends on E3's "are property bodies really encoded" guard (sibling card t_187ab382); that is not
    // this card's argv contract; cross-card assertions would force both cards to land before tests go green.
    let properties = vec![property("P-default", "invariant")];
    let projection = project_to_tla(&example_ir(), &properties);
    let materialized = runner
        .materialize(&projection.projection_id, &projection.module, &properties)
        .expect("materialize writes the module and its cfg");
    let (outcome, output) = runner
        .run(&materialized.module, &materialized.config, 30)
        .expect("run with the fake launcher");
    // The fake tool's "no error" only proves the argument list was really spawned; it does not claim real verification.
    assert_eq!(outcome, TlcOutcome::Verified, "got: {output}");
    assert!(
        output.contains("No error has been found"),
        "the tool output must be captured verbatim, got: {output}"
    );

    let seen: Vec<String> = std::fs::read_to_string(&argv_file)
        .expect("the fake launcher must record its argv")
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(
        seen[0],
        format!("-Xmx{}M", runner.memory_limit_mb),
        "the JVM heap flag must be the first option after the launcher (ABE-010)"
    );
    assert_eq!(seen[1], "-cp", "the launcher must receive a classpath");
    assert_eq!(
        seen[2],
        workdir.join("tla2tools.jar").to_string_lossy(),
        "the classpath must be the registered artifact under the workdir"
    );
    assert_eq!(seen[3], "tlc2.TLC", "the registered main class must follow");
    assert_eq!(seen[4], "-config");
    assert!(
        seen[5].ends_with(".cfg"),
        "`-config` must receive a cfg path, got: {}",
        seen[5]
    );
    assert!(
        Path::new(&seen[5]).exists(),
        "the cfg handed to -config must exist on disk, got: {}",
        seen[5]
    );

    // Strongest form: the actually spawned argument list (minus the program name) must equal, token by token, the manifest
    // `invocation` expanded with "this run's actual cfg / module paths".
    let manifest = lock_manifest();
    let invocation = manifest["invocation"]
        .as_str()
        .expect("the manifest must declare an invocation");
    let module_arg = seen.last().expect("module path is the last argument");
    let expected_tail: Vec<String> = expand_invocation(
        invocation,
        &workdir,
        Path::new(&seen[5]),
        Path::new(module_arg),
        runner.memory_limit_mb,
    )
    .split_whitespace()
    .skip(1) // program name replaced by the test's fake launcher
    .map(str::to_string)
    .collect();
    assert_eq!(
        seen, expected_tail,
        "the spawned argv must be exactly the registered invocation"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn verifier_hands_the_generated_cfg_to_the_runner() {
    use std::os::unix::fs::PermissionsExt;

    // QA-R2-004: the `-config` wiring can only be pinned at the verifier layer. The only previous coverage was
    // the runner-layer argv construction; reverting the verifier to "pass property_id" still left it green.
    let dir = scratch_dir("verifier-cfg");
    let workdir = dir.join("work");
    std::fs::create_dir_all(&workdir).expect("workdir");
    let script = dir.join("fake-java.sh");
    let argv_file = dir.join("seen-argv.txt");
    let body = format!(
        "#!/bin/sh\nif [ \"$1\" = \"-version\" ]; then exit 0; fi\nprintf '%s\\n' \"$@\" > '{}'\ncat <<'TLC_OUT'\nModel checking completed. No error has been found\nTLC_OUT\n",
        argv_file.display()
    );
    std::fs::write(&script, body).expect("write fake launcher");
    let mut permissions = std::fs::metadata(&script).expect("metadata").permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&script, permissions).expect("chmod");

    let mut runner = TlcRunner::default().with_workdir(&workdir);
    runner.binary = script.to_string_lossy().to_string();
    std::fs::write(runner.jar_path(), b"jar placeholder").expect("write jar placeholder");
    register_test_double(&mut runner, b"jar placeholder");
    assert!(runner.is_available(), "launcher + jar on disk is available");

    let verifier = TlaVerifier::new(runner);
    let artifact = verifier
        .project(&example_ir(), &[property("P-default", "invariant")])
        .expect("projection");
    let reports = verifier
        .verify(&artifact, &VerificationLimits::default())
        .expect("verify with the fake launcher");
    assert_eq!(reports.len(), 1);

    let seen: Vec<String> = std::fs::read_to_string(&argv_file)
        .expect("the fake launcher must record its argv")
        .lines()
        .map(str::to_string)
        .collect();
    let index = seen
        .iter()
        .position(|arg| arg == "-config")
        .expect("argv must carry -config");
    let config = PathBuf::from(&seen[index + 1]);
    assert_eq!(
        config.extension().and_then(|ext| ext.to_str()),
        Some("cfg"),
        "the verifier must hand the runner a .cfg file, got: {}",
        config.display()
    );
    assert!(
        config.exists(),
        "the cfg handed to the runner must exist, got: {}",
        config.display()
    );
    assert!(
        !config.to_string_lossy().contains("P-default"),
        "the property id is not a file and must never be handed to -config, got: {}",
        config.display()
    );
    let module = PathBuf::from(seen.last().expect("module path is the last argument"));
    let stem = module
        .file_stem()
        .and_then(|stem| stem.to_str())
        .expect("module path has a utf-8 stem");
    assert_eq!(
        config.file_stem().and_then(|stem| stem.to_str()),
        Some(stem),
        "the cfg must pair with the module it configures"
    );

    // The unencoded guard applies: the same "no error" fake output must be `Unknown`, not `Verified`.
    assert!(
        !artifact.properties_encoded,
        "the projection must declare its property bodies unencoded"
    );
    assert_eq!(reports[0].outcome, VerificationOutcome::Unknown);
    assert!(
        reports[0]
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("this is NOT a pass")),
        "the report must explain why a clean run is not a pass, got: {:?}",
        reports[0].diagnostics
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// QA-R2-006: the word `timeout` appearing in output **must not** be read as a TIMEOUT conclusion.
/// The wall-clock timeout is decided by ABE in the branch that kills the child; unrecognised tool output is treated as `ToolError`
/// (also not a pass, but without misreporting "tool error" as "timeout").
#[cfg(unix)]
#[test]
fn output_that_merely_mentions_timeout_is_not_a_timeout_conclusion() {
    use std::os::unix::fs::PermissionsExt;

    let dir = scratch_dir("timeout-word");
    let workdir = dir.join("work");
    std::fs::create_dir_all(&workdir).expect("workdir");
    let script = dir.join("fake-java.sh");
    let body = "#!/bin/sh\nif [ \"$1\" = \"-version\" ]; then exit 0; fi\n\
                echo 'Checking invariant timeout_boundedness: state = \"timeout policy\"'\n\
                echo 'TLC finished with an unrecognised result'\n";
    std::fs::write(&script, body).expect("write fake launcher");
    let mut permissions = std::fs::metadata(&script).expect("metadata").permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&script, permissions).expect("chmod");

    let mut runner = TlcRunner::default().with_workdir(&workdir);
    runner.binary = script.to_string_lossy().to_string();
    std::fs::write(runner.jar_path(), b"jar placeholder").expect("write jar placeholder");
    register_test_double(&mut runner, b"jar placeholder");
    assert!(runner.is_available(), "launcher + jar on disk is available");

    let properties = vec![property("P-default", "invariant")];
    let projection = project_to_tla(&example_ir(), &properties);
    let materialized = runner
        .materialize(&projection.projection_id, &projection.module, &properties)
        .expect("materialize writes the module and its cfg");
    let (outcome, output) = runner
        .run(&materialized.module, &materialized.config, 30)
        .expect("run with the fake launcher");
    assert_eq!(
        outcome,
        TlcOutcome::ToolError,
        "a mere mention of `timeout` must not become a TIMEOUT conclusion, got: {output}"
    );
    assert_ne!(outcome, TlcOutcome::Timeout);
    assert!(!outcome.is_verified());

    let _ = std::fs::remove_dir_all(&dir);
}

/// QA-001: TLC/SANY require the `.tla` file-name stem to match the top-level module name in the module header,
/// otherwise rejecting parsing with `File name '<stem>' does not match the name '<module>' of the top
/// level module it contains.` This test does **not depend on a real tool**: it only reads the on-disk
/// text and file names, so "tool not installed" does not make it a no-op.
///
/// The module name is not arbitrary: it must equal the identifier produced by normalizing the projection id with `module_name()`
/// (TLA+ identifiers disallow `-`), so "what name the projection writes" and "what the file is called"
/// cannot be written in two different places.
#[test]
fn module_file_stem_equals_the_declared_top_level_module() {
    let dir = scratch_dir("module-name");
    let properties = vec![property("P-default", "invariant")];
    let projection = project_to_tla(&example_ir(), &properties);
    let runner = TlcRunner::default().with_workdir(&dir);

    let expected = module_name(&projection.projection_id);
    assert_eq!(
        expected, "tla_pkg_tool_agent",
        "the module name is the sanitized projection id"
    );
    assert!(
        !expected.contains('-') && !expected.contains(':'),
        "a TLA+ identifier cannot contain `-` or `:`, got: {expected}"
    );

    let declared = declared_module_name(&projection.module)
        .expect("the projection must declare `---- MODULE <name> ----`");
    assert_eq!(
        declared, expected,
        "the projection must declare the sanitized projection id as the module name"
    );

    let materialized = runner
        .materialize(&projection.projection_id, &projection.module, &properties)
        .expect("materialize writes the module and its config");
    let stem = materialized
        .module
        .file_stem()
        .and_then(|stem| stem.to_str())
        .expect("the module path has a utf-8 stem");
    assert_eq!(
        stem, declared,
        "TLC rejects a module whose file stem differs from its module name"
    );
    let written = std::fs::read_to_string(&materialized.module).expect("read the written module");
    assert_eq!(
        declared_module_name(&written),
        Some(stem),
        "the written module must declare the same name as its file stem"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// QA-002: if `-deadlock` appears in a real invocation, TLC **no longer** checks deadlocks, ABE parses
/// the `Deadlock reached` branch is unreachable. Here a fake launcher outputs TLC's deadlock text,
/// asserting the outcome is `CounterexampleFound` (rather than "no error => Verified").
#[cfg(unix)]
#[test]
fn a_reported_deadlock_is_a_counterexample_not_a_pass() {
    use std::os::unix::fs::PermissionsExt;

    let dir = scratch_dir("deadlock");
    let workdir = dir.join("work");
    std::fs::create_dir_all(&workdir).expect("workdir");
    let script = dir.join("fake-java.sh");
    let argv_file = dir.join("seen-argv.txt");
    let body = format!(
        "#!/bin/sh\nif [ \"$1\" = \"-version\" ]; then exit 0; fi\nprintf '%s\\n' \"$@\" > '{}'\ncat <<'TLC_OUT'\nStarting...\nDeadlock reached.\nSTATE 1: <Initial predicate>\n/\\\\ state = \"WAITING\"\nTLC_OUT\n",
        argv_file.display()
    );
    std::fs::write(&script, body).expect("write fake launcher");
    let mut permissions = std::fs::metadata(&script).expect("metadata").permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&script, permissions).expect("chmod");

    let mut runner = TlcRunner::default().with_workdir(&workdir);
    runner.binary = script.to_string_lossy().to_string();
    std::fs::write(runner.jar_path(), b"jar placeholder").expect("write jar placeholder");
    register_test_double(&mut runner, b"jar placeholder");
    assert!(runner.is_available(), "launcher + jar on disk is available");

    let verifier = TlaVerifier::new(runner);
    let artifact = verifier
        .project(&example_ir(), &[property("P-deadlock", "deadlock")])
        .expect("projection");
    let reports = verifier
        .verify(&artifact, &VerificationLimits::default())
        .expect("verify with the fake launcher");

    assert_eq!(
        reports[0].outcome,
        VerificationOutcome::CounterexampleFound,
        "a reported deadlock must never be read as a pass"
    );
    assert!(
        reports[0].counterexample.is_some(),
        "the deadlock must be recorded as a counterexample"
    );

    let seen: Vec<String> = std::fs::read_to_string(&argv_file)
        .expect("the fake launcher must record its argv")
        .lines()
        .map(str::to_string)
        .collect();
    assert!(
        !seen.iter().any(|token| token == "-deadlock"),
        "the real call must not disable deadlock checking, got: {seen:?}"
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
        "#!/bin/sh\nif [ \"$1\" = \"-version\" ]; then exit 0; fi\nprintf '%s\\n' \"$@\" > '{}'\ncat <<'TLC_OUT'\nModel checking completed. No error has been found\nTLC_OUT\n",
        argv_file.display()
    );
    std::fs::write(&script, body).expect("write fake launcher");
    let mut permissions = std::fs::metadata(&script).expect("metadata").permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&script, permissions).expect("chmod");

    let mut runner = TlcRunner::default().with_workdir(&workdir);
    runner.binary = script.to_string_lossy().to_string();
    std::fs::write(runner.jar_path(), b"jar placeholder").expect("write jar placeholder");
    register_test_double(&mut runner, b"jar placeholder");

    let verifier = TlaVerifier::new(runner);
    let artifact = verifier
        .project(&example_ir(), &[property("P-default", "invariant")])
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
