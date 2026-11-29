//! `abe workspace bundle` end-to-end acceptance (ABE-VIS-02 / ABE-ADR-012).
//!
//! Cover the assertions from card criteria 2 / 3 / 4 that can run in CI:
//! - Decision 9: the bundle root object must carry `bundle_schema_version` (a versionless frontend must refuse to load);
//! - Decision 3 + ADR-011 Decision 1: the bundle declares `writes_back_to_ir = false`, and the CLI **has no**
//!   subcommand that writes back to the IR;
//! - Decision 8: each view's `node_id` set in the bundle is **equal** to the `abe visualize --json` output;
//! - Decision 7: the coverage denominator is IR model elements (not the number of diagram nodes), and the convention field must be declared explicitly;
//! - Version comparison: different `behavior_version`s of the same `package_id` may enter the bundle together and produce a comparison,
//!   while an exact duplicate `(package_id, behavior_version)` must be rejected.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

/// Repository root (two levels up from `crates/abe-cli`).
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

/// Exclusive scratch directory (isolated by PID + name, cleared before each run).
fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("abe-ws-bundle-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir is creatable");
    dir
}

/// Run the `abe` binary.
fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_abe"))
        .args(args)
        .current_dir(repo_root())
        .output()
        .expect("abe binary runs")
}

