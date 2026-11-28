//! Mermaid 可视化后端。
//!
//! Mermaid 是**轻量级派生视图**，不是事实来源：ABE 的权威行为语义始终是
//! Canonical IR，原生格式（MSC / SDL / BPMN）由各自的 `ModelBackend` 产出。
//!
//! Mermaid 的表达能力有限（不支持完整 MSC 构造、SDL 过程语义、BPMN 补偿等），
//! 因此本后端**必须**在 `known_semantic_losses` 中声明这些损失，
//! 渲染结果**不得**被当作通过验证的模型证据（ABE-ADR-011）。
//!
//! 视图一览（ABE-VIS-001 §9 Phase 1）：
//!
//! | 视图 | 来源 | 节点 |
//! | --- | --- | --- |
//! | `sequence` | Canonical IR `actors` / `messages` | 参与者 |
//! | `state` | Canonical IR `states` / `transitions` | 状态 |
//! | `flowchart` | Canonical IR 状态 + 动作 | 状态、动作 |
//! | `activity` | Canonical IR `actions` + 声明顺序 | 动作 |
//! | `workflow` | Canonical IR `workflows` + `actions` | 工作流、动作 |
//! | `architecture` | `abe_core::architecture` 事实 | crate（按层分组） |
//! | `dependency` | `abe_core::architecture` 事实 | crate（扁平依赖图） |
//!
//! 每个节点都带稳定 `node_id`；IR 派生节点还带 `ir_element_ref`，
//! 可用 `CanonicalIrPackage::contains_element` 解析（IR 是判据，视图是被告）。

use std::collections::{BTreeMap, BTreeSet};

use abe_core::{ArchitectureFacts, Digest, StableId};
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_domain::{ActorKind, BehaviorAction, BehaviorState, StateKind};
use abe_ir::{BehaviorTransition, CanonicalIrPackage, ElementRef, ElementRefKind};

use crate::artifact::{ModelArtifact, ModelArtifactKind};
use crate::visualization::dependency;
use crate::visualization::diagram::{
    DiagramArtifact, DiagramEdge, DiagramEdgeRelation, DiagramNode, DiagramNodeType,
};
use crate::visualization::{ViewKind, VisualizationBackend, VisualizationDescriptor};

/// Mermaid 后端标识。
const BACKEND_ID: &str = "mermaid";

/// 诊断码：视图需要外部事实（架构 / 依赖视图），却只拿到 IR（或反之）。
const DIAG_VIEW_REQUIRES_FACTS: u16 = 22;
/// 诊断码：非 IR 派生视图无法转换为 `ModelArtifact`（缺少来源 IR 摘要）。
const DIAG_NO_IR_DIGEST: u16 = 23;

/// 视图专属的语义损失声明（与后端级损失合并后写入产物）。
fn view_semantic_losses(view: ViewKind) -> &'static [&'static str] {
    match view {
        ViewKind::Sequence => &[
            "消息顺序按 IR `messages` 声明顺序渲染；IR 未声明跨交互的全序，渲染顺序不构成语义判据",
        ],
        ViewKind::State => &[
            "初始 / 终止标记 `[*]` 由状态 kind 派生，不是独立 IR 元素",
            "未声明转换的状态只以孤立节点呈现，视图不推断隐含转换",
        ],
        ViewKind::Flowchart => {
            &["状态与动作画在同一平面，视图不表达「动作由哪个转换触发」之外的调用语义"]
        }
        ViewKind::Activity => &[
            "动作先后关系由 `workflows[].action_refs`（优先）或 `transitions[].action_refs` 的声明顺序推导",
            "IR 未显式表达动作间控制流；推导出的顺序是视图假设，不是 IR 语义",
            "前置条件与效果只作为标签文本呈现，不求值",
        ],
        ViewKind::Workflow => &[
            "工作流包含关系渲染为 subgraph 视觉容器，不作为显式箭头",
            "同一动作属于多个工作流时只在首个 subgraph 中呈现（Mermaid 不支持节点多重归属）",
            "工作流内动作顺序取 `action_refs` 声明顺序，不代表运行期并发约束",
        ],
        ViewKind::Architecture => &[
            "分层与依赖来自工程事实（`crates/*/Cargo.toml`），不是 IR 语义，也不表达运行时依赖",
            "事实口径包含 `[dev-dependencies]` 的内部 path 依赖，未区分依赖种类",
            "外部（非工作区）依赖不在图中",
        ],
        ViewKind::Dependency => &[
            "只投影工作区内部 path 依赖边；外部依赖与依赖种类（normal / dev / build）不在图中",
            "视图不判定依赖是否合法——合法性由 `crates/abe-core/tests/architecture.rs` 判定",
        ],
    }
}

