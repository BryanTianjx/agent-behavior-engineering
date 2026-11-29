//! 只读工作台 bundle 导出（ABE-VIS-02 / ABE-ADR-012 决策 9）。
//!
//! 数据流是单向的：`Canonical IR`（Rust）→ 只读 JSON bundle → 前端。
//! 本模块只读取 IR 并派生视图，**不提供任何写回 IR 的路径**，也不改变
//! Canonical IR 语义（ABE-ADR-001 决策 1、ABE-ADR-011 决策 1）。
//!
//! 前端**不得**自算判定（ABE-ADR-012 决策 7），因此：
//! - 模型比较（节点 / 边的新增、删除、改标签）在这里计算，前端只渲染；
//! - 诊断与验证结果来自 Rust 侧 `Validator`，前端只渲染 `status` 与条目；
//! - 覆盖率以 **IR 模型元素** 为分母（不是图形节点数），并显式声明口径。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use abe_core::Digest;
use abe_diagnostics::Diagnostic;
use abe_ir::CanonicalIrPackage;
use abe_model::{
    DiagramArtifact, DiagramTraceIndex, MermaidBackend, ViewKind,
};
use abe_schema::SchemaValidator;
use abe_validator::Validator;
use serde::{Deserialize, Serialize};

/// 只读 bundle 的契约版本（ABE-ADR-012 决策 9）。破坏性变更必须升版本。
pub const BUNDLE_SCHEMA_VERSION: &str = "abe-workspace-bundle/v0.1";

/// 覆盖率分母口径（与 ABE-VIS-001 Phase 4 一致：IR 模型元素，不是图形节点）。
const DENOMINATOR_BASIS: &str =
    "Canonical IR model elements (states, transitions, actions, actors, ...); not diagram nodes";
/// 覆盖率分子口径：视图节点引用到的 IR 元素（去重）。
const COUNTING_SCOPE: &str =
    "distinct ir_element_ref values carried by this view's nodes (projection coverage, not runtime test coverage)";

/// bundle 根对象。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceBundle {
    /// 契约版本；缺失该字段的 bundle 前端必须拒绝加载（不得静默降级）。
    pub bundle_schema_version: String,
    /// 生成器身份（版本来自 `abe` 二进制）。
    pub generator: BundleGenerator,
    /// 只读契约的机器可读复述。
    pub read_only: ReadOnlyContract,
    /// 多模型导航的数据面（每个模型一份）。
    pub models: Vec<WorkspaceModel>,
    /// 模型版本比较（由 Rust 侧计算，前端不得自算）。
    pub comparisons: Vec<ModelComparison>,
    /// 可选的 Runtime / Assurance 产物（`abe trace --json` / `abe assurance --json` 原样嵌入）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runtime_artifacts: Vec<EmbeddedArtifact>,
}

/// 生成器身份。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleGenerator {
    /// 生成器名称。
    pub name: String,
    /// `abe` 二进制版本。
    pub version: String,
}

/// 只读契约复述（ABE-ADR-011 决策 1 + ABE-VIS-001 §3.2 + ABE-ADR-012 决策 3）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadOnlyContract {
    /// 事实来源。
    pub authoritative_source: String,
    /// bundle 的角色。
    pub bundle_role: String,
    /// 是否存在写回 IR 的通道（恒为 `false`）。
    pub writes_back_to_ir: bool,
    /// 可被前端逐条显示的约束文本。
    pub statements: Vec<String>,
}

/// 单个模型的只读视图集合。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceModel {
    /// 模型标识（IR `package_id`）。
    pub model_id: String,
    /// 人可读标签（IR `project_id` 的本地部分）。
    pub label: String,
    /// 输入 IR 路径（相对 / 绝对按调用方传入原样记录）。
    pub source_path: String,
    /// IR Schema 版本。
    pub ir_schema_version: String,
    /// 行为语义版本（版本比较的主要依据）。
    pub behavior_version: String,
    /// IR 内容摘要（前端必须显示）。
    pub source_ir_digest: String,
    /// IR 模型元素普查（覆盖率分母来源）。
    pub ir_element_census: IrElementCensus,
    /// IR 派生视图（sequence / state / flowchart / activity / workflow）。
    pub views: Vec<WorkspaceView>,
    /// Rust 侧验证结果（前端只渲染）。
    pub validation: ModelValidation,
}

