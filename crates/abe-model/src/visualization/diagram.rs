//! Unified graph node identity and node-level traceability (ABE-VIS-001 §6.1).
//!
//! Design points:
//! - **Stable identity**: node ids are generated from a Canonical IR element reference
//!   (`kind:id`), or from the crate name, and do **not** depend on Mermaid line numbers,
//!   render order, or graph coordinates. The same IR element gets the same `node_id` in
//!   different views - this is the verifiable meaning of "unified node identity".
//! - **Node-level traceability**: every node from the IR carries `ir_element_ref`, which
//!   can be resolved in the IR via [`CanonicalIrPackage::contains_element`] (the IR is the
//!   arbiter, the view is the defendant).
//! - **Derived views**: artifacts always carry `is_derived_view = true` and a non-empty
//!   `known_semantic_losses`; IR-derived views also carry `source_ir_digest`, and
//!   architecture views carry `source_facts_digest`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use abe_core::{Digest, StableId};
use abe_ir::{CanonicalIrPackage, ElementRef};

use crate::artifact::{ModelArtifact, ModelArtifactKind};

/// View transformation rule set version (written to [`ModelArtifact::rule_set_version`]).
///
/// This is the version of the **transformation rules**, not the render backend version; the
/// backend version is carried by `backend_version`. R1.0 rules align with Canonical IR 0.1.
pub const DIAGRAM_RULE_SET_VERSION: &str = "0.1.0";

/// Graph node type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagramNodeType {
    /// Actor.
    Actor,
    /// Behavior state.
    State,
    /// State transition.
    Transition,
    /// Behavior action.
    Action,
    /// Workflow container.
    Workflow,
    /// Interaction scenario.
    Interaction,
    /// Message.
    Message,
    /// crate (architecture / dependency view).
    Crate,
}

impl DiagramNodeType {
    /// Machine-readable name.
    pub fn as_str(&self) -> &'static str {
        match self {
            DiagramNodeType::Actor => "actor",
            DiagramNodeType::State => "state",
            DiagramNodeType::Transition => "transition",
            DiagramNodeType::Action => "action",
            DiagramNodeType::Workflow => "workflow",
            DiagramNodeType::Interaction => "interaction",
            DiagramNodeType::Message => "message",
            DiagramNodeType::Crate => "crate",
        }
    }
}

/// Graph edge relation type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagramEdgeRelation {
    /// State transition.
    Transition,
    /// Message passing.
    Message,
    /// Ordering in declaration order (action sequence).
    Precedes,
    /// Containment (workflow → action).
    Contains,
    /// crate dependency (architecture / dependency view).
    DependsOn,
}

impl DiagramEdgeRelation {
    /// Machine-readable name.
    pub fn as_str(&self) -> &'static str {
        match self {
            DiagramEdgeRelation::Transition => "transition",
            DiagramEdgeRelation::Message => "message",
            DiagramEdgeRelation::Precedes => "precedes",
            DiagramEdgeRelation::Contains => "contains",
            DiagramEdgeRelation::DependsOn => "depends_on",
        }
    }
}

/// Graph node.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramNode {
    /// Stable node identifier (unchanged across views and re-renders).
    pub node_id: String,
    /// Node type.
    pub node_type: DiagramNodeType,
    /// Human-readable label (may repeat; does not carry identity).
    pub label: String,
    /// Canonical IR element reference.
    ///
    /// Always `Some` for IR-derived views; architecture / dependency view nodes do not come
    /// from the IR, so it is `None` (their location information is in `attributes["crate"]`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir_element_ref: Option<ElementRef>,
    /// Extra attributes (e.g. `state_kind`, `layer`, `crate`); key ordering ensures determinism.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, String>,
}

impl DiagramNode {
    /// Construct a node (IR-derived).
    pub fn for_ir_element(
        node_type: DiagramNodeType,
        element: ElementRef,
        label: impl Into<String>,
    ) -> Self {
        Self {
            node_id: element.to_string(),
            node_type,
            label: label.into(),
            ir_element_ref: Some(element),
            attributes: BTreeMap::new(),
        }
    }

    /// Construct a node (non-IR source, e.g. a crate).
    pub fn for_external(
        node_id: impl Into<String>,
        node_type: DiagramNodeType,
        label: impl Into<String>,
    ) -> Self {
        Self {
            node_id: node_id.into(),
            node_type,
            label: label.into(),
            ir_element_ref: None,
            attributes: BTreeMap::new(),
        }
    }

    /// Append an attribute.
    pub fn with_attribute(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.attributes.insert(key.into(), value.into());
        self
    }

    /// Read an attribute.
    pub fn attribute(&self, key: &str) -> Option<&str> {
        self.attributes.get(key).map(|s| s.as_str())
    }
}

/// Graph relation (edge).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramEdge {
    /// Stable edge identifier.
    pub edge_id: String,
    /// Source node id.
    pub source: String,
    /// Target node id.
    pub target: String,
    /// Relation type.
    pub relation: DiagramEdgeRelation,
    /// Human-readable label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// IR element reference for this edge (e.g. state transition, message).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir_element_ref: Option<ElementRef>,
}

impl DiagramEdge {
    /// Construct an edge.
    pub fn new(
        source: impl Into<String>,
        target: impl Into<String>,
        relation: DiagramEdgeRelation,
    ) -> Self {
        Self {
            edge_id: String::new(),
            source: source.into(),
            target: target.into(),
            relation,
            label: None,
            ir_element_ref: None,
        }
    }

    /// Set the label.
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Set the IR element reference.
    pub fn with_ir_element_ref(mut self, element: ElementRef) -> Self {
        self.ir_element_ref = Some(element);
        self
    }
}

