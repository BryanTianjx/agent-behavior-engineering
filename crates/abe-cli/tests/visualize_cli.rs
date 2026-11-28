//! `abe visualize` 端到端验收：真实执行二进制，检查落盘产物。
//!
//! 覆盖卡面验收 1–4 的命令行入口：
//! - `--view all` 渲染 7 个视图，`--format mermaid,svg,png,pdf` 产出 28 个文件；
//! - 架构 / 依赖视图必须显式提供 `--architecture-root`（否则报错，不静默回退）；
//! - IR 派生视图缺少 `--ir` 时报错；
//! - 未知视图 / 格式报错。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("abe-vis-cli-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir is creatable");
    dir
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_abe"))
        .args(args)
        .current_dir(repo_root())
        .output()
        .expect("abe binary runs")
}

#[test]
fn cli_renders_every_view_in_every_format() {
    let out = scratch_dir("all");
    let output = run(&[
        "visualize",
        "--ir",
        "examples/tool-agent/canonical-ir.json",
        "--view",
        "all",
        "--format",
        "mermaid,svg,png,pdf",
        "--architecture-root",
        ".",
        "--output",
        out.to_str().expect("utf-8 path"),
    ]);
    assert!(
        output.status.success(),
        "abe visualize failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let views = [
        "sequence",
        "state",
        "flowchart",
        "activity",
        "workflow",
        "architecture",
        "dependency",
    ];
    for view in views {
        for extension in ["mmd", "svg", "png", "pdf"] {
            let path = out.join(format!("tool-agent.{view}.{extension}"));
            let metadata = std::fs::metadata(&path)
                .unwrap_or_else(|e| panic!("missing {}: {e}", path.display()));
            assert!(metadata.len() > 0, "{} 是空文件", path.display());
        }
    }

    // PNG 必须是真 PNG，SVG 必须带派生视图身份
    let png = std::fs::read(out.join("tool-agent.state.png")).expect("state png readable");
    assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    let svg =
        std::fs::read_to_string(out.join("tool-agent.state.svg")).expect("state svg readable");
    assert!(svg.contains("data-derived-view=\"true\""));
    assert!(svg.contains("data-source-ir-digest="));

    // 依赖视图的 SVG 携带事实摘要，而不是伪造 IR 摘要
    let dep_svg = std::fs::read_to_string(out.join("tool-agent.dependency.svg"))
        .expect("dependency svg readable");
    assert!(dep_svg.contains("data-source-facts-digest="));
    assert!(!dep_svg.contains("data-source-ir-digest="));

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("derived view, not authoritative"));
    assert!(stdout.contains("architecture facts digest:"));

    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn cli_prints_machine_readable_node_index_with_json() {
    let out = scratch_dir("json");
    let output = run(&[
        "visualize",
        "--ir",
        "examples/tool-agent/canonical-ir.json",
        "--view",
        "state",
        "--json",
        "--output",
        out.to_str().expect("utf-8 path"),
    ]);
    assert!(output.status.success(), "abe visualize --json failed");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let start = stdout.find('{').expect("json payload present");
    let end = stdout.rfind('}').expect("json payload terminated");
    let parsed: serde_json::Value =
        serde_json::from_str(&stdout[start..=end]).expect("stdout carries valid JSON");

    assert_eq!(parsed["view"], "state");
    assert_eq!(parsed["is_derived_view"], true);
    let nodes = parsed["nodes"].as_array().expect("nodes array");
    assert!(!nodes.is_empty());
    for node in nodes {
        assert!(
            node["ir_element_ref"].as_str().is_some(),
            "每个节点都必须带 ir_element_ref"
        );
        assert!(node["node_id"].as_str().is_some());
    }

    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn cli_rejects_architecture_views_without_facts_root() {
    let out = scratch_dir("no-root");
    let output = run(&[
        "visualize",
        "--view",
        "dependency",
        "--output",
        out.to_str().expect("utf-8 path"),
    ]);
    assert!(
        !output.status.success(),
        "缺少 --architecture-root 时必须失败"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("architecture-root"),
        "错误信息应指出所需参数，实际：{stderr}"
    );
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn cli_rejects_ir_views_without_ir() {
    let out = scratch_dir("no-ir");
    let output = run(&[
        "visualize",
        "--view",
        "state",
        "--output",
        out.to_str().expect("utf-8 path"),
    ]);
    assert!(!output.status.success(), "缺少 --ir 时必须失败");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("--ir"),
        "错误信息应指出所需参数，实际：{stderr}"
    );
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn cli_rejects_unknown_view_and_format() {
    let out = scratch_dir("unknown");
    let bad_view = run(&[
        "visualize",
        "--ir",
        "examples/tool-agent/canonical-ir.json",
        "--view",
        "no-such-view",
        "--output",
        out.to_str().expect("utf-8 path"),
    ]);
    assert!(!bad_view.status.success());
    assert!(String::from_utf8_lossy(&bad_view.stderr).contains("unknown view"));

    let bad_format = run(&[
        "visualize",
        "--ir",
        "examples/tool-agent/canonical-ir.json",
        "--format",
        "jpeg",
        "--output",
        out.to_str().expect("utf-8 path"),
    ]);
    assert!(!bad_format.status.success());
    assert!(String::from_utf8_lossy(&bad_format.stderr).contains("unknown format"));
    let _ = std::fs::remove_dir_all(&out);
}