/// 视图的 Mermaid 渲染方向。
fn view_direction(view: ViewKind) -> &'static str {
    match view {
        ViewKind::Flowchart => "TD",
        ViewKind::Activity => "LR",
        ViewKind::Workflow => "TD",
        ViewKind::Dependency => "LR",
        ViewKind::Architecture => "TB",
        ViewKind::Sequence | ViewKind::State => "TD",
    }
}

/// 图元集合：节点、关系与需要在视图里说明的注释。
struct DiagramParts {
    nodes: Vec<DiagramNode>,
    edges: Vec<DiagramEdge>,
    notes: Vec<String>,
}

impl DiagramParts {
    fn new() -> Self {
        Self {
            nodes: Vec::new(),
            edges: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// 按 `node_id` 追加属性（节点不存在时忽略）。
    fn annotate(&mut self, node_id: &str, key: &str, value: impl Into<String>) {
        if let Some(node) = self.nodes.iter_mut().find(|n| n.node_id == node_id) {
            node.attributes.insert(key.to_string(), value.into());
        }
    }

    /// 仅在属性缺失时写入（同一动作属于多个工作流时保留首个归属）。
    fn annotate_once(&mut self, node_id: &str, key: &str, value: impl Into<String>) {
        if let Some(node) = self.nodes.iter_mut().find(|n| n.node_id == node_id) {
            node.attributes
                .entry(key.to_string())
                .or_insert_with(|| value.into());
        }
    }

    /// 去重节点、规范化边 id（稳定且唯一）。
    fn finalize(mut self) -> Self {
        let mut seen_nodes: BTreeSet<String> = BTreeSet::new();
        self.nodes.retain(|n| seen_nodes.insert(n.node_id.clone()));

        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for edge in &mut self.edges {
            let base = format!(
                "{}->{}#{}",
                edge.source,
                edge.target,
                edge.relation.as_str()
            );
            let count = counts.entry(base.clone()).or_insert(0);
            *count += 1;
            edge.edge_id = if *count == 1 {
                base
            } else {
                format!("{base}#{count}")
            };
        }
        self
    }
}

/// Mermaid 可视化后端。
#[derive(Clone, Debug, Default)]
pub struct MermaidBackend;

impl MermaidBackend {
    /// 构造后端。
    pub fn new() -> Self {
        Self
    }

    fn descriptor_inner(&self) -> VisualizationDescriptor {
        VisualizationDescriptor {
            visualization_id: BACKEND_ID.to_string(),
            visualization_version: env!("CARGO_PKG_VERSION").to_string(),
            supported_views: vec![
                ViewKind::Sequence,
                ViewKind::State,
                ViewKind::Flowchart,
                ViewKind::Activity,
                ViewKind::Workflow,
                ViewKind::Architecture,
                ViewKind::Dependency,
            ],
            supported_ir_features: abe_core::FeatureSet::from_iter_str([
                "states",
                "transitions",
                "messages",
                "interactions",
                "workflows",
                "actions",
            ]),
            known_semantic_losses: vec![
                "MSC loop / alt / par / opt constructs are not representable".to_string(),
                "SDL process and signal semantics are not representable".to_string(),
                "BPMN compensation, timer events and message flows are not representable"
                    .to_string(),
                "guards are rendered as labels only and are not evaluated".to_string(),
                "Mermaid node ids are derived from IR identifiers; renderer layout carries no semantics"
                    .to_string(),
            ],
            file_extension: "mmd".to_string(),
            is_derived_view: true,
        }
    }

    /// 渲染 IR 派生视图，返回带节点级追溯的派生视图产物。
    pub fn render_diagram(
        &self,
        ir: &CanonicalIrPackage,
        view: ViewKind,
    ) -> Result<DiagramArtifact, Vec<Diagnostic>> {
        let parts = self.ir_parts(ir, view)?;
        let content = render_view(view, &parts);
        self.assemble(
            view,
            parts,
            content,
            Some(ir.digest()),
            None,
            format!("diagram:{BACKEND_ID}:{}:{}", view.as_str(), ir.project_id),
        )
    }

    /// 渲染架构 / 依赖视图：来源是 `abe_core::architecture` 的机器可读事实。
    pub fn render_architecture_diagram(
        &self,
        facts: &ArchitectureFacts,
        view: ViewKind,
    ) -> Result<DiagramArtifact, Vec<Diagnostic>> {
        if !matches!(view, ViewKind::Architecture | ViewKind::Dependency) {
            return Err(vec![Diagnostic::error(
                DiagnosticCode::new(DiagnosticCategory::Mapping, DIAG_VIEW_REQUIRES_FACTS),
                format!("`{}` 是 IR 派生视图，不能用架构事实渲染", view.as_str()),
            )
            .remediation("use render_diagram with a canonical IR package for this view")
            .build()]);
        }

        let parts = DiagramParts {
            nodes: dependency::dependency_nodes(facts),
            edges: dependency::dependency_edges(facts),
            notes: Vec::new(),
        }
        .finalize();
        let content = render_view(view, &parts);
        self.assemble(
            view,
            parts,
            content,
            None,
            Some(facts.digest()),
            format!("diagram:{BACKEND_ID}:{}:workspace", view.as_str()),
        )
    }

    /// 组装产物：派生视图声明、节点模型、来源摘要一次写齐。
    fn assemble(
        &self,
        view: ViewKind,
        parts: DiagramParts,
        content: String,
        source_ir_digest: Option<Digest>,
        source_facts_digest: Option<Digest>,
        diagram_id: String,
    ) -> Result<DiagramArtifact, Vec<Diagnostic>> {
        let descriptor = self.descriptor_inner();
        let diagram_id = StableId::new(diagram_id).map_err(|e| {
            vec![Diagnostic::error(
                DiagnosticCode::new(DiagnosticCategory::Mapping, 21),
                format!("invalid diagram id: {e}"),
            )
            .build()]
        })?;

        let mut losses = descriptor.known_semantic_losses.clone();
        for loss in view_semantic_losses(view) {
            if !losses.iter().any(|existing| existing == loss) {
                losses.push((*loss).to_string());
            }
        }

        Ok(DiagramArtifact {
            diagram_id,
            view,
            backend_id: descriptor.visualization_id,
            backend_version: descriptor.visualization_version,
            nodes: parts.nodes,
            edges: parts.edges,
            content_digest: Digest::of_str(&content),
            content,
            source_ir_digest,
            source_facts_digest,
            is_derived_view: true,
            known_semantic_losses: losses,
        })
    }

    /// 按视图构造图元。
    fn ir_parts(
        &self,
        ir: &CanonicalIrPackage,
        view: ViewKind,
    ) -> Result<DiagramParts, Vec<Diagnostic>> {
        match view {
            ViewKind::Sequence => Ok(sequence_parts(ir)),
            ViewKind::State => Ok(state_parts(ir)),
            ViewKind::Flowchart => Ok(flowchart_parts(ir)),
            ViewKind::Activity => Ok(activity_parts(ir)),
            ViewKind::Workflow => Ok(workflow_parts(ir)),
            ViewKind::Architecture | ViewKind::Dependency => Err(vec![Diagnostic::error(
                DiagnosticCode::new(DiagnosticCategory::Mapping, DIAG_VIEW_REQUIRES_FACTS),
                format!(
                    "`{}` 视图需要 crate 架构事实，不能只从 Canonical IR 渲染",
                    view.as_str()
                ),
            )
            .remediation(
                "pass `abe_core::architecture::ArchitectureFacts` to render_architecture_diagram",
            )
            .build()]),
        }
    }
}

impl VisualizationBackend for MermaidBackend {
    fn descriptor(&self) -> VisualizationDescriptor {
        self.descriptor_inner()
    }

    fn render(
        &self,
        ir: &CanonicalIrPackage,
        view: ViewKind,
    ) -> Result<ModelArtifact, Vec<Diagnostic>> {
        let descriptor = self.descriptor_inner();
        if !descriptor.supported_views.contains(&view) {
            return Err(vec![Diagnostic::error(
                DiagnosticCode::new(DiagnosticCategory::Mapping, 20),
                format!(
                    "the mermaid backend does not support the `{}` view",
                    view.as_str()
                ),
            )
            .remediation("use a backend that declares support for this view")
            .build()]);
        }

        let diagram = self.render_diagram(ir, view)?;
        diagram
            .to_model_artifact(ModelArtifactKind::Mermaid)
            .ok_or_else(|| {
                vec![Diagnostic::error(
                    DiagnosticCode::new(DiagnosticCategory::Mapping, DIAG_NO_IR_DIGEST),
                    format!(
                        "`{}` view has no source IR digest and cannot become a model artifact",
                        view.as_str()
                    ),
                )
                .remediation("render architecture views with render_architecture_diagram")
                .build()]
            })
    }
}

// ---------------------------------------------------------------------------
// 图元构造
// ---------------------------------------------------------------------------

fn state_kind_name(kind: &StateKind) -> &'static str {
    match kind {
        StateKind::Initial => "initial",
        StateKind::Normal => "normal",
        StateKind::Waiting => "waiting",
        StateKind::TerminalSuccess => "terminal_success",
        StateKind::TerminalFailure => "terminal_failure",
        StateKind::TerminalCancelled => "terminal_cancelled",
    }
}

fn actor_kind_name(kind: &ActorKind) -> &'static str {
    match kind {
        ActorKind::User => "user",
        ActorKind::Agent => "agent",
        ActorKind::Tool => "tool",
        ActorKind::ExternalSystem => "external_system",
        ActorKind::Human => "human",
    }
}

