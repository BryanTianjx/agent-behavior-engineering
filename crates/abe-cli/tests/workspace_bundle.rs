//! `abe workspace bundle` 端到端验收（ABE-VIS-02 / ABE-ADR-012）。
//!
//! 覆盖卡面判据 2 / 3 / 4 中可在 CI 里执行的断言：
//! - 决策 9：bundle 根对象必须携带 `bundle_schema_version`（无版本前端必须拒绝加载）；
//! - 决策 3 + ADR-011 决策 1：bundle 声明 `writes_back_to_ir = false`，且 CLI **不存在**
//!   写回 IR 的子命令；
//! - 决策 8：bundle 中每个视图的 `node_id` 集合与 `abe visualize --json` 输出**相等**；
//! - 决策 7：覆盖率分母是 IR 模型元素（不是图形节点数），口径字段必须显式声明；
//! - 版本比较：同一 `package_id` 的不同 `behavior_version` 允许同时进入 bundle 并产出比较结果，
//!   完全重复的 `(package_id, behavior_version)` 必须被拒绝。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

/// 仓库根目录（`crates/abe-cli` 上溯两级）。
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

/// 独占的临时目录（按 PID + 名称隔离，重复运行前先清空）。
fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("abe-ws-bundle-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir is creatable");
    dir
}

/// 运行 `abe` 二进制。
fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_abe"))
        .args(args)
        .current_dir(repo_root())
        .output()
        .expect("abe binary runs")
}

/// 运行 `abe workspace bundle` 并返回落盘的 bundle JSON。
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

/// 从 `abe visualize --json` 的 stdout 里取出 JSON 对象（人类可读行在前，JSON 在尾部）。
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

/// 生成同一 IR 包的第二个版本（只改 `behavior_version` 与一个状态名）。
///
/// 版本比较必须能在**同一 `package_id`** 上覆盖，否则「模型版本比较」只能退化成跨模型对比。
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
        "决策 9：bundle 根对象必须携带契约版本"
    );
    assert_eq!(
        bundle["read_only"]["writes_back_to_ir"], false,
        "决策 3 / ADR-011 决策 1：bundle 不得声明写回 IR 的通道"
    );
    assert_eq!(bundle["read_only"]["authoritative_source"], "Canonical IR");

    let statements = bundle["read_only"]["statements"]
        .as_array()
        .expect("statements is an array");
    assert!(
        statements.len() >= 3,
        "只读契约至少复述三条约束，实际 {}",
        statements.len()
    );
    let joined = statements
        .iter()
        .map(|s| s.as_str().unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        joined.contains("ABE-ADR-011"),
        "必须复述 ADR-011 的派生视图约束"
    );
    assert!(joined.contains("ABE-VIS-001"), "必须复述 VIS-001 §3.2");
    assert!(joined.contains("ABE-ADR-012"), "必须复述 ADR-012 决策 3");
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
    assert!(help.contains("bundle"), "`bundle` 子命令必须存在");
    for forbidden in ["write", "import", "apply", "upload", "sync", "edit"] {
        assert!(
            !help.contains(forbidden),
            "决策 3：`abe workspace` 不得提供写回/导入子命令，但 help 含 `{forbidden}`"
        );
    }
}

#[test]
fn bundle_view_node_ids_match_visualize_json() {
    let bundle = build_bundle(&["examples/tool-agent/canonical-ir.json"], "node-ids");
    let model = &bundle["models"][0];
    let views = model["views"].as_array().expect("views is an array");
    assert!(!views.is_empty(), "至少一个派生视图");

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
            "决策 8：视图 `{name}` 的 node_id 集合必须与 `abe visualize --json` 相等"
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
    assert!(census_total > 0, "分母必须来自 IR 模型元素");

    let views = model["views"].as_array().expect("views is an array");
    for view in views {
        let coverage = &view["projection_coverage"];
        assert_eq!(
            coverage["model_element_total"].as_u64(),
            Some(census_total),
            "决策 7：覆盖率分母必须是 IR 模型元素总数，不是图形节点数"
        );
        let covered = coverage["covered_ir_elements"]
            .as_u64()
            .expect("covered elements");
        assert!(
            covered <= census_total,
            "分子不得大于分母（{} > {census_total}）",
            covered
        );
        let basis = coverage["denominator_basis"]
            .as_str()
            .expect("denominator_basis");
        assert!(
            basis.to_lowercase().contains("ir model elements"),
            "口径必须显式声明为 IR 模型元素：{basis}"
        );
        assert!(
            !basis.to_lowercase().contains("counted from diagram nodes"),
            "口径不得以图形节点数为分母：{basis}"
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
        "同一 package_id 的两个版本必须都能进入 bundle"
    );
    let comparison = &bundle["comparisons"][0];
    assert_eq!(comparison["same_package"], true, "同包内的版本比较");
    assert_eq!(comparison["left_behavior_version"], "0.1.0");
    assert_eq!(comparison["right_behavior_version"], "0.2.0");
    assert_eq!(
        comparison["ir_digest_changed"], true,
        "版本变更必须改变 IR 摘要"
    );
    assert_ne!(
        comparison["left_ir_digest"], comparison["right_ir_digest"],
        "两侧摘要必须可区分"
    );

    // 只改了状态名 → 至少一个视图出现 relabeled 节点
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
        "版本比较必须能报出标签变化，实际 {relabeled}"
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
        "完全重复的 (package_id, behavior_version) 必须被拒绝"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("duplicate"),
        "错误必须指明重复，实际：{stderr}"
    );
}