/// 单个视图：派生工件 + 追溯索引 + 覆盖口径。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceView {
    /// 视图种类。
    pub view: String,
    /// 既有 `DiagramArtifact`（字段不裁剪，含 `known_semantic_losses`）。
    pub artifact: DiagramArtifact,
    /// 节点级双向追溯索引（`node_id ⇄ ir_element_ref`）。
    pub trace_index: DiagramTraceIndex,
    /// 视图投影覆盖率（分母为 IR 模型元素）。
    pub projection_coverage: ProjectionCoverage,
}

/// 视图投影覆盖率。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectionCoverage {
    /// 被本视图节点引用到的 IR 元素数。
    pub covered_ir_elements: usize,
    /// IR 模型元素总数（分母）。
    pub model_element_total: usize,
    /// 基点（万分之一）表示的比率；分母为 0 时为 `None`。
    pub percent_basis_points: Option<u32>,
    /// 分母口径（强制声明）。
    pub denominator_basis: String,
    /// 分子口径（强制声明）。
    pub counting_scope: String,
}

/// IR 模型元素普查。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IrElementCensus {
    /// 需求。
    pub requirements: usize,
    /// 参与者。
    pub actors: usize,
    /// 目标。
    pub goals: usize,
    /// 任务。
    pub tasks: usize,
    /// 动作。
    pub actions: usize,
    /// 状态。
    pub states: usize,
    /// 状态转换。
    pub transitions: usize,
    /// 交互场景。
    pub interactions: usize,
    /// 工作流。
    pub workflows: usize,
    /// 约束。
    pub constraints: usize,
    /// 证据要求。
    pub evidence_requirements: usize,
    /// 资源。
    pub resources: usize,
    /// 消息。
    pub messages: usize,
    /// 追溯链接。
    pub trace_links: usize,
    /// 合计（覆盖率分母）。
    pub total: usize,
    /// 计数口径声明。
    pub basis: String,
}

impl IrElementCensus {
    /// 逐类元素数量（顺序固定，用于比较与渲染）。
    pub fn entries(&self) -> [(&'static str, usize); 14] {
        [
            ("requirements", self.requirements),
            ("actors", self.actors),
            ("goals", self.goals),
            ("tasks", self.tasks),
            ("actions", self.actions),
            ("states", self.states),
            ("transitions", self.transitions),
            ("interactions", self.interactions),
            ("workflows", self.workflows),
            ("constraints", self.constraints),
            ("evidence_requirements", self.evidence_requirements),
            ("resources", self.resources),
            ("messages", self.messages),
            ("trace_links", self.trace_links),
        ]
    }
}

/// Rust 侧模型验证结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelValidation {
    /// `PASS` / `FAIL`（由阻断级诊断数量决定，前端只渲染）。
    pub status: String,
    /// 阻断级诊断数。
    pub blocking_count: usize,
    /// 警告数。
    pub warning_count: usize,
    /// Schema 校验是否实际执行（未执行必须显式说明原因，不得默认「已通过」）。
    pub schema_validation: String,
    /// 结构化诊断（原样透传）。
    pub diagnostics: Vec<Diagnostic>,
}

/// 两个模型的比较结果（由 Rust 侧计算）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelComparison {
    /// 左侧模型。
    pub left_model_id: String,
    /// 右侧模型。
    pub right_model_id: String,
    /// 两侧是否同一个 IR 包（同 `package_id`，仅 `behavior_version` 不同）。
    /// 为 `true` 时这是一次**同一模型的版本比较**；为 `false` 时是跨模型比较。
    pub same_package: bool,
    /// 左侧行为版本。
    pub left_behavior_version: String,
    /// 右侧行为版本。
    pub right_behavior_version: String,
    /// 左侧 IR 摘要。
    pub left_ir_digest: String,
    /// 右侧 IR 摘要。
    pub right_ir_digest: String,
    /// IR 摘要是否变化。
    pub ir_digest_changed: bool,
    /// 元素普查差异。
    pub census: Vec<CensusDelta>,
    /// 逐视图差异。
    pub views: Vec<ViewDiff>,
}

/// 单类元素的普查差异。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CensusDelta {
    /// 元素种类。
    pub element_kind: String,
    /// 左侧数量。
    pub left: usize,
    /// 右侧数量。
    pub right: usize,
    /// 差值（右侧 − 左侧）。
    pub delta: i64,
}