fn state_node(state: &BehaviorState) -> DiagramNode {
    DiagramNode::for_ir_element(
        DiagramNodeType::State,
        ElementRef::new(ElementRefKind::State, &state.state_id),
        state.name.clone(),
    )
    .with_attribute("state_kind", state_kind_name(&state.kind))
    .with_attribute("terminal", state.kind.is_terminal().to_string())
}

fn action_node(action: &BehaviorAction) -> DiagramNode {
    DiagramNode::for_ir_element(
        DiagramNodeType::Action,
        ElementRef::new(ElementRefKind::Action, &action.action_id),
        action.name.clone(),
    )
    .with_attribute("actor_ref", action.actor_ref.as_str())
    .with_attribute("risk_class", action.risk_class.as_str())
    .with_attribute("retry_class", action.retry_class.as_str())
    .with_attribute(
        "capability_requirements",
        action.capability_requirements.join(","),
    )
    .with_attribute("preconditions", action.preconditions.join("; "))
    .with_attribute("effects", action.effects.join("; "))
}

fn transition_label(transition: &BehaviorTransition) -> String {
    match &transition.guard {
        Some(guard) => format!("{} [{}]", transition.trigger.name(), guard.as_str()),
        None => transition.trigger.name().to_string(),
    }
}

fn transition_edges(ir: &CanonicalIrPackage, parts: &mut DiagramParts) {
    let known: BTreeSet<&str> = ir.states.iter().map(|s| s.state_id.as_str()).collect();
    for transition in &ir.transitions {
        if !known.contains(transition.source_state.as_str())
            || !known.contains(transition.target_state.as_str())
        {
            parts.notes.push(format!(
                "transition {} references an undeclared state; edge omitted",
                transition.transition_id
            ));
            continue;
        }
        parts.edges.push(
            DiagramEdge::new(
                ElementRef::new(ElementRefKind::State, &transition.source_state).to_string(),
                ElementRef::new(ElementRefKind::State, &transition.target_state).to_string(),
                DiagramEdgeRelation::Transition,
            )
            .with_label(transition_label(transition))
            .with_ir_element_ref(ElementRef::new(
                ElementRefKind::Transition,
                &transition.transition_id,
            )),
        );
    }
}

