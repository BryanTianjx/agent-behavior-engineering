//! `abe verify` CLI behavior tests (ABE-ENG-001 §8.3,§12.4 POC-014).
//!
//! Two hard constraints are actually executed here (not just checking library function return values):
//! 1. when an external formal tool is unavailable, the verdict must be `UNKNOWN` and the exit code non-zero;
//! 2. in-process Petri Net analysis can yield `Verified` / `CounterexampleFound`,
//!    and write the counterexample into the output.
//!
//! Tool availability is forced to "unavailable" by clearing the child process `PATH`, so assertions do not depend on
//! whether TLC / Java are installed on the dev machine (reproducible).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

/// Run `abe` with the child process `PATH` cleared (ensuring external tools are unavailable).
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
        // the version still comes from the registry, proving "reproducible version" rather than a hardcoded string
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
    // QA-001: when the projection encodes no property/invariant bodies, it must say so itself;
    // the external-tool-missing path must print it too (readers must not miss this gap just because the tool is missing).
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

    // Petri actually evaluates deadlock / reachability, so it must report true.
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

    // AC3: end-to-end counterproof. The fake launcher outputs a "no error has been found" shaped like TLC's real wording,
    // but the projection **does not** encode any property body (`properties_encoded == false`),
    // so the verdict must be `Unknown`, the exit code non-zero, and `Verified` must not appear in the output.
    // Also assert the written `.tla` / `.cfg` files for "file stem == module header" and
    // "cfg references only operators actually defined in the module" (AC4/AC5).
    // The CLI refuses to execute an artifact that does not match the pinned
    // digest, so the fake launcher can only be exercised with the real pinned
    // jar. When it is not vendored/prepared, skip rather than fake a pass.
    let pinned_jar = repo_root().join("tools/tla/tla2tools.jar");
    if !pinned_jar.is_file() {
        println!(
            "SKIP a_fake_tlc_reporting_no_error_is_unknown_and_exits_non_zero:              pinned tla2tools.jar not vendored (tools/tla/tla2tools.jar); the argv contract              is covered by crates/abe-formal-tla/tests/argv_contract.rs"
        );
        return;
    }

    let dir = std::env::temp_dir().join(format!("abe-cli-fake-tlc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).expect("bin dir");
    let workdir = dir.join("tmp").join("abe-formal-tla");
    std::fs::create_dir_all(&workdir).expect("workdir");
    std::fs::copy(&pinned_jar, workdir.join("tla2tools.jar")).expect("jar copy");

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

    // Written artifacts: `.tla` stem == module header name, `.cfg` paired with the module.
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

    // Every checkpoint in the cfg must be an operator actually defined in the module.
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