/// 单视图差异。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewDiff {
    /// 视图种类。
    pub view: String,
    /// 新增节点（`node_id`）。
    pub nodes_added: Vec<String>,
    /// 删除节点（`node_id`）。
    pub nodes_removed: Vec<String>,
    /// 同 `node_id` 但标签变化的节点。
    pub nodes_relabeled: Vec<NodeLabelChange>,
    /// 新增边（`source -[relation]-> target`）。
    pub edges_added: Vec<String>,
    /// 删除边（`source -[relation]-> target`）。
    pub edges_removed: Vec<String>,
}

/// 节点标签变化。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeLabelChange {
    /// 节点标识。
    pub node_id: String,
    /// 左侧标签。
    pub left_label: String,
    /// 右侧标签。
    pub right_label: String,
}

/// 原样嵌入的 Runtime / Assurance 产物（不解析语义、不改写）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmbeddedArtifact {
    /// `runtime_trace` 或 `assurance`。
    pub kind: String,
    /// 来源路径。
    pub source_path: String,
    /// 文件字节摘要（可回溯核对）。
    pub sha256: String,
    /// 原样 JSON。
    pub payload: serde_json::Value,
}

/// bundle 构建请求。
#[derive(Debug, Default)]
pub struct BundleRequest {
    /// 一个或多个 Canonical IR 路径。
    pub models: Vec<PathBuf>,
    /// 可选 `abe trace --json` 产物路径。
    pub trace: Option<PathBuf>,
    /// 可选 `abe assurance --json` 产物路径。
    pub assurance: Option<PathBuf>,
}

impl BundleRequest {
    /// 构建只读 bundle。
    pub fn build(&self) -> Result<WorkspaceBundle, String> {
        if self.models.is_empty() {
            return Err(
                "at least one --model <canonical-ir.json> is required; the workspace has no \
                 other authoritative source"
                    .to_string(),
            );
        }

        let mut models = Vec::new();
        // 去重键是 `(package_id, behavior_version)`，不是 `package_id`：
        // 同一模型的 v1 / v2 共享 `package_id`，正是「模型版本比较」的输入。
        let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
        for path in &self.models {
            let model = build_model(path)?;
            let key = (model.model_id.clone(), model.behavior_version.clone());
            if !seen.insert(key) {
                return Err(format!(
                    "duplicate model `{}` version `{}`: each --model must be a distinct \
                     (package_id, behavior_version); pass another version to compare revisions",
                    model.model_id, model.behavior_version
                ));
            }
            models.push(model);
        }

        let mut comparisons = Vec::new();
        for left in 0..models.len() {
            for right in (left + 1)..models.len() {
                comparisons.push(compare_models(&models[left], &models[right]));
            }
        }

        let mut runtime_artifacts = Vec::new();
        if let Some(path) = &self.trace {
            runtime_artifacts.push(embed_artifact("runtime_trace", path)?);
        }
        if let Some(path) = &self.assurance {
            runtime_artifacts.push(embed_artifact("assurance", path)?);
        }

        Ok(WorkspaceBundle {
            bundle_schema_version: BUNDLE_SCHEMA_VERSION.to_string(),
            generator: BundleGenerator {
                name: "abe workspace bundle".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
            },
            read_only: ReadOnlyContract {
                authoritative_source: "Canonical IR".to_string(),
                bundle_role: "read-only derived projection".to_string(),
                writes_back_to_ir: false,
                statements: vec![
                    "Canonical IR is the only authoritative behaviour source (ABE-ADR-001 decision 1)."
                        .to_string(),
                    "Visualizations and this bundle are derived views, never the source of truth \
                     (ABE-ADR-011 decision 1; ABE-VIS-001 §3.2)."
                        .to_string(),
                    "This workspace has no write-back channel to Canonical IR; the data flow is \
                     IR -> read-only bundle -> UI (ABE-ADR-012 decision 3)."
                        .to_string(),
                    "Validation, coverage and conformance values are computed by Rust and rendered \
                     verbatim; the UI does not re-derive them (ABE-ADR-012 decision 7)."
                        .to_string(),
                ],
            },
            models,
            comparisons,
            runtime_artifacts,
        })
    }
}