fn sequence_parts(ir: &CanonicalIrPackage) -> DiagramParts {
    let mut parts = DiagramParts::new();
    for actor in &ir.actors {
        parts.nodes.push(
            DiagramNode::for_ir_element(
                DiagramNodeType::Actor,
                ElementRef::new(ElementRefKind::Actor, &actor.actor_id),
                actor.display_name.clone(),
            )
            .with_attribute("actor_kind", actor_kind_name(&actor.kind)),
        );
    }
    let known: BTreeSet<&str> = ir.actors.iter().map(|a| a.actor_id.as_str()).collect();
    for message in &ir.messages {
        if !known.contains(message.sender_ref.as_str())
            || !known.contains(message.receiver_ref.as_str())
        {
            parts.notes.push(format!(
                "message {} references an undeclared actor; edge omitted",
                message.message_id
            ));
            continue;
        }
        parts.edges.push(
            DiagramEdge::new(
                ElementRef::new(ElementRefKind::Actor, &message.sender_ref).to_string(),
                ElementRef::new(ElementRefKind::Actor, &message.receiver_ref).to_string(),
                DiagramEdgeRelation::Message,
            )
            .with_label(message.name.clone())
            .with_ir_element_ref(ElementRef::new(
                ElementRefKind::Message,
                &message.message_id,
            )),
        );
    }
    if parts.nodes.is_empty() {
        parts
            .notes
            .push("IR declares no actors; the sequence view is empty".to_string());
    }
    parts.finalize()
}

