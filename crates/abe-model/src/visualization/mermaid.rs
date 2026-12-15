//! Mermaid visualization backend.
//!
//! Mermaid is a **lightweight derived view**, not a source of truth: ABE's authoritative
//! behavior semantics always live in the Canonical IR, and native formats (MSC / SDL / BPMN)
//! are produced by their own `ModelBackend`.
//!
//! Mermaid's expressiveness is limited (it does not support full MSC constructs, SDL process
//! semantics, BPMN compensation, etc.), so this backend **must** declare these losses in
//! `known_semantic_losses`, and render results **must not** be treated as model evidence of
//! successful verification (ABE-ADR-011).
//!
//! Views overview (ABE-VIS-001 §9 Phase 1):
//!
//! | View | Source | Nodes |
//! | --- | --- | --- |
//! | `sequence` | Canonical IR `actors` / `messages` | actors |
//! | `state` | Canonical IR `states` / `transitions` | states |
//! | `flowchart` | Canonical IR states + actions | states, actions |
//! | `activity` | Canonical IR `actions` + declaration order | actions |
//! | `workflow` | Canonical IR `workflows` + `actions` | workflows, actions |
//! | `architecture` | `abe_core::architecture` facts | crates (grouped by layer) |
//! | `dependency` | `abe_core::architecture` facts | crates (flat dependency graph) |
//!
//! Every node carries a stable `node_id`; IR-derived nodes also carry `ir_element_ref`, which
//! can be resolved via `CanonicalIrPackage::contains_element` (the IR is the arbiter, the
//! view is the defendant).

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

/// Mermaid backend identifier.
const BACKEND_ID: &str = "mermaid";

/// Diagnostic code: the view requires external facts (architecture / dependency views) but was given only the IR (or vice versa).
const DIAG_VIEW_REQUIRES_FACTS: u16 = 22;
/// Diagnostic code: a non-IR-derived view cannot be converted to `ModelArtifact` (missing source IR digest).
const DIAG_NO_IR_DIGEST: u16 = 23;

/// View-specific semantic loss declarations (merged with backend-level losses and written into the artifact).
fn view_semantic_losses(view: ViewKind) -> &'static [&'static str] {
    match view {
        ViewKind::Sequence => &[
            "message order is rendered per the IR `messages` declaration order; the IR declares no total order across interactions, so render order is not a semantic criterion",
        ],
        ViewKind::State => &[
            "initial / terminal markers `[*]` are derived from the state kind, not independent IR elements",
            "states without a declared transition appear only as isolated nodes; the view does not infer implicit transitions",
        ],
        ViewKind::Flowchart => {
            &["states and actions are drawn on the same plane; the view does not express call semantics beyond \"which transition triggered an action\""]
        }
        ViewKind::Activity => &[
            "action ordering is derived from `workflows[].action_refs` (preferred) or the declaration order of `transitions[].action_refs`",
            "the IR does not explicitly express control flow between actions; the derived order is a view assumption, not IR semantics",
            "preconditions and effects are shown only as label text and are not evaluated",
        ],
        ViewKind::Workflow => &[
            "workflow containment is rendered as a subgraph visual container, not as explicit arrows",
            "when an action belongs to multiple workflows it is shown only in the first subgraph (Mermaid does not support multiple membership)",
            "action order within a workflow follows the `action_refs` declaration order, which does not represent runtime concurrency constraints",
        ],
        ViewKind::Architecture => &[
            "layers and dependencies come from engineering facts (`crates/*/Cargo.toml`), not IR semantics, and do not express runtime dependencies",
            "the fact scope includes internal path dependencies from `[dev-dependencies]`, without distinguishing dependency kinds",
            "external (non-workspace) dependencies are not in the diagram",
        ],
        ViewKind::Dependency => &[
            "only workspace-internal path dependency edges are projected; external dependencies and dependency kinds (normal / dev / build) are not in the diagram",
            "the view does not judge whether a dependency is legal - legality is judged by `crates/abe-core/tests/architecture.rs`",
        ],
    }
}

