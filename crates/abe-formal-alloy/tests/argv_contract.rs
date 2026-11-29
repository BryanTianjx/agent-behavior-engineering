//! argv 契约（QA-002）：`AlloyRunner` 实际拼出的 argv 必须与
//! `tools/alloy/tool.lock.json` 的 `invocation` 逐 token 一致。
//!
//! 该用例**不**依赖真实工具是否安装。

use std::path::{Path, PathBuf};

use abe_formal_alloy::{AlloyLaunch, AlloyRunner, AlloyVerifier};
use abe_ir::CanonicalIrPackage;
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
    let dir = std::env::temp_dir().join(format!("abe-alloy-argv-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

fn expand_invocation(invocation: &str, workdir: &Path, model: &Path) -> String {
    invocation
        .replace("<workdir>", &workdir.display().to_string())
        .replace("<model.als>", &model.display().to_string())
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

    let expected = expand_invocation(invocation, &workdir, &model);
    assert_eq!(
        argv.join(" "),
        expected,
        "the argv built by the runner must be exactly the registered invocation"
    );

    assert_eq!(argv[0], manifest["launcher"].as_str().expect("launcher"));
    assert_eq!(argv[1], "-jar");
    assert_eq!(
        argv[2],
        workdir
            .join(manifest["artifact"]["name"].as_str().expect("artifact"))
            .to_string_lossy(),
        "`-jar` must receive the registered artifact, never the model"
    );
    assert_eq!(
        argv[3],
        model.to_string_lossy(),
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
    // 投影**没有**把性质体编码成 `assert`/`check`（`properties_encoded == false`），
    // 所以「No counterexample found」只能说「一个空规格没有反例」：结论必须是
    // `Unknown` 并附诊断，**不得**映射为 `Verified`（ABE-E3 硬约束）。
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
    assert_eq!(seen[0], "-jar", "the launcher must receive a jar");
    assert_eq!(
        seen[1],
        workdir
            .join("org.alloytools.alloy.dist.jar")
            .to_string_lossy(),
        "the jar must be the registered artifact under the workdir"
    );
    assert!(
        seen[2].ends_with(".als"),
        "the model must be the last argument, got: {}",
        seen[2]
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// 守卫**不外溢**：性质体真的被编码时（`properties_encoded == true`），
/// 工具报告的「未找到反例」必须仍能映射为 `Verified`。
/// 同一个假启动器、同一份输出，唯一变化是编码标记。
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