fn state_parts(ir: &CanonicalIrPackage) -> DiagramParts {
    let mut parts = DiagramParts::new();
    for state in &ir.states {
        parts.nodes.push(state_node(state));
    }
    transition_edges(ir, &mut parts);
    parts.finalize()
}

fn flowchart_parts(ir: &CanonicalIrPackage) -> DiagramParts {
    let mut parts = DiagramParts::new();
    for state in &ir.states {
        parts.nodes.push(state_node(state));
    }
    for action in &ir.actions {
        parts.nodes.push(action_node(action));
    }
    transition_edges(ir, &mut parts);
    parts.finalize()
}

/// 动作声明顺序：优先 `workflows[].action_refs`，否则退回 `transitions[].action_refs`。
fn action_sequences(ir: &CanonicalIrPackage) -> (Vec<Vec<ElementRef>>, &'static str) {
    if !ir.workflows.is_empty() {
        let sequences = ir
            .workflows
            .iter()
            .map(|w| {
                w.action_refs
                    .iter()
                    .map(|id| ElementRef::new(ElementRefKind::Action, id))
                    .collect::<Vec<_>>()
            })
            .collect();
        return (sequences, "workflows[].action_refs");
    }
    let sequences = ir
        .transitions
        .iter()
        .map(|t| t.action_refs.clone())
        .collect();
    (sequences, "transitions[].action_refs")
}