/// Mermaid render direction for a view.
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

/// Primitive set: nodes, relations, and notes that must be explained in the view.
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

    /// Write only when the attribute is missing (keeps the first membership when an action belongs to multiple workflows).
    fn annotate_once(&mut self, node_id: &str, key: &str, value: impl Into<String>) {
        if let Some(node) = self.nodes.iter_mut().find(|n| n.node_id == node_id) {
            node.attributes
                .entry(key.to_string())
                .or_insert_with(|| value.into());
        }
    }

    /// Deduplicate nodes and normalize edge ids (stable and unique).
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

/// Mermaid visualization backend.
#[derive(Clone, Debug, Default)]
pub struct MermaidBackend;

impl MermaidBackend {
    /// Construct the backend.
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

    /// Render an IR-derived view, returning a derived-view artifact with node-level traceability.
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
            Some(format!("{}@{}", ir.package_id, ir.behavior_version)),
        )
    }

    /// Render an architecture / dependency view: the source is the machine-readable facts of `abe_core::architecture`.
    pub fn render_architecture_diagram(
        &self,
        facts: &ArchitectureFacts,
        view: ViewKind,
    ) -> Result<DiagramArtifact, Vec<Diagnostic>> {
        if !matches!(view, ViewKind::Architecture | ViewKind::Dependency) {
            return Err(vec![Diagnostic::error(
                DiagnosticCode::new(DiagnosticCategory::Mapping, DIAG_VIEW_REQUIRES_FACTS),
                format!(
                    "`{}` is an IR-derived view and cannot be rendered from engineering facts",
                    view.as_str()
                ),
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
            None,
        )
    }

    /// Assemble the artifact: derived-view declaration, node model, and source digests written in one go.
    #[allow(clippy::too_many_arguments)]
    /// The arguments are the artifact's orthogonal parts (view, nodes/edges, content,
    /// digests, id, origin); they are kept explicit rather than hidden in a struct.
    fn assemble(
        &self,
        view: ViewKind,
        parts: DiagramParts,
        content: String,
        source_ir_digest: Option<Digest>,
        source_facts_digest: Option<Digest>,
        diagram_id: String,
        origin_model: Option<String>,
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
            is_native_artifact: false,
            schema_version: crate::visualization::diagram::DIAGRAM_ARTIFACT_SCHEMA_VERSION
                .to_string(),
            format: "mermaid".to_string(),
            origin_model,
            read_only: true,
            known_semantic_losses: losses,
        })
    }

    /// Build the primitives for a view.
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
                    "`{}` view requires crate architecture facts and cannot be rendered from the Canonical IR alone",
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
// primitive construction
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
        action
            .capability_requirements
            .iter()
            .map(|c| c.as_str())
            .collect::<Vec<_>>()
            .join(","),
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

/// Action declaration order: prefer `workflows[].action_refs`, otherwise fall back to `transitions[].action_refs`.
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
// Mermaid text rendering
// ---------------------------------------------------------------------------

/// Mermaid identifiers allow only `[A-Za-z0-9_]` and must not start with a digit.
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

/// Assign unique ids for the preferred Mermaid identifiers (IR element local id).
///
/// Rules:
/// 1. prefer the local id (e.g. `CREATED`) to keep existing views readable;
/// 2. on conflict within a view, fall back to `<sanitized node_id>_<digest prefix>`, still
///    deterministic;
/// 3. the result depends only on the node set, not on render order or coordinates.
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

    // Workflow view: group actions into subgraphs by `workflow_ref` (only the first membership is kept for multiple memberships).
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
        // In the workflow view, containment is expressed by subgraph membership (see the view
        // semantic loss declaration); arrows are not drawn again, avoiding the ambiguous
        // "subgraph → its inner node" line.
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
