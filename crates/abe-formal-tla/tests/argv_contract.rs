//! argv 契约（QA-002）：`TlcRunner` 实际拼出的 argv 必须与
//! `tools/tla/tool.lock.json` 的 `invocation` 逐 token 一致。
//!
//! 该用例**不**依赖真实工具是否安装：它只比较内容构造，因此「工具没装」
//! 不会让契约失效，也不会让契约变成空转。

use std::path::{Path, PathBuf};

use abe_formal_tla::{
    declared_module_name, module_name, project_to_tla, TlaVerifier, TlcLaunch, TlcOutcome,
    TlcRunner,
};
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
fn expand_invocation(invocation: &str, workdir: &Path, config: &Path, module: &Path) -> String {
    invocation
        .replace("<workdir>", &workdir.display().to_string())
        .replace("<spec>", &config.display().to_string())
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

    let module = workdir.join("tla_pkg_tool_agent.tla");
    let config = workdir.join("tla_pkg_tool_agent.cfg");
    let argv = runner.command_argv(&config, &module);

    let expected = expand_invocation(invocation, &workdir, &config, &module);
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

/// QA-002：`-deadlock` 在 TLC 里的含义是「**不**检查死锁」。它一旦出现在真实
/// 调用里，ABE 依赖的 `Deadlock reached` 分支就永不可达，死锁规格可能被判为
/// 「没有错误」。这里同时钉住「清单里没有」与「argv 里没有」。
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
    // QA-003：`-timeout` 不在 TLC 1.7.4 的参数表里，墙钟超时由 ABE 强制。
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

    // 只断言 **runner 层**：工具输出「没有错误」→ `TlcOutcome::Verified`。
    // 上层 verifier 是否把这条结论提升为 `VerificationReport::Verified`，
    // 取决于 E3 的「性质体是否真被编码」守卫（兄弟卡 t_187ab382）；那不是
    // 本卡的 argv 契约，跨卡断言会让两张卡必须同时落地才能变绿。
    let properties = vec![property("P-default", "invariant")];
    let projection = project_to_tla(&example_ir(), &properties);
    let materialized = runner
        .materialize(&projection.projection_id, &projection.module, &properties)
        .expect("materialize writes the module and its cfg");
    let (outcome, output) = runner
        .run(&materialized.module, &materialized.config, 30)
        .expect("run with the fake launcher");
    // 假工具说的「没有错误」只用于证明参数表被真正 spawn；不宣称真实验证。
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

#[cfg(unix)]
#[test]
fn verifier_hands_the_generated_cfg_to_the_runner() {
    use std::os::unix::fs::PermissionsExt;

    // QA-R2-004：`-config` 的接线只能在 verifier 层被钉住。此前唯一的覆盖是
    // runner 层的 argv 构造，把 verifier 改回「传 property_id」时它照样全绿。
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

    // 未编码守卫生效：同一个「没有错误」的假输出必须是 `Unknown`，不得是 `Verified`。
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

/// QA-R2-006：输出里出现 `timeout` 字样**不得**被读成 TIMEOUT 结论。
/// 墙钟超时由 ABE 在杀掉子进程的分支里判定；无法识别的工具输出按 `ToolError`
/// 处理（同样不是通过，但不会把「工具报错」误报成「超时」）。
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

/// QA-001：TLC/SANY 要求 `.tla` 的文件名 stem 与模块头里的顶层模块名一致，
/// 否则以 `File name '<stem>' does not match the name '<module>' of the top
/// level module it contains.` 拒绝解析。该用例**不依赖真实工具**：它只读落盘
/// 的文本与文件名，因此「工具没装」不会让它变成空转。
///
/// 模块名不是任意值：它必须等于投影标识经 `module_name()` 归一化后的标识符
/// （TLA+ 标识符不允许 `-`），这样「投影写什么名字」与「文件叫什么名字」
/// 不可能各写一份。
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

/// QA-002：`-deadlock` 若出现在真实调用里，TLC 就**不再**检查死锁，ABE 解析
/// `Deadlock reached` 的分支永不可达。这里用假启动器输出 TLC 的死锁原文，
/// 断言结论是 `CounterexampleFound`（而不是「没有错误 ⇒ Verified」）。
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