fn activity_parts(ir: &CanonicalIrPackage) -> DiagramParts {
    let mut parts = DiagramParts::new();
    for action in &ir.actions {
        parts.nodes.push(action_node(action));
    }
    let (sequences, source) = action_sequences(ir);
    for node in &mut parts.nodes {
        node.attributes
            .insert("ordering_source".to_string(), source.to_string());
    }

    let mut emitted: BTreeSet<(String, String)> = BTreeSet::new();
    for sequence in sequences {
        let resolved: Vec<ElementRef> = sequence
            .into_iter()
            .filter(|element| {
                let ok = element.kind() == Some(ElementRefKind::Action)
                    && ir.action(element.id()).is_some();
                if !ok {
                    parts.notes.push(format!(
                        "action reference `{element}` cannot be resolved; ordering edge omitted"
                    ));
                }
                ok
            })
            .collect();
        for pair in resolved.windows(2) {
            let (from, to) = (pair[0].to_string(), pair[1].to_string());
            if emitted.insert((from.clone(), to.clone())) {
                parts.edges.push(
                    DiagramEdge::new(from, to, DiagramEdgeRelation::Precedes).with_label("next"),
                );
            }
        }
    }
    if parts.edges.is_empty() {
        parts.notes.push(
            "no action ordering is declared in IR; the activity view shows unconnected actions"
                .to_string(),
        );
    }
    parts.finalize()
}

fn workflow_parts(ir: &CanonicalIrPackage) -> DiagramParts {
    let mut parts = DiagramParts::new();
    for action in &ir.actions {
        parts.nodes.push(action_node(action));
    }
    for workflow in &ir.workflows {
        let workflow_element = ElementRef::new(ElementRefKind::Workflow, &workflow.workflow_id);
        let workflow_node_id = workflow_element.to_string();
        parts.nodes.push(
            DiagramNode::for_ir_element(
                DiagramNodeType::Workflow,
                workflow_element,
                workflow.name.clone(),
            )
            .with_attribute("action_count", workflow.action_refs.len().to_string())
            .with_attribute("rendered_as", "subgraph"),
        );

        let mut previous: Option<String> = None;
        for action_ref in &workflow.action_refs {
            if ir.action(action_ref.as_str()).is_none() {
                parts.notes.push(format!(
                    "workflow {} references undeclared action `{action_ref}`",
                    workflow.workflow_id
                ));
                previous = None;
                continue;
            }
            let action_id = ElementRef::new(ElementRefKind::Action, action_ref).to_string();
            parts.annotate_once(&action_id, "workflow_ref", workflow_node_id.clone());
            parts.edges.push(DiagramEdge::new(
                workflow_node_id.clone(),
                action_id.clone(),
                DiagramEdgeRelation::Contains,
            ));
            if let Some(from) = previous.take() {
                parts.edges.push(
                    DiagramEdge::new(from, action_id.clone(), DiagramEdgeRelation::Precedes)
                        .with_label("next"),
                );
            }
            previous = Some(action_id);
        }
    }
    parts.finalize()
}

// ---------------------------------------------------------------------------
// Mermaid 文本渲染
// ---------------------------------------------------------------------------

/// Mermaid 标识只允许 `[A-Za-z0-9_]`，且不能以数字开头。
fn sanitize_mermaid_ident(raw: &str) -> String {
    let mut out: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if out.is_empty() {
        out.push_str("n_");
    }
    if out.as_bytes()[0].is_ascii_digit() {
        out.insert_str(0, "n_");
    }
    out
}

