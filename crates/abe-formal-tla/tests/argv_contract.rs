//! argv 契约（QA-002）：`TlcRunner` 实际拼出的 argv 必须与
//! `tools/tla/tool.lock.json` 的 `invocation` 逐 token 一致。
//!
//! 该用例**不**依赖真实工具是否安装：它只比较内容构造，因此「工具没装」
//! 不会让契约失效，也不会让契约变成空转。

use std::path::{Path, PathBuf};

use abe_formal_tla::{project_to_tla, TlaVerifier, TlcLaunch, TlcRunner};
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

/// 用清单自己的占位符展开，得到「清单声明的调用形式」。
fn expand_invocation(
    invocation: &str,
    workdir: &Path,
    config: &Path,
    module: &Path,
    seconds: u64,
) -> String {
    invocation
        .replace("<workdir>", &workdir.display().to_string())
        .replace("<spec>", &config.display().to_string())
        .replace("<seconds>", &seconds.to_string())
        .replace("<module.tla>", &module.display().to_string())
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

    let module = workdir.join("tla_pkg_tool-agent.tla");
    let config = workdir.join("tla_pkg_tool-agent.cfg");
    let argv = runner.command_argv(&config, &module, 60);

    let expected = expand_invocation(invocation, &workdir, &config, &module, 60);
    assert_eq!(
        argv.join(" "),
        expected,
        "the argv built by the runner must be exactly the registered invocation"
    );

    // 冒烟断言：清单里的每个 token 都真的在 argv 里，读起来比拼接字符串直观。
    let tokens: Vec<&str> = invocation.split_whitespace().collect();
    assert!(!tokens.is_empty());
    assert_eq!(argv[0], manifest["launcher"].as_str().expect("launcher"));
    assert_eq!(
        argv[3],
        manifest["main_class"].as_str().expect("main_class"),
        "the registered main class must be passed to the launcher"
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

    let argv = runner.command_argv(&materialized.config, &materialized.module, 30);
    let index = argv
        .iter()
        .position(|arg| arg == "-config")
        .expect("argv must carry -config");
    assert_eq!(
        argv[index + 1],
        materialized.config.to_string_lossy(),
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
    assert!(
        runner.is_available(),
        "launcher + jar on disk must report the tool as available"
    );

    let verifier = TlaVerifier::new(runner);
    let artifact = verifier
        .project(&example_ir(), &[property("P-default", "invariant")])
        .expect("projection");
    let reports = verifier
        .verify(&artifact, &VerificationLimits::default())
        .expect("verify with the fake launcher");
    assert_eq!(reports.len(), 1);
    // 假工具输出的是「未发现错误」，所以这里只断言调用形式与映射，不宣称真实验证。
    assert_eq!(reports[0].outcome, VerificationOutcome::Verified);

    let seen: Vec<String> = std::fs::read_to_string(&argv_file)
        .expect("the fake launcher must record its argv")
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(seen[0], "-cp", "the launcher must receive a classpath");
    assert_eq!(
        seen[1],
        workdir.join("tla2tools.jar").to_string_lossy(),
        "the classpath must be the registered artifact under the workdir"
    );
    assert_eq!(seen[2], "tlc2.TLC", "the registered main class must follow");
    assert_eq!(seen[3], "-config");
    assert!(
        seen[4].ends_with(".cfg"),
        "`-config` must receive a cfg path, got: {}",
        seen[4]
    );
    assert!(
        Path::new(&seen[4]).exists(),
        "the cfg handed to -config must exist on disk, got: {}",
        seen[4]
    );

    // 最强形式：真正 spawn 出去的参数表（去掉程序名）必须逐 token 等于清单
    // `invocation` 用「本次实际的 cfg / 模块路径」展开的结果。
    let manifest = lock_manifest();
    let invocation = manifest["invocation"]
        .as_str()
        .expect("the manifest must declare an invocation");
    let module_arg = seen.last().expect("module path is the last argument");
    let expected_tail: Vec<String> = expand_invocation(
        invocation,
        &workdir,
        Path::new(&seen[4]),
        Path::new(module_arg),
        60,
    )
    .split_whitespace()
    .skip(1) // 程序名由测试用假启动器替代
    .map(str::to_string)
    .collect();
    assert_eq!(
        seen, expected_tail,
        "the spawned argv must be exactly the registered invocation"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