fn build_model(path: &Path) -> Result<WorkspaceModel, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read model `{}`: {e}", path.display()))?;
    let ir = CanonicalIrPackage::from_json(&raw)
        .map_err(|e| format!("`{}` is not a Canonical IR package: {e}", path.display()))?;

    let backend = MermaidBackend::new();
    let mut views = Vec::new();
    for view in ViewKind::all() {
        if !view.is_ir_derived() {
            continue;
        }
        let artifact = backend
            .render_diagram(&ir, view)
            .map_err(|diagnostics| {
                format!(
                    "cannot render `{}` for `{}`: {} diagnostic(s)",
                    view.as_str(),
                    path.display(),
                    diagnostics.len()
                )
            })?;
        let trace_index = DiagramTraceIndex::build(&artifact.nodes);
        let projection_coverage = projection_coverage(&artifact, &census(&ir));
        views.push(WorkspaceView {
            view: view.as_str().to_string(),
            artifact,
            trace_index,
            projection_coverage,
        });
    }

    let census = census(&ir);
    Ok(WorkspaceModel {
        model_id: ir.package_id.as_str().to_string(),
        label: ir.project_id.local_part().to_string(),
        source_path: path.display().to_string(),
        ir_schema_version: ir.schema_version.to_string(),
        behavior_version: ir.behavior_version.to_string(),
        source_ir_digest: ir.digest().as_str().to_string(),
        ir_element_census: census,
        views,
        validation: validate_model(&ir, &raw),
    })
}

/// IR 模型元素普查。分母口径是 IR 元素，不是图形节点（Phase 4 已确立的口径）。
fn census(ir: &CanonicalIrPackage) -> IrElementCensus {
    let mut out = IrElementCensus {
        requirements: ir.requirements.len(),
        actors: ir.actors.len(),
        goals: ir.goals.len(),
        tasks: ir.tasks.len(),
        actions: ir.actions.len(),
        states: ir.states.len(),
        transitions: ir.transitions.len(),
        interactions: ir.interactions.len(),
        workflows: ir.workflows.len(),
        constraints: ir.constraints.len(),
        evidence_requirements: ir.evidence_requirements.len(),
        resources: ir.resources.len(),
        messages: ir.messages.len(),
        trace_links: ir.trace_links.len(),
        total: 0,
        basis: "Canonical IR model elements (counted from the IR document, not from diagram \
                nodes)"
            .to_string(),
    };
    out.total = out.entries().iter().map(|(_, count)| count).sum();
    out
}

fn projection_coverage(artifact: &DiagramArtifact, census: &IrElementCensus) -> ProjectionCoverage {
    let covered: BTreeSet<&str> = artifact
        .nodes
        .iter()
        .filter_map(|node| node.ir_element_ref.as_ref().map(|element| element.as_str()))
        .collect();
    ProjectionCoverage {
        covered_ir_elements: covered.len(),
        model_element_total: census.total,
        percent_basis_points: if census.total == 0 {
            None
        } else {
            u32::try_from(covered.len().saturating_mul(10_000) / census.total).ok()
        },
        denominator_basis: DENOMINATOR_BASIS.to_string(),
        counting_scope: COUNTING_SCOPE.to_string(),
    }
}

fn validate_model(ir: &CanonicalIrPackage, raw: &str) -> ModelValidation {
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    let schema_path = Path::new("schemas/canonical-ir/v0.1/canonical-ir.schema.json");
    let schema_validation = if schema_path.exists() {
        match std::fs::read_to_string(schema_path) {
            Ok(schema_raw) => match serde_json::from_str::<serde_json::Value>(&schema_raw) {
                Ok(schema) => match serde_json::from_str::<serde_json::Value>(raw) {
                    Ok(instance) => {
                        let validator = SchemaValidator::new("canonical-ir/v0.1", schema);
                        diagnostics.extend(validator.validate(&instance).diagnostics);
                        "applied".to_string()
                    }
                    Err(e) => format!("skipped: input is not valid JSON ({e})"),
                },
                Err(e) => format!("skipped: schema is not valid JSON ({e})"),
            },
            Err(e) => format!("skipped: schema is unreadable ({e})"),
        }
    } else {
        "skipped: schemas/canonical-ir/v0.1/canonical-ir.schema.json not found (run from the \
         repository root)"
            .to_string()
    };

    diagnostics.extend(Validator::builtin().validate(ir).diagnostics());

    let blocking_count = diagnostics.iter().filter(|d| d.is_blocking()).count();
    let warning_count = diagnostics
        .iter()
        .filter(|d| d.severity == abe_core::Severity::Warning)
        .count();
    ModelValidation {
        status: if blocking_count == 0 { "PASS" } else { "FAIL" }.to_string(),
        blocking_count,
        warning_count,
        schema_validation,
        diagnostics,
    }
}