/// Run `abe workspace bundle` and return the bundle JSON written to disk.
fn build_bundle(models: &[&str], name: &str) -> Value {
    let dir = scratch_dir(name);
    let out = dir.join("workspace-bundle.json");
    let mut args = vec!["workspace".to_string(), "bundle".to_string()];
    for model in models {
        args.push("--model".to_string());
        args.push((*model).to_string());
    }
    args.push("--out".to_string());
    args.push(out.display().to_string());
    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();

    let output = run(&borrowed);
    assert!(
        output.status.success(),
        "abe workspace bundle failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let raw = std::fs::read_to_string(&out).expect("bundle is written");
    serde_json::from_str(&raw).expect("bundle is valid JSON")
}

/// Extract the JSON object from `abe visualize --json` stdout (human-readable lines first, JSON at the end).
fn visualize_artifact(ir: &str, view: &str) -> Value {
    let dir = scratch_dir(&format!("visualize-{view}"));
    let out_dir = dir.display().to_string();
    let output = run(&[
        "visualize",
        "--ir",
        ir,
        "--view",
        view,
        "--json",
        "--output",
        &out_dir,
    ]);
    assert!(
        output.status.success(),
        "abe visualize failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("stdout is utf-8");
    let start = stdout
        .lines()
        .position(|line| line.trim_start() == "{")
        .unwrap_or_else(|| panic!("no JSON object in visualize stdout:\n{stdout}"));
    let json = stdout.lines().skip(start).collect::<Vec<_>>().join("\n");
    serde_json::from_str(&json).expect("visualize --json emits a JSON object")
}

/// Generate a second version of the same IR package (changing only `behavior_version` and one state name).
///
/// Version comparison must work on the **same `package_id`**, otherwise "model version comparison" degrades to cross-model comparison.
fn write_version_two(dir: &Path) -> PathBuf {
    let raw = std::fs::read_to_string(repo_root().join("examples/tool-agent/canonical-ir.json"))
        .expect("example IR is readable");
    let mut ir: Value = serde_json::from_str(&raw).expect("example IR is valid JSON");
    ir["behavior_version"] = Value::String("0.2.0".to_string());
    ir["agent_definition"]["behavior_version"] = Value::String("0.2.0".to_string());
    let states = ir["states"]
        .as_array_mut()
        .expect("states is an array of model elements");
    for state in states.iter_mut() {
        if state["state_id"] == Value::String("READY".to_string()) {
            state["name"] = Value::String("READY_V2".to_string());
        }
    }
    let path = dir.join("tool-agent-v2.canonical-ir.json");
    std::fs::write(
        &path,
        serde_json::to_string_pretty(&ir).expect("IR re-serializes"),
    )
    .expect("v2 fixture is writable");
    path
}

#[test]
fn bundle_declares_read_only_contract() {
    let bundle = build_bundle(&["examples/tool-agent/canonical-ir.json"], "read-only");

    assert_eq!(
        bundle["bundle_schema_version"], "abe-workspace-bundle/v0.1",
        "Decision 9: the bundle root object must carry a contract version"
    );
    assert_eq!(
        bundle["read_only"]["writes_back_to_ir"], false,
        "Decision 3 / ADR-011 Decision 1: the bundle must not declare a channel that writes back to the IR"
    );
    assert_eq!(bundle["read_only"]["authoritative_source"], "Canonical IR");

    let statements = bundle["read_only"]["statements"]
        .as_array()
        .expect("statements is an array");
    assert!(
        statements.len() >= 3,
        "the read-only contract must restate at least three constraints, actual {}",
        statements.len()
    );
    let joined = statements
        .iter()
        .map(|s| s.as_str().unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        joined.contains("ABE-ADR-011"),
        "must restate ADR-011's derived-view constraint"
    );
    assert!(joined.contains("ABE-VIS-001"), "must restate VIS-001 §3.2");
    assert!(
        joined.contains("ABE-ADR-012"),
        "must restate ADR-012 Decision 3"
    );
}

#[test]
fn workspace_cli_exposes_no_write_back_subcommand() {
    let output = run(&["workspace", "--help"]);
    assert!(
        output.status.success(),
        "abe workspace --help failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let help = String::from_utf8_lossy(&output.stdout).to_lowercase();
    assert!(
        help.contains("bundle"),
        "the `bundle` subcommand must exist"
    );
    for forbidden in ["write", "import", "apply", "upload", "sync", "edit"] {
        assert!(
            !help.contains(forbidden),
            "Decision 3: `abe workspace` must not offer write-back/import subcommands, but help contains `{forbidden}`"
        );
    }
}

#[test]
fn bundle_view_node_ids_match_visualize_json() {
    let bundle = build_bundle(&["examples/tool-agent/canonical-ir.json"], "node-ids");
    let model = &bundle["models"][0];
    let views = model["views"].as_array().expect("views is an array");
    assert!(!views.is_empty(), "at least one derived view");

    for view in views {
        let name = view["view"].as_str().expect("view name");
        let bundle_ids: Vec<String> = view["artifact"]["nodes"]
            .as_array()
            .expect("nodes is an array")
            .iter()
            .map(|node| node["node_id"].as_str().expect("node_id").to_string())
            .collect();

        let artifact = visualize_artifact("examples/tool-agent/canonical-ir.json", name);
        let cli_ids: Vec<String> = artifact["nodes"]
            .as_array()
            .expect("nodes is an array")
            .iter()
            .map(|node| node["node_id"].as_str().expect("node_id").to_string())
            .collect();

        assert_eq!(
            bundle_ids, cli_ids,
            "Decision 8: the `node_id` set of view `{name}` must equal `abe visualize --json`"
        );
    }
}

#[test]
fn bundle_projection_coverage_uses_ir_element_denominator() {
    let bundle = build_bundle(&["examples/tool-agent/canonical-ir.json"], "coverage");
    let model = &bundle["models"][0];
    let census_total = model["ir_element_census"]["total"]
        .as_u64()
        .expect("census total");
    assert!(
        census_total > 0,
        "the denominator must come from IR model elements"
    );

    let views = model["views"].as_array().expect("views is an array");
    for view in views {
        let coverage = &view["projection_coverage"];
        assert_eq!(
            coverage["model_element_total"].as_u64(),
            Some(census_total),
            "Decision 7: the coverage denominator must be the total number of IR model elements, not the number of diagram nodes"
        );
        let covered = coverage["covered_ir_elements"]
            .as_u64()
            .expect("covered elements");
        assert!(
            covered <= census_total,
            "the numerator must not exceed the denominator ({} > {census_total})",
            covered
        );
        let basis = coverage["denominator_basis"]
            .as_str()
            .expect("denominator_basis");
        assert!(
            basis.to_lowercase().contains("ir model elements"),
            "the convention must be explicitly declared as IR model elements: {basis}"
        );
        assert!(
            !basis.to_lowercase().contains("counted from diagram nodes"),
            "the convention must not use the diagram node count as the denominator: {basis}"
        );
    }
}

#[test]
fn bundle_compares_two_versions_of_the_same_package() {
    let dir = scratch_dir("version-compare");
    let v2 = write_version_two(&dir);
    let v1 = "examples/tool-agent/canonical-ir.json";
    let v2 = v2.display().to_string();
    let bundle = build_bundle(&[v1, v2.as_str()], "version-compare-out");

    assert_eq!(
        bundle["models"].as_array().expect("models").len(),
        2,
        "both versions of the same package_id must be able to enter the bundle"
    );
    let comparison = &bundle["comparisons"][0];
    assert_eq!(
        comparison["same_package"], true,
        "version comparison within the same package"
    );
    assert_eq!(comparison["left_behavior_version"], "0.1.0");
    assert_eq!(comparison["right_behavior_version"], "0.2.0");
    assert_eq!(
        comparison["ir_digest_changed"], true,
        "a version change must change the IR digest"
    );
    assert_ne!(
        comparison["left_ir_digest"], comparison["right_ir_digest"],
        "the two digests must be distinguishable"
    );

    // Only a state name changed → at least one view has relabeled nodes
    let relabeled: usize = comparison["views"]
        .as_array()
        .expect("views")
        .iter()
        .map(|view| {
            view["nodes_relabeled"]
                .as_array()
                .map(|items| items.len())
                .unwrap_or(0)
        })
        .sum();
    assert!(
        relabeled >= 1,
        "version comparison must report label changes, actual {relabeled}"
    );
}

#[test]
fn bundle_rejects_duplicate_model_version() {
    let dir = scratch_dir("duplicate");
    let copy = dir.join("tool-agent-copy.canonical-ir.json");
    std::fs::copy(
        repo_root().join("examples/tool-agent/canonical-ir.json"),
        &copy,
    )
    .expect("copy fixture");
    let copy = copy.display().to_string();
    let output = run(&[
        "workspace",
        "bundle",
        "--model",
        "examples/tool-agent/canonical-ir.json",
        "--model",
        &copy,
        "--out",
        &dir.join("unused.json").display().to_string(),
    ]);
    assert!(
        !output.status.success(),
        "an exact duplicate (package_id, behavior_version) must be rejected"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("duplicate"),
        "the error must indicate the duplication, actual: {stderr}"
    );
}