/// 为首选 Mermaid 标识（IR 元素本地 id）分配唯一标识。
///
/// 规则：
/// 1. 首选本地 id（例如 `CREATED`），保留既有视图的可读性；
/// 2. 同一视图内冲突时退回 `<node_id 规范化>_<摘要前缀>`，仍然确定性；
/// 3. 结果只依赖节点集合，不依赖渲染顺序或坐标。
fn mermaid_ids(nodes: &[DiagramNode]) -> BTreeMap<String, String> {
    let mut candidates: BTreeMap<String, usize> = BTreeMap::new();
    for node in nodes {
        *candidates.entry(preferred_ident(node)).or_insert(0) += 1;
    }

    let mut ids = BTreeMap::new();
    for node in nodes {
        let preferred = preferred_ident(node);
        let id = if candidates.get(&preferred).copied().unwrap_or(0) == 1 {
            preferred
        } else {
            let digest = Digest::of_str(&node.node_id);
            format!(
                "{}_{}",
                sanitize_mermaid_ident(&node.node_id),
                &digest.as_str()[..8]
            )
        };
        ids.insert(node.node_id.clone(), id);
    }
    ids
}

fn preferred_ident(node: &DiagramNode) -> String {
    let raw = match &node.ir_element_ref {
        Some(reference) => reference.id(),
        None => node.node_id.as_str(),
    };
    sanitize_mermaid_ident(raw)
}

fn escape_label(raw: &str) -> String {
    raw.chars()
        .map(|c| match c {
            '"' => '\'',
            '\n' | '\r' | '\t' => ' ',
            other => other,
        })
        .collect()
}

fn id_of<'a>(ids: &'a BTreeMap<String, String>, node_id: &str) -> Option<&'a str> {
    ids.get(node_id).map(|s| s.as_str())
}

fn render_view(view: ViewKind, parts: &DiagramParts) -> String {
    let ids = mermaid_ids(&parts.nodes);
    match view {
        ViewKind::Sequence => render_sequence(parts, &ids),
        ViewKind::State => render_state(parts, &ids),
        ViewKind::Architecture => render_architecture(parts, &ids),
        ViewKind::Flowchart | ViewKind::Activity | ViewKind::Workflow | ViewKind::Dependency => {
            render_flowchart(parts, &ids, view)
        }
    }
}

fn render_sequence(parts: &DiagramParts, ids: &BTreeMap<String, String>) -> String {
    let mut out = String::from("sequenceDiagram\n");
    for node in &parts.nodes {
        let id = id_of(ids, &node.node_id).unwrap_or("participant");
        out.push_str(&format!(
            "    participant {id} as {}\n",
            escape_label(&node.label)
        ));
    }
    for edge in &parts.edges {
        let (Some(source), Some(target)) = (id_of(ids, &edge.source), id_of(ids, &edge.target))
        else {
            continue;
        };
        let label = escape_label(edge.label.as_deref().unwrap_or_default());
        out.push_str(&format!("    {source}->>{target}: {label}\n"));
    }
    for note in &parts.notes {
        out.push_str(&format!("%% {note}\n"));
    }
    out
}

fn render_state(parts: &DiagramParts, ids: &BTreeMap<String, String>) -> String {
    let mut out = String::from("stateDiagram-v2\n");
    for node in &parts.nodes {
        let Some(id) = id_of(ids, &node.node_id) else {
            continue;
        };
        if node.label != id {
            out.push_str(&format!(
                "    state \"{}\" as {id}\n",
                escape_label(&node.label)
            ));
        }
        if node.attribute("state_kind") == Some("initial") {
            out.push_str(&format!("    [*] --> {id}\n"));
        }
        if node.attribute("terminal") == Some("true") {
            out.push_str(&format!("    {id} --> [*]\n"));
        }
    }
    for edge in &parts.edges {
        let (Some(source), Some(target)) = (id_of(ids, &edge.source), id_of(ids, &edge.target))
        else {
            continue;
        };
        let label = escape_label(edge.label.as_deref().unwrap_or_default());
        out.push_str(&format!("    {source} --> {target}: {label}\n"));
    }
    for note in &parts.notes {
        out.push_str(&format!("%% {note}\n"));
    }
    out
}

fn node_line(node: &DiagramNode, ids: &BTreeMap<String, String>) -> Option<String> {
    let id = id_of(ids, &node.node_id)?;
    let label = escape_label(&node.label);
    let line = match node.node_type {
        DiagramNodeType::State => format!("    {id}([\"{label}\"])\n"),
        DiagramNodeType::Action => format!("    {id}[[\"{label}\"]]\n"),
        _ => format!("    {id}[\"{label}\"]\n"),
    };
    Some(line)
}