fn compare_models(left: &WorkspaceModel, right: &WorkspaceModel) -> ModelComparison {
    let mut census = Vec::new();
    let right_entries: BTreeMap<&str, usize> = right.ir_element_census.entries().into_iter().collect();
    for (kind, left_count) in left.ir_element_census.entries() {
        let right_count = right_entries.get(kind).copied().unwrap_or(0);
        if left_count != right_count {
            census.push(CensusDelta {
                element_kind: kind.to_string(),
                left: left_count,
                right: right_count,
                delta: i64::try_from(right_count).unwrap_or(i64::MAX)
                    - i64::try_from(left_count).unwrap_or(i64::MAX),
            });
        }
    }

    let mut views = Vec::new();
    for left_view in &left.views {
        let Some(right_view) = right
            .views
            .iter()
            .find(|candidate| candidate.view == left_view.view)
        else {
            continue;
        };
        views.push(diff_view(left_view, right_view));
    }

    ModelComparison {
        left_model_id: left.model_id.clone(),
        right_model_id: right.model_id.clone(),
        same_package: left.model_id == right.model_id,
        left_behavior_version: left.behavior_version.clone(),
        right_behavior_version: right.behavior_version.clone(),
        left_ir_digest: left.source_ir_digest.clone(),
        right_ir_digest: right.source_ir_digest.clone(),
        ir_digest_changed: left.source_ir_digest != right.source_ir_digest,
        census,
        views,
    }
}

fn diff_view(left: &WorkspaceView, right: &WorkspaceView) -> ViewDiff {
    let left_nodes: BTreeMap<&str, &str> = left
        .artifact
        .nodes
        .iter()
        .map(|node| (node.node_id.as_str(), node.label.as_str()))
        .collect();
    let right_nodes: BTreeMap<&str, &str> = right
        .artifact
        .nodes
        .iter()
        .map(|node| (node.node_id.as_str(), node.label.as_str()))
        .collect();

    let nodes_added = right_nodes
        .keys()
        .filter(|id| !left_nodes.contains_key(**id))
        .map(|id| (*id).to_string())
        .collect();
    let nodes_removed = left_nodes
        .keys()
        .filter(|id| !right_nodes.contains_key(**id))
        .map(|id| (*id).to_string())
        .collect();
    let mut nodes_relabeled = Vec::new();
    for (node_id, left_label) in &left_nodes {
        if let Some(right_label) = right_nodes.get(node_id) {
            if left_label != right_label {
                nodes_relabeled.push(NodeLabelChange {
                    node_id: (*node_id).to_string(),
                    left_label: (*left_label).to_string(),
                    right_label: (*right_label).to_string(),
                });
            }
        }
    }

    let left_edges: BTreeSet<String> = left.artifact.edges.iter().map(edge_key).collect();
    let right_edges: BTreeSet<String> = right.artifact.edges.iter().map(edge_key).collect();
    let edges_added = right_edges.difference(&left_edges).cloned().collect();
    let edges_removed = left_edges.difference(&right_edges).cloned().collect();

    ViewDiff {
        view: left.view.clone(),
        nodes_added,
        nodes_removed,
        nodes_relabeled,
        edges_added,
        edges_removed,
    }
}

fn edge_key(edge: &abe_model::DiagramEdge) -> String {
    format!(
        "{} -[{}]-> {}",
        edge.source,
        edge.relation.as_str(),
        edge.target
    )
}

fn embed_artifact(kind: &str, path: &Path) -> Result<EmbeddedArtifact, String> {
    let bytes = std::fs::read(path)
        .map_err(|e| format!("cannot read {kind} artifact `{}`: {e}", path.display()))?;
    let payload: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|e| format!("{kind} artifact `{}` is not valid JSON: {e}", path.display()))?;
    Ok(EmbeddedArtifact {
        kind: kind.to_string(),
        source_path: path.display().to_string(),
        sha256: Digest::of_bytes(&bytes).as_str().to_string(),
        payload,
    })
}

/// 生成 demo / CI 用的只读 bundle 的稳定 JSON 文本（pretty，键顺序由结构决定）。
pub fn render_bundle(bundle: &WorkspaceBundle) -> Result<String, String> {
    serde_json::to_string_pretty(bundle).map_err(|e| format!("cannot serialize bundle: {e}"))
}
