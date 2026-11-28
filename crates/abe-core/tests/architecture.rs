//! 架构不变式测试：依赖方向约束。
//!
//! 依据 ABE-ENG-001 §5.1：
//! > 模块事件/接口使用稳定 DTO 或 Trait，不允许循环依赖。
//! > 依赖方向应通过 cargo tree 与架构测试约束。
//! > Domain/IR 不得依赖 API、Storage、具体 Backend 或第三方 CLI。
//!
//! 本测试直接解析每个 crate 的 `Cargo.toml` 依赖声明，断言：
//! 1. 领域层（core / domain / diagnostics）不依赖任何高层 crate；
//! 2. IR / Model / Contract / Evidence 不依赖 API、Storage、Backend、Formal、Analysis；
//! 3. 不存在依赖环（按层号严格递减）。

use std::collections::BTreeMap;
use std::path::Path;

/// crate 分层（层号越小越底层）。
fn layer_of(crate_name: &str) -> u8 {
    match crate_name {
        "abe-core" => 0,
        "abe-domain" | "abe-diagnostics" => 1,
        "abe-ir" | "abe-model" | "abe-contract" | "abe-evidence" => 2,
        "abe-schema" | "abe-validator" | "abe-transform" => 3,
        "abe-backend-msc" | "abe-backend-sdl" | "abe-backend-bpmn" | "abe-analysis-petri"
        | "abe-formal-tla" | "abe-formal-alloy" => 4,
        "abe-compiler" | "abe-conformance" | "abe-project" => 5,
        "abe-storage" => 6,
        "abe-api" | "abe-cli" => 7,
        _ => u8::MAX,
    }
}

/// 禁止出现在领域层的 crate。
const FORBIDDEN_IN_DOMAIN: &[&str] = &[
    "abe-api",
    "abe-storage",
    "abe-backend-msc",
    "abe-backend-sdl",
    "abe-backend-bpmn",
    "abe-analysis-petri",
    "abe-formal-tla",
    "abe-formal-alloy",
    "abe-compiler",
    "abe-conformance",
    "abe-project",
];

fn repo_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

/// 读取某个 crate 声明的内部（path）依赖。
fn internal_dependencies(crate_name: &str) -> Vec<String> {
    let manifest = repo_root()
        .join("crates")
        .join(crate_name)
        .join("Cargo.toml");
    let raw = std::fs::read_to_string(&manifest)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", manifest.display()));

    let mut deps = Vec::new();
    for line in raw.lines() {
        let line = line.trim();
        // 形如 `abe-core = { path = "../abe-core", version = "0.1.0" }`
        if let Some((name, rest)) = line.split_once('=') {
            let name = name.trim();
            if !name.starts_with("abe-") {
                continue;
            }
            if rest.contains("path =") {
                deps.push(name.to_string());
            }
        }
    }
    deps
}

fn all_crates() -> Vec<String> {
    let dir = repo_root().join("crates");
    let mut out: Vec<String> = std::fs::read_dir(&dir)
        .expect("crates directory exists")
        .flatten()
        .filter(|e| e.path().join("Cargo.toml").is_file())
        .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
        .collect();
    out.sort();
    out
}

#[test]
fn workspace_has_all_22_crates() {
    let crates = all_crates();
    assert_eq!(
        crates.len(),
        22,
        "ABE-ENG-001 §5 规定了 22 个 crate，实际：{crates:?}"
    );
}

#[test]
fn domain_layer_does_not_depend_on_upper_layers() {
    for name in ["abe-core", "abe-domain", "abe-diagnostics"] {
        for dep in internal_dependencies(name) {
            assert!(
                !FORBIDDEN_IN_DOMAIN.contains(&dep.as_str()),
                "{name} 不得依赖 {dep}（ABE-ENG-001 §5.1）"
            );
        }
    }
}

#[test]
fn ir_model_contract_evidence_do_not_depend_on_api_storage_or_backends() {
    for name in ["abe-ir", "abe-model", "abe-contract", "abe-evidence"] {
        for dep in internal_dependencies(name) {
            assert!(
                !FORBIDDEN_IN_DOMAIN.contains(&dep.as_str()),
                "{name} 不得依赖 {dep}（ABE-ENG-001 §5.1：Domain/IR 不得依赖 API、Storage、具体 Backend）"
            );
        }
    }
}

#[test]
fn dependency_direction_never_points_upward() {
    // 建立依赖图并按层号检查：依赖只能指向**同层或更低层**，绝不指向更高层。
    //
    // 说明：ABE-ENG-001 §5.1 把 `abe-ir / abe-model / abe-contract / abe-evidence`
    // 列为同一层（L2），因此**同层依赖是合法的**（例如 abe-model → abe-ir）。
    // 禁止的是「向上依赖」——高层 crate 依赖低层是允许的，反之不允许。
    let mut graph: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for name in all_crates() {
        graph.insert(name.clone(), internal_dependencies(&name));
    }

    for (name, deps) in &graph {
        let from = layer_of(name);
        assert_ne!(from, u8::MAX, "未知 crate {name}，请更新 layer_of");
        for dep in deps {
            let to = layer_of(dep);
            assert_ne!(to, u8::MAX, "未知 crate {dep}，请更新 layer_of");
            assert!(
                to <= from,
                "依赖方向违规：{name}（L{from}）依赖 {dep}（L{to}）——不得向上依赖"
            );
        }
    }
}

#[test]
fn no_cyclic_dependencies() {
    // 拓扑排序：无法排完即存在环
    let mut graph: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for name in all_crates() {
        graph.insert(name.clone(), internal_dependencies(&name));
    }

    let mut in_degree: BTreeMap<String, usize> =
        graph.keys().map(|k| (k.clone(), 0usize)).collect();
    for deps in graph.values() {
        for dep in deps {
            *in_degree.entry(dep.clone()).or_insert(0) += 1;
        }
    }

    let mut queue: Vec<String> = in_degree
        .iter()
        .filter(|(_, d)| **d == 0)
        .map(|(k, _)| k.clone())
        .collect();
    let mut visited = 0usize;
    while let Some(node) = queue.pop() {
        visited += 1;
        for dep in graph.get(&node).into_iter().flatten() {
            let entry = in_degree.get_mut(dep).expect("dep is a known crate");
            *entry -= 1;
            if *entry == 0 {
                queue.push(dep.clone());
            }
        }
    }

    assert_eq!(
        visited,
        graph.len(),
        "检测到循环依赖，未能拓扑排序全部 crate（共 {} 个）",
        graph.len()
    );
}

#[test]
fn every_crate_declares_its_responsibility() {
    // 每个 crate 的 Cargo.toml 必须带 description，便于评审时对照 §5 的职责表
    for name in all_crates() {
        let manifest = repo_root().join("crates").join(&name).join("Cargo.toml");
        let raw = std::fs::read_to_string(&manifest).expect("manifest readable");
        assert!(
            raw.contains("description ="),
            "{name} 的 Cargo.toml 缺少 description（ABE-ENG-001 §5 要求职责可追溯）"
        );
    }
}
