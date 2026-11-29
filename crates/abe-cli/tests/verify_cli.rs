//! `abe verify` CLI 行为测试（ABE-ENG-001 §8.3、§12.4 POC-014）。
//!
//! 两条硬约束在这里被真实执行一遍（不是只看库函数返回值）：
//! 1. 外部形式化工具不可用时，结论必须是 `UNKNOWN` 且退出码非 0；
//! 2. Petri Net 分析（进程内）能给出 `Verified` / `CounterexampleFound`，
//!    并把反例写进输出。
//!
//! 工具可用性通过清空子进程 `PATH` 强制为「不可用」，因此断言与开发机
//! 是否装了 TLC / Java 无关（可复跑）。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

/// 运行 `abe`，并把子进程 `PATH` 清空（保证外部工具不可用）。
fn run_abe(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_abe"))
        .args(args)
        .current_dir(repo_root())
        .env("PATH", "")
        .output()
        .expect("abe binary runs")
}

fn stdout_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

#[test]
fn missing_external_tool_is_unknown_and_exits_non_zero() {
    for verifier in ["tla", "alloy"] {
        let output = run_abe(&[
            "verify",
            "--ir",
            "examples/tool-agent/canonical-ir.json",
            "--verifier",
            verifier,
        ]);
        let stdout = stdout_of(&output);
        assert!(
            !output.status.success(),
            "{verifier}: verify must fail closed when the tool is missing, stdout={stdout}"
        );
        assert!(
            stdout.contains("Unknown"),
            "{verifier}: the outcome must be UNKNOWN, got: {stdout}"
        );
        assert!(
            !stdout.contains("Verified"),
            "{verifier}: UNKNOWN must never be rendered as a pass, got: {stdout}"
        );
        // 版本仍然来自登记清单，证明「版本可复现」而非硬编码字符串
        assert!(
            stdout.contains("(tool 1.7.4)") || stdout.contains("(tool 6.2.0)"),
            "{verifier}: the pinned tool version must be reported, got: {stdout}"
        );
    }
}

#[test]
fn petri_deadlock_analysis_passes_on_a_clean_flow() {
    let output = run_abe(&[
        "verify",
        "--ir",
        "fixtures/petri/reachable-flow.ir.json",
        "--verifier",
        "petri",
        "--property",
        "deadlock",
    ]);
    let stdout = stdout_of(&output);
    assert!(
        output.status.success(),
        "a deadlock-free flow must pass, got: {stdout}"
    );
    assert!(stdout.contains("deadlock -> Verified"), "got: {stdout}");
}

#[test]
fn petri_deadlock_analysis_fails_and_shows_a_counterexample() {
    let output = run_abe(&[
        "verify",
        "--ir",
        "fixtures/petri/stuck-state.ir.json",
        "--verifier",
        "petri",
        "--property",
        "deadlock",
    ]);
    let stdout = stdout_of(&output);
    assert!(
        !output.status.success(),
        "a reachable deadlock must not pass, got: {stdout}"
    );
    assert!(
        stdout.contains("CounterexampleFound"),
        "the deadlock must be reported as a counterexample, got: {stdout}"
    );
    assert!(
        stdout.contains("place_STUCK"),
        "the counterexample marking must be printed, got: {stdout}"
    );
}

#[test]
fn petri_reachability_reports_an_unreachable_state() {
    let output = run_abe(&[
        "verify",
        "--ir",
        "fixtures/petri/unreachable-state.ir.json",
        "--verifier",
        "petri",
        "--property",
        "reachability",
    ]);
    let stdout = stdout_of(&output);
    assert!(!output.status.success(), "got: {stdout}");
    assert!(stdout.contains("CounterexampleFound"), "got: {stdout}");
    assert!(stdout.contains("place_ORPHAN"), "got: {stdout}");
}