/// Bidirectional location index: `node_id ⇄ ir_element_ref`.
///
/// Forward: node → IR element (judges whether the view points at a real IR element).
/// Reverse: IR element → node (judges whether an IR element is covered by the view, and
/// which nodes in each view correspond to the same element).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramTraceIndex {
    node_to_element: BTreeMap<String, String>,
    element_to_nodes: BTreeMap<String, Vec<String>>,
}

impl DiagramTraceIndex {
    /// Build the index from a node list.
    pub fn build(nodes: &[DiagramNode]) -> Self {
        let mut node_to_element = BTreeMap::new();
        let mut element_to_nodes: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for node in nodes {
            if let Some(element) = &node.ir_element_ref {
                let key = element.as_str().to_string();
                node_to_element.insert(node.node_id.clone(), key.clone());
                element_to_nodes
                    .entry(key)
                    .or_default()
                    .push(node.node_id.clone());
            }
        }
        for ids in element_to_nodes.values_mut() {
            ids.sort();
            ids.dedup();
        }
        Self {
            node_to_element,
            element_to_nodes,
        }
    }

    /// Forward lookup: node → IR element reference.
    pub fn element_of(&self, node_id: &str) -> Option<&str> {
        self.node_to_element.get(node_id).map(|s| s.as_str())
    }

    /// Reverse lookup: IR element reference → node id list.
    pub fn nodes_of(&self, element_ref: &str) -> &[String] {
        self.element_to_nodes
            .get(element_ref)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }

    /// Number of indexed nodes (excluding nodes without an IR reference).
    pub fn node_count(&self) -> usize {
        self.node_to_element.len()
    }

    /// Number of covered IR elements.
    pub fn element_count(&self) -> usize {
        self.element_to_nodes.len()
    }
}

/// Visualization artifact: derived view + unified node model + node-level traceability.
///
/// Relationship to [`ModelArtifact`]: `ModelArtifact` is a "file-backed artifact"
/// (content + digest); this type adds graph nodes / relations and the derived-view
/// declaration on top of it. IR-derived views convert losslessly into a `ModelArtifact`
/// ([`DiagramArtifact::to_model_artifact`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramArtifact {
    /// Diagram artifact identifier.
    pub diagram_id: StableId,
    /// View kind.
    pub view: super::ViewKind,
    /// Render backend identifier.
    pub backend_id: String,
    /// Render backend version.
    pub backend_version: String,
    /// Graph node.
    pub nodes: Vec<DiagramNode>,
    /// Graph relations.
    pub edges: Vec<DiagramEdge>,
    /// Rendered view text (Mermaid text).
    pub content: String,
    /// View text digest.
    pub content_digest: Digest,
    /// Source Canonical IR digest (always present for IR-derived views; `None` for architecture / dependency views).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ir_digest: Option<Digest>,
    /// Source architecture facts digest (always present for architecture / dependency views; `None` for IR-derived views).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_facts_digest: Option<Digest>,
    /// Whether this is a derived view (always `true`: visualization is not the source of truth).
    pub is_derived_view: bool,
    /// Whether this artifact is a native model artifact (MSC/SDL/BPMN source file)
    /// as opposed to a derived Interactive Graph Projection. All Mermaid-rendered views
    /// are derived projections, not native artifacts.
    pub is_native_artifact: bool,
    /// Semantics that cannot be expressed (**must** be non-empty).
    pub known_semantic_losses: Vec<String>,
}

impl DiagramArtifact {
    /// Find a node by `node_id`.
    pub fn node(&self, node_id: &str) -> Option<&DiagramNode> {
        self.nodes.iter().find(|n| n.node_id == node_id)
    }

    /// Find nodes by node type.
    pub fn nodes_of_type(&self, node_type: DiagramNodeType) -> Vec<&DiagramNode> {
        self.nodes
            .iter()
            .filter(|n| n.node_type == node_type)
            .collect()
    }

    /// Build the bidirectional location index.
    pub fn trace_index(&self) -> DiagramTraceIndex {
        DiagramTraceIndex::build(&self.nodes)
    }

    /// Forward validation: return all `ir_element_ref` values that cannot be resolved in the IR.
    ///
    /// Empty means "every node in the view can be located in the Canonical IR".
    pub fn unresolved_element_refs(&self, ir: &CanonicalIrPackage) -> Vec<String> {
        let mut out: Vec<String> = self
            .nodes
            .iter()
            .filter_map(|n| n.ir_element_ref.as_ref())
            .filter(|element| !ir.contains_element(element))
            .map(|element| element.as_str().to_string())
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// `node_id` list for nodes that carry no IR reference (empty for views other than architecture / dependency).
    pub fn nodes_without_ir_ref(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .nodes
            .iter()
            .filter(|n| n.ir_element_ref.is_none())
            .map(|n| n.node_id.clone())
            .collect();
        out.sort();
        out
    }

    /// Convert to a file-backed artifact. Only meaningful for IR-derived views; architecture views return `None` (no source IR digest).
    pub fn to_model_artifact(&self, kind: ModelArtifactKind) -> Option<ModelArtifact> {
        let source_ir_digest = self.source_ir_digest.clone()?;
        Some(ModelArtifact::new(
            StableId::new(self.diagram_id.as_str()).ok()?,
            kind,
            self.backend_id.clone(),
            self.backend_version.clone(),
            self.content.clone(),
            source_ir_digest,
            DIAGRAM_RULE_SET_VERSION,
        ))
    }

    /// Machine-readable index (for `abe visualize --json` and external tools).
    pub fn to_index_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}

impl std::fmt::Display for DiagramEdgeRelation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
