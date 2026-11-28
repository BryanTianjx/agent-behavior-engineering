//! 架构不变式测试：依赖方向约束。
//!
//! 依据 ABE-ENG-001 §5.1：
//! > 模块事件/接口使用稳定 DTO 或 Trait，不允许循环依赖。
//! > 依赖方向应通过 cargo tree 与架构测试约束。
//! > Domain/IR 不得依赖 API、Storage、具体 Backend 或第三方 CLI。
//!
//! 事实来源：`abe_core::architecture`（机器可读的 crate 分层与内部依赖）。
//! 本测试与依赖视图（`abe_model::visualization` 的 architecture / dependency 视图）
//! 消费**同一份**事实，因此视图不可能与门禁结论漂移（ABE-VIS-001 §9 Phase 1）。
//!
//! 断言：
//! 1. 工作区 crate 数量与分层表一一对应；
//! 2. 领域层（core / domain / diagnostics）不依赖任何高层 crate；
//! 3. IR / Model / Contract / Evidence 不依赖 API、Storage、Backend、Formal、Analysis；
//! 4. 不存在向上依赖，也不存在依赖环。
//!
//! `every_crate_declares_its_responsibility` 直接读 `Cargo.toml` 的 `description`，
//! 不涉及依赖事实，故不进入共享事实层。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use abe_core::architecture::{
    ArchitectureFacts, CrateFacts, CRATE_LAYERS, FORBIDDEN_IN_DOMAIN, WORKSPACE_CRATE_COUNT,
};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn facts() -> ArchitectureFacts {
    ArchitectureFacts::from_repo_root(&repo_root()).expect("architecture facts are readable")
}

/// 工作区 crate 名单（来自 `crates/*/Cargo.toml`）。
fn all_crates() -> Vec<String> {
    facts()
        .crates()
        .iter()
        .map(|c| c.crate_name.clone())
        .collect()
}

fn internal_dependencies(facts: &ArchitectureFacts, crate_name: &str) -> Vec<String> {
    facts
        .crate_facts(crate_name)
        .unwrap_or_else(|| panic!("crate `{crate_name}` 未出现在架构事实中"))
        .dependencies
        .clone()
}

#[test]
fn workspace_has_all_22_crates() {
    let crates = all_crates();
    assert_eq!(
        crates.len(),
        WORKSPACE_CRATE_COUNT,
        "ABE-ENG-001 §5 规定了 {WORKSPACE_CRATE_COUNT} 个 crate，实际：{crates:?}"
    );
}

#[test]
fn every_crate_is_registered_in_the_layer_table() {
    // 分层表与工作区必须一一对应：新增 crate 未登记分层时事实构造会直接失败，
    // 依赖方向规则不会静默失效。
    let facts = facts();
    let mut table: Vec<&str> = CRATE_LAYERS.iter().map(|(name, _)| *name).collect();
    let mut workspace: Vec<&str> = facts
        .crates()
        .iter()
        .map(|c| c.crate_name.as_str())
        .collect();
    table.sort_unstable();
    workspace.sort_unstable();
    assert_eq!(
        table, workspace,
        "分层表与工作区 crate 名单不一致（ABE-ENG-001 §5）"
    );
}

#[test]
fn domain_layer_does_not_depend_on_upper_layers() {
    let facts = facts();
    for name in ["abe-core", "abe-domain", "abe-diagnostics"] {
        for dep in internal_dependencies(&facts, name) {
            assert!(
                !FORBIDDEN_IN_DOMAIN.contains(&dep.as_str()),
                "{name} 不得依赖 {dep}（ABE-ENG-001 §5.1）"
            );
        }
    }
}

#[test]
fn ir_model_contract_evidence_do_not_depend_on_api_storage_or_backends() {
    let facts = facts();
    for name in ["abe-ir", "abe-model", "abe-contract", "abe-evidence"] {
        for dep in internal_dependencies(&facts, name) {
            assert!(
                !FORBIDDEN_IN_DOMAIN.contains(&dep.as_str()),
                "{name} 不得依赖 {dep}（ABE-ENG-001 §5.1：Domain/IR 不得依赖 API、Storage、具体 Backend）"
            );
        }
    }
}

#[test]
fn dependency_direction_never_points_upward() {
    // 依赖只能指向**同层或更低层**，绝不指向更高层。
    //
    // 说明：ABE-ENG-001 §5.1 把 `abe-ir / abe-model / abe-contract / abe-evidence`
    // 列为同一层（L2），因此**同层依赖是合法的**（例如 abe-model → abe-ir）。
    let facts = facts();
    let violations = facts.upward_dependencies();
    assert!(
        violations.is_empty(),
        "依赖方向违规（不得向上依赖）：{violations:?}"
    );

    // 反向抽查：确认层号不是恒定值，否则上面的断言会退化为恒真。
    let core = facts.crate_facts("abe-core").expect("abe-core exists");
    let cli = facts.crate_facts("abe-cli").expect("abe-cli exists");
    assert!(core.layer < cli.layer, "分层表必须保持偏序关系");
    assert!(
        cli.depends_on("abe-model"),
        "abe-cli 应依赖 abe-model；若事实变了，请同步更新本抽查"
    );
}

#[test]
fn no_cyclic_dependencies() {
    // 拓扑排序：无法排完即存在环
    let facts = facts();
    let mut graph: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for c in facts.crates() {
        graph.insert(c.crate_name.clone(), c.dependencies.clone());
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

#[test]
fn crate_facts_expose_canonical_form_for_derived_views() {
    // 事实层自检：依赖视图消费的正是 canonical_form / digest，
    // 因此它必须覆盖每个 crate 的分层与全部依赖边。
    let facts = facts();
    let canonical = facts.canonical_form();
    for CrateFacts {
        crate_name,
        layer,
        dependencies,
    } in facts.crates()
    {
        assert!(
            canonical.contains(&format!("{crate_name}\t{layer}\t")),
            "canonical_form 缺少 {crate_name} 的分层行"
        );
        for dep in dependencies {
            assert!(
                canonical.contains(dep.as_str()),
                "依赖 `{dep}` 未出现在事实规范形式中"
            );
        }
    }
    assert!(!facts.digest().as_str().is_empty());
    assert_eq!(
        facts.dependency_edges().len(),
        facts
            .crates()
            .iter()
            .map(|c| c.dependencies.len())
            .sum::<usize>(),
        "依赖边事实必须与逐 crate 依赖声明一致"
    );
}