fn edge_line(edge: &DiagramEdge, ids: &BTreeMap<String, String>) -> Option<String> {
    let source = id_of(ids, &edge.source)?;
    let target = id_of(ids, &edge.target)?;
    let arrow = match edge.relation {
        DiagramEdgeRelation::Contains => "-.->",
        DiagramEdgeRelation::Transition
        | DiagramEdgeRelation::Message
        | DiagramEdgeRelation::Precedes
        | DiagramEdgeRelation::DependsOn => "-->",
    };
    let label = match edge.label.as_deref() {
        Some(label) if !label.is_empty() => format!(": {}", escape_label(label)),
        _ => String::new(),
    };
    Some(format!("    {source} {arrow} {target}{label}\n"))
}

fn render_flowchart(
    parts: &DiagramParts,
    ids: &BTreeMap<String, String>,
    view: ViewKind,
) -> String {
    let mut out = format!("flowchart {}\n", view_direction(view));

    // 工作流视图：把动作按 `workflow_ref` 收进 subgraph（节点多重归属只保留首个）。
    let mut grouped: BTreeSet<String> = BTreeSet::new();
    if view == ViewKind::Workflow {
        for workflow in parts
            .nodes
            .iter()
            .filter(|n| n.node_type == DiagramNodeType::Workflow)
        {
            let Some(group_id) = id_of(ids, &workflow.node_id) else {
                continue;
            };
            out.push_str(&format!(
                "    subgraph {group_id}[\"{}\"]\n",
                escape_label(&workflow.label)
            ));
            let members: Vec<&DiagramNode> = parts
                .nodes
                .iter()
                .filter(|n| {
                    n.attribute("workflow_ref") == Some(workflow.node_id.as_str())
                        && !grouped.contains(&n.node_id)
                })
                .collect();
            for member in members {
                if let Some(line) = node_line(member, ids) {
                    out.push_str(&format!("    {line}"));
                    grouped.insert(member.node_id.clone());
                }
            }
            out.push_str("    end\n");
        }
    }

    for node in &parts.nodes {
        if node.node_type == DiagramNodeType::Workflow || grouped.contains(&node.node_id) {
            continue;
        }
        if let Some(line) = node_line(node, ids) {
            out.push_str(&line);
        }
    }
    for edge in &parts.edges {
        // 工作流视图的包含关系由 subgraph membership 表达（见视图语义损失声明），
        // 不再重复画箭头，避免出现「subgraph → 其内部节点」的歧义连线。
        if view == ViewKind::Workflow && edge.relation == DiagramEdgeRelation::Contains {
            continue;
        }
        if let Some(line) = edge_line(edge, ids) {
            out.push_str(&line);
        }
    }
    for note in &parts.notes {
        out.push_str(&format!("%% {note}\n"));
    }
    out
}

fn render_architecture(parts: &DiagramParts, ids: &BTreeMap<String, String>) -> String {
    let mut out = String::from("flowchart TB\n");
    let mut layers: BTreeMap<u8, Vec<&DiagramNode>> = BTreeMap::new();
    for node in &parts.nodes {
        let layer = node
            .attribute("layer")
            .and_then(|l| l.parse::<u8>().ok())
            .unwrap_or(u8::MAX);
        layers.entry(layer).or_default().push(node);
    }
    for (layer, nodes) in layers {
        out.push_str(&format!("    subgraph layer_{layer}[\"L{layer}\"]\n"));
        for node in nodes {
            if let Some(line) = node_line(node, ids) {
                out.push_str(&format!("    {line}"));
            }
        }
        out.push_str("    end\n");
    }
    for edge in &parts.edges {
        if let Some(line) = edge_line(edge, ids) {
            out.push_str(&line);
        }
    }
    out
}