#[test]
fn verify_reports_reproducibility_evidence_for_every_verifier() {
    for verifier in ["tla", "alloy"] {
        let output = run_abe(&[
            "verify",
            "--ir",
            "examples/tool-agent/canonical-ir.json",
            "--verifier",
            verifier,
        ]);
        let stdout = stdout_of(&output);
        assert!(!output.status.success(), "{verifier}: got: {stdout}");
        for marker in [
            "model input digest:",
            "source ir digest:",
            "resource limits:",
            "assumption:",
            "model boundary:",
            "omitted semantics:",
        ] {
            assert!(
                stdout.contains(marker),
                "{verifier}: the report must print `{marker}`, got: {stdout}"
            );
        }
        assert!(
            !stdout.contains("Verified"),
            "{verifier}: UNKNOWN must never be rendered as a pass, got: {stdout}"
        );
    }
}

#[test]
fn verify_prints_the_unencoded_properties_disclosure() {
    // QA-001：投影没有编码任何性质/不变量体时必须自述；
    // 外部工具缺失的路径也要打印（读者不能因为「工具缺失」而看不到这个缺口）。
    for verifier in ["tla", "alloy"] {
        let output = run_abe(&[
            "verify",
            "--ir",
            "examples/tool-agent/canonical-ir.json",
            "--verifier",
            verifier,
        ]);
        let stdout = stdout_of(&output);
        assert!(
            stdout.contains("properties encoded: false"),
            "{verifier}: got: {stdout}"
        );
        assert!(
            stdout.contains("traceability skeleton, not a checkable specification"),
            "{verifier}: the disclosure sentence must be printed, got: {stdout}"
        );
        assert!(
            !stdout.contains("Verified"),
            "{verifier}: UNKNOWN must never be rendered as a pass, got: {stdout}"
        );
    }

    // Petri 真正求值 deadlock / reachability，因此必须报 true。
    let output = run_abe(&[
        "verify",
        "--ir",
        "fixtures/petri/reachable-flow.ir.json",
        "--verifier",
        "petri",
        "--property",
        "deadlock",
    ]);
    let stdout = stdout_of(&output);
    assert!(
        stdout.contains("properties encoded: true"),
        "petri evaluates the property body, got: {stdout}"
    );
}

