//! `abe schema compatibility-report` / `check-compatibility-report` CLI behavior tests
//! (ABE-GOV-02;ABE-ENG-001 §14,§15).
//!
//! All assertions go through the real binary and real files, covering the three places in the criteria most prone to "false passes":
//! 1. the report really produces the three lists of added / removed / changed (not just an empty shell file);
//! 2. two runs on the same Schema pair are **byte-identical** (reproducible, not coincidentally identical timestamps);
//! 3. the gate **really returns non-zero** on breaking changes, a missing report, or a report that does not cover the actual diff.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn schema() -> &'static str {
    "schemas/canonical-ir/v0.1/canonical-ir.schema.json"
}

fn fixture() -> &'static str {
    "fixtures/schema-compatibility/next/canonical-ir.schema.json"
}

fn run_abe(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_abe"))
        .args(args)
        .current_dir(repo_root())
        .output()
        .expect("abe binary runs")
}

fn work_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("abe-schema-compat-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create work dir");
    dir
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

/// Generate a fixture diff report, returning (json path, markdown path).
fn generate_fixture_report(dir: &Path) -> (PathBuf, PathBuf) {
    let json = dir.join("report.json");
    let markdown = dir.join("report.md");
    let output = run_abe(&[
        "schema",
        "compatibility-report",
        "--baseline",
        schema(),
        "--current",
        fixture(),
        "--json-out",
        json.to_str().expect("utf-8 path"),
        "--markdown-out",
        markdown.to_str().expect("utf-8 path"),
    ]);
    assert!(
        output.status.success(),
        "report generation failed: {}",
        stderr(&output)
    );
    (json, markdown)
}

#[test]
fn report_lists_added_removed_and_changed_fields() {
    let dir = work_dir("sections");
    let (json_path, markdown_path) = generate_fixture_report(&dir);

    let raw = std::fs::read_to_string(&json_path).expect("json report readable");
    let report: serde_json::Value = serde_json::from_str(&raw).expect("json report parses");

    assert_eq!(
        report["format"], "abe.ir-schema-compatibility/v1",
        "report must declare its format"
    );

    for section in ["added", "removed", "changed"] {
        let items = report[section]
            .as_array()
            .unwrap_or_else(|| panic!("`{section}` must be an array: {raw}"));
        assert!(
            !items.is_empty(),
            "`{section}` must not be empty for the fixture pair: {raw}"
        );
    }

    assert_eq!(report["breaking"], serde_json::Value::Bool(true));
    assert!(report["breaking_reasons"]
        .as_array()
        .expect("breaking reasons array")
        .iter()
        .any(|reason| reason
            .as_str()
            .expect("reason string")
            .contains("/properties/agent_definition/properties/description")));

    let markdown = std::fs::read_to_string(&markdown_path).expect("markdown report readable");
    for change in ["added", "removed", "changed"]
        .iter()
        .flat_map(|section| report[section].as_array().expect("array"))
    {
        let path = change["path"].as_str().expect("path string");
        assert!(
            markdown.contains(path),
            "markdown report must list `{path}`: {markdown}"
        );
    }
    assert!(markdown.contains("## Added fields (1)"), "{markdown}");
    assert!(markdown.contains("## Removed fields (1)"), "{markdown}");
    assert!(markdown.contains("## Changed fields (2)"), "{markdown}");
}

#[test]
fn report_is_byte_identical_across_runs() {
    let dir = work_dir("determinism");
    let first_dir = dir.join("first");
    let second_dir = dir.join("second");
    std::fs::create_dir_all(&first_dir).expect("first dir");
    std::fs::create_dir_all(&second_dir).expect("second dir");

    let (first_json, first_md) = generate_fixture_report(&first_dir);
    let (second_json, second_md) = generate_fixture_report(&second_dir);

    assert_eq!(
        std::fs::read(&first_json).expect("read"),
        std::fs::read(&second_json).expect("read"),
        "same schema pair must render byte-identical JSON"
    );
    assert_eq!(
        std::fs::read(&first_md).expect("read"),
        std::fs::read(&second_md).expect("read"),
        "same schema pair must render byte-identical Markdown"
    );
}

#[test]
fn gate_fails_on_breaking_change() {
    let dir = work_dir("breaking");
    let (json, markdown) = generate_fixture_report(&dir);

    let output = run_abe(&[
        "schema",
        "check-compatibility-report",
        "--actual",
        json.to_str().expect("utf-8 path"),
        "--report",
        json.to_str().expect("utf-8 path"),
        "--markdown",
        markdown.to_str().expect("utf-8 path"),
    ]);

    assert!(
        !output.status.success(),
        "breaking changes must fail the gate, stdout: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(
        stderr(&output).contains("Breaking changes must fail"),
        "gate must explain the breaking failure: {}",
        stderr(&output)
    );
}