#[cfg(unix)]
#[test]
fn a_fake_tlc_reporting_no_error_is_unknown_and_exits_non_zero() {
    use std::os::unix::fs::PermissionsExt;

    // AC3：端到端反证。假启动器输出与 TLC 真实措辞同形的「没有错误」，
    // 但投影**没有**编码任何性质体（`properties_encoded == false`），
    // 因此结论必须是 `Unknown`、退出码非 0，且输出里不得出现 `Verified`。
    // 同时把落盘的 `.tla` / `.cfg` 断言到「文件名 stem == 模块头」与
    // 「cfg 只引用模块里真实定义的算子」（AC4/AC5）。
    let dir = std::env::temp_dir().join(format!("abe-cli-fake-tlc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).expect("bin dir");
    let workdir = dir.join("tmp").join("abe-formal-tla");
    std::fs::create_dir_all(&workdir).expect("workdir");
    std::fs::write(workdir.join("tla2tools.jar"), b"jar placeholder").expect("jar placeholder");

    let argv_file = dir.join("seen-argv.txt");
    let script = bin.join("java");
    let body = format!(
        "#!/bin/sh\nif [ \"$1\" = \"-version\" ]; then exit 0; fi\nprintf '%s\\n' \"$@\" > '{}'\n/bin/cat <<'TLC_OUT'\nTLC2 Version 2.19 of 08 August 2024\nStarting SANY...\nModel checking completed. No error has been found.\nTLC_OUT\n",
        argv_file.display()
    );
    std::fs::write(&script, body).expect("write fake java");
    let mut permissions = std::fs::metadata(&script).expect("metadata").permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&script, permissions).expect("chmod");

    let output = Command::new(env!("CARGO_BIN_EXE_abe"))
        .args([
            "verify",
            "--ir",
            "examples/tool-agent/canonical-ir.json",
            "--verifier",
            "tla",
        ])
        .current_dir(repo_root())
        .env("PATH", &bin)
        .env("TMPDIR", dir.join("tmp"))
        .output()
        .expect("abe binary runs");
    let stdout = stdout_of(&output);

    assert!(
        !output.status.success(),
        "an unencoded model must not exit 0 even when the tool says `no error`, stdout={stdout}"
    );
    assert!(
        stdout.contains("Unknown"),
        "the outcome must be UNKNOWN, got: {stdout}"
    );
    assert!(
        !stdout.contains("Verified"),
        "UNKNOWN must never be rendered as a pass, got: {stdout}"
    );
    assert!(
        stdout.contains("properties encoded: false"),
        "the output must disclose that properties are unencoded, got: {stdout}"
    );

    // 落盘产物：`.tla` stem == 模块头名，`.cfg` 与模块配对。
    let seen: Vec<String> = std::fs::read_to_string(&argv_file)
        .expect("the fake launcher must record its argv")
        .lines()
        .map(str::to_string)
        .collect();
    assert!(
        !seen
            .iter()
            .any(|token| token == "-deadlock" || token == "-timeout"),
        "the real call must carry neither `-deadlock` nor `-timeout`, got: {seen:?}"
    );
    let config = PathBuf::from(
        &seen[seen
            .iter()
            .position(|arg| arg == "-config")
            .expect("argv must carry -config")
            + 1],
    );
    let module = PathBuf::from(seen.last().expect("module path is the last argument"));
    assert!(
        config.exists() && module.exists(),
        "the cfg and module handed to TLC must exist on disk (cfg={}, module={})",
        config.display(),
        module.display()
    );
    let module_text = std::fs::read_to_string(&module).expect("read the written module");
    let declared = module_text
        .lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix("---- MODULE ")?
                .strip_suffix(" ----")
                .map(str::to_string)
        })
        .expect("the module must declare `---- MODULE <name> ----`");
    assert_eq!(
        module.file_stem().and_then(|stem| stem.to_str()),
        Some(declared.as_str()),
        "TLC requires the file stem to equal the declared module name"
    );
    assert!(
        !module_text.contains("== TRUE"),
        "the projection must not fabricate vacuous `== TRUE` definitions:\n{module_text}"
    );
    assert!(
        module_text.contains("Unencoded obligations (declared, NOT evaluated)"),
        "the invariant/property text must live in the unencoded comment block:\n{module_text}"
    );

    // cfg 的每个检查点都必须是模块里真实定义的算子。
    let config_text = std::fs::read_to_string(&config).expect("read the written cfg");
    let mut references = 0;
    for line in config_text
        .lines()
        .filter(|line| !line.trim_start().starts_with('\\'))
    {
        let trimmed = line.trim();
        for keyword in ["SPECIFICATION", "INVARIANT", "INIT", "NEXT"] {
            let Some(name) = trimmed.strip_prefix(keyword).map(str::trim) else {
                continue;
            };
            assert!(
                module_text
                    .lines()
                    .any(|def| def.trim().starts_with(&format!("{name} =="))),
                "`{keyword} {name}` is not defined by the module, cfg:\n{config_text}"
            );
            references += 1;
        }
    }
    assert!(
        references > 0,
        "the cfg must reference at least one operator"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unknown_outcome_writes_no_counterexample_archive() {
    let dir = std::env::temp_dir().join(format!("abe-cli-verify-archive-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("archive dir");

    let output = run_abe(&[
        "verify",
        "--ir",
        "examples/tool-agent/canonical-ir.json",
        "--verifier",
        "tla",
        "--archive-dir",
        &dir.to_string_lossy(),
    ]);
    assert!(!output.status.success());
    let entries = std::fs::read_dir(&dir)
        .expect("read archive dir")
        .collect::<Vec<_>>();
    assert!(
        entries.is_empty(),
        "UNKNOWN must not fabricate a counterexample archive"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