#[test]
fn gate_fails_when_report_is_missing() {
    let dir = work_dir("missing");
    let (json, _) = generate_fixture_report(&dir);
    let missing = dir.join("does-not-exist.json");

    let output = run_abe(&[
        "schema",
        "check-compatibility-report",
        "--actual",
        json.to_str().expect("utf-8 path"),
        "--report",
        missing.to_str().expect("utf-8 path"),
    ]);

    assert!(
        !output.status.success(),
        "missing report must fail the gate"
    );
    assert!(
        stderr(&output).contains("lacks a machine-readable report"),
        "gate must report the missing report: {}",
        stderr(&output)
    );
}

#[test]
fn gate_fails_when_committed_report_does_not_cover_actual_diff() {
    let dir = work_dir("coverage");
    let (actual_json, _) = generate_fixture_report(&dir);

    // The repository's report corresponds to "no structural difference"; the fixture diff must make it judge as uncovered.
    let output = run_abe(&[
        "schema",
        "check-compatibility-report",
        "--actual",
        actual_json.to_str().expect("utf-8 path"),
    ]);

    assert!(
        !output.status.success(),
        "an empty committed report must not cover a real diff (stdout: {})",
        String::from_utf8_lossy(&output.stdout)
    );
    let errors = stderr(&output);
    assert!(
        errors.contains("does not cover the actual added field")
            && errors.contains("does not cover the actual removed field"),
        "gate must name the uncovered sections: {errors}"
    );
}

#[test]
fn gate_passes_for_unchanged_schema() {
    let dir = work_dir("unchanged");
    let actual = dir.join("actual.json");
    let output = run_abe(&[
        "schema",
        "compatibility-report",
        "--baseline",
        schema(),
        "--current",
        schema(),
        "--json-out",
        actual.to_str().expect("utf-8 path"),
    ]);
    assert!(output.status.success(), "{}", stderr(&output));

    let output = run_abe(&[
        "schema",
        "check-compatibility-report",
        "--actual",
        actual.to_str().expect("utf-8 path"),
    ]);
    assert!(
        output.status.success(),
        "unchanged schema must pass the gate: {}",
        stderr(&output)
    );
}

#[test]
fn baseline_must_be_explicit() {
    let output = run_abe(&["schema", "compatibility-report", "--current", schema()]);
    assert!(!output.status.success(), "missing baseline must fail");
    assert!(
        stderr(&output).contains("--baseline") || stderr(&output).contains("baseline"),
        "error must mention the missing baseline: {}",
        stderr(&output)
    );
}

#[test]
fn baseline_can_be_resolved_from_git_ref() {
    let dir = work_dir("git-ref");
    let json = dir.join("head.json");
    let output = run_abe(&[
        "schema",
        "compatibility-report",
        "--baseline-ref",
        "HEAD",
        "--current",
        schema(),
        "--json-out",
        json.to_str().expect("utf-8 path"),
    ]);
    assert!(output.status.success(), "{}", stderr(&output));

    let raw = std::fs::read_to_string(&json).expect("report readable");
    let report: serde_json::Value = serde_json::from_str(&raw).expect("report parses");
    assert_eq!(report["baseline"]["label"], "git:HEAD");

    let output = run_abe(&[
        "schema",
        "compatibility-report",
        "--baseline-ref",
        "refs/heads/definitely-not-a-ref",
        "--current",
        schema(),
    ]);
    assert!(
        !output.status.success(),
        "an unresolvable baseline ref must fail closed"
    );
    assert!(
        stderr(&output).contains("cannot resolve baseline"),
        "error must name the unresolvable baseline: {}",
        stderr(&output)
    );
}

/// The report sample committed in the fixture directory must be byte-identical to the tool's real output.
///
/// This assertion pins the criterion "all three lists in the report are non-empty" into repository content:
/// the basis for judgment is **the bytes the tool produces**, not Markdown hand-written by someone.
#[test]
fn fixture_report_matches_committed_golden_sample() {
    let dir = work_dir("golden");
    let (json, markdown) = generate_fixture_report(&dir);

    for (generated, committed) in [
        (&json, "fixtures/schema-compatibility/expected-report.json"),
        (
            &markdown,
            "fixtures/schema-compatibility/expected-report.md",
        ),
    ] {
        let expected = std::fs::read_to_string(repo_root().join(committed))
            .unwrap_or_else(|e| panic!("cannot read `{committed}`: {e}"));
        let actual = std::fs::read_to_string(generated).expect("generated report readable");
        assert_eq!(
            actual, expected,
            "`{committed}` does not match the tool output: after changing the Schema / fixture or report format, regenerate and commit (see fixtures/schema-compatibility/README.md)"
        );
    }
}
