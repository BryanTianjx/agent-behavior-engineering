//! Read-only workbench bundle export (ABE-VIS-02 / ABE-ADR-012 decision 9).
//!
//! The data flow is one-way: `Canonical IR` (Rust) → read-only JSON bundle → frontend.
//! This module only reads the IR and derives views; it provides **no path back to the IR** and does not change
//! Canonical IR semantics (ABE-ADR-001 decision 1, ABE-ADR-011 decision 1).
//!
//! The frontend must **not** compute verdicts itself (ABE-ADR-012 decision 7), therefore:
//! - Model comparison (node / edge additions, deletions, label changes) is computed here; the frontend only renders;
//! - Diagnostics and validation results come from the Rust-side `Validator`; the frontend only renders `status` and entries;
//! - Coverage uses **IR model elements** as the denominator (not graph node counts), and states the criterion explicitly.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use abe_core::Digest;
use abe_diagnostics::Diagnostic;
use abe_ir::CanonicalIrPackage;
use abe_model::{DiagramArtifact, DiagramTraceIndex, MermaidBackend, ViewKind};
use abe_schema::SchemaValidator;
use abe_validator::Validator;
use serde::{Deserialize, Serialize};

/// The read-only bundle's contract version (ABE-ADR-012 decision 9). A breaking change must bump the version.
pub const BUNDLE_SCHEMA_VERSION: &str = "abe-workspace-bundle/v0.1";

/// The coverage denominator criterion (consistent with ABE-VIS-001 Phase 4: IR model elements, not graph nodes).
const DENOMINATOR_BASIS: &str =
    "Canonical IR model elements (states, transitions, actions, actors, ...); not diagram nodes";
/// The coverage numerator criterion: the IR elements referenced by the view's nodes (deduplicated).
const COUNTING_SCOPE: &str =
    "distinct ir_element_ref values carried by this view's nodes (projection coverage, not runtime test coverage)";

/// The bundle root object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceBundle {
    /// Contract version; a bundle missing this field must be refused by the frontend (no silent downgrade).
    pub bundle_schema_version: String,
    /// Generator identity (version from the `abe` binary).
    pub generator: BundleGenerator,
    /// The machine-readable restatement of the read-only contract.
    pub read_only: ReadOnlyContract,
    /// The data plane for multi-model navigation (one per model).
    pub models: Vec<WorkspaceModel>,
    /// Model version comparison (computed on the Rust side; the frontend must not compute it).
    pub comparisons: Vec<ModelComparison>,
    /// Optional Runtime / Assurance artifacts (`abe trace --json` / `abe assurance --json` embedded verbatim).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runtime_artifacts: Vec<EmbeddedArtifact>,
}

/// Generator identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleGenerator {
    /// Generator name.
    pub name: String,
    /// The `abe` binary version.
    pub version: String,
}

/// The read-only contract restatement (ABE-ADR-011 decision 1 + ABE-VIS-001 §3.2 + ABE-ADR-012 decision 3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadOnlyContract {
    /// Fact source.
    pub authoritative_source: String,
    /// The bundle's role.
    pub bundle_role: String,
    /// Whether a path back to the IR exists (always `false`).
    pub writes_back_to_ir: bool,
    /// Constraint text that the frontend can display item by item.
    pub statements: Vec<String>,
}

/// A single model's set of read-only views.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceModel {
    /// Model identifier (IR `package_id`).
    pub model_id: String,
    /// Human-readable label (the local part of the IR `project_id`).
    pub label: String,
    /// Input IR path (relative / absolute recorded verbatim as passed by the caller).
    pub source_path: String,
    /// IR Schema version.
    pub ir_schema_version: String,
    /// Behavior semantics version (the main basis for version comparison).
    pub behavior_version: String,
    /// IR content digest (the frontend must display it).
    pub source_ir_digest: String,
    /// IR model element census (the coverage denominator source).
    pub ir_element_census: IrElementCensus,
    /// IR-derived views (sequence / state / flowchart / activity / workflow).
    pub views: Vec<WorkspaceView>,
    /// Rust-side validation results (the frontend only renders them).
    pub validation: ModelValidation,
}

/// A single view: derived artifact + traceability index + coverage criterion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceView {
    /// View kind.
    pub view: String,
    /// The existing `DiagramArtifact` (fields not trimmed, including `known_semantic_losses`).
    pub artifact: DiagramArtifact,
    /// Node-level bidirectional traceability index (`node_id ⇄ ir_element_ref`).
    pub trace_index: DiagramTraceIndex,
    /// View projection coverage (denominator is IR model elements).
    pub projection_coverage: ProjectionCoverage,
}

/// View projection coverage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectionCoverage {
    /// Number of IR elements referenced by this view's nodes.
    pub covered_ir_elements: usize,
    /// Total number of IR model elements (denominator).
    pub model_element_total: usize,
    /// The ratio expressed in basis points (1/10000); `None` when the denominator is 0.
    pub percent_basis_points: Option<u32>,
    /// Denominator criterion (mandatorily declared).
    pub denominator_basis: String,
    /// Numerator criterion (mandatorily declared).
    pub counting_scope: String,
}

/// IR model element census.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IrElementCensus {
    /// Requirements.
    pub requirements: usize,
    /// Participants.
    pub actors: usize,
    /// Goals.
    pub goals: usize,
    /// Tasks.
    pub tasks: usize,
    /// Actions.
    pub actions: usize,
    /// States.
    pub states: usize,
    /// State transitions.
    pub transitions: usize,
    /// Interaction scenarios.
    pub interactions: usize,
    /// Workflows.
    pub workflows: usize,
    /// Constraints.
    pub constraints: usize,
    /// Evidence requirements.
    pub evidence_requirements: usize,
    /// Resources.
    pub resources: usize,
    /// Message.
    pub messages: usize,
    /// Traceability links.
    pub trace_links: usize,
    /// Total (the coverage denominator).
    pub total: usize,
    /// Counting criterion declaration.
    pub basis: String,
}

impl IrElementCensus {
    /// Per-class element counts (fixed order, used for comparison and rendering).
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

/// Rust-side model validation results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelValidation {
    /// `PASS` / `FAIL` (determined by the number of blocking diagnostics; the frontend only renders).
    pub status: String,
    /// Number of blocking diagnostics.
    pub blocking_count: usize,
    /// Number of warnings.
    pub warning_count: usize,
    /// Whether Schema validation actually ran (when it did not, the reason must be stated explicitly; "passed" must not be assumed).
    pub schema_validation: String,
    /// Structured diagnostics (passed through verbatim).
    pub diagnostics: Vec<Diagnostic>,
}

/// The comparison result of two models (computed on the Rust side).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelComparison {
    /// Left model.
    pub left_model_id: String,
    /// Right model.
    pub right_model_id: String,
    /// Whether both sides are the same IR package (same `package_id`, differing only in `behavior_version`).
    /// When `true` this is a **version comparison of the same model**; when `false` it is a cross-model comparison.
    pub same_package: bool,
    /// Left behavior version.
    pub left_behavior_version: String,
    /// Right behavior version.
    pub right_behavior_version: String,
    /// Left IR digest.
    pub left_ir_digest: String,
    /// Right IR digest.
    pub right_ir_digest: String,
    /// Whether the IR digest changed.
    pub ir_digest_changed: bool,
    /// Element census differences.
    pub census: Vec<CensusDelta>,
    /// Per-view differences.
    pub views: Vec<ViewDiff>,
}

/// The census difference for a single element class.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CensusDelta {
    /// Element class.
    pub element_kind: String,
    /// Left count.
    pub left: usize,
    /// Right count.
    pub right: usize,
    /// Difference (right − left).
    pub delta: i64,
}

/// Single-view differences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewDiff {
    /// View kind.
    pub view: String,
    /// Added nodes (`node_id`).
    pub nodes_added: Vec<String>,
    /// Deleted nodes (`node_id`).
    pub nodes_removed: Vec<String>,
    /// Nodes with the same `node_id` but a changed label.
    pub nodes_relabeled: Vec<NodeLabelChange>,
    /// Added edges (`source -[relation]-> target`).
    pub edges_added: Vec<String>,
    /// Deleted edges (`source -[relation]-> target`).
    pub edges_removed: Vec<String>,
}

/// Node label changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeLabelChange {
    /// Node identifier.
    pub node_id: String,
    /// Left label.
    pub left_label: String,
    /// Right label.
    pub right_label: String,
}

/// Runtime / Assurance artifacts embedded verbatim (no semantic parsing, no rewriting).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmbeddedArtifact {
    /// `runtime_trace` or `assurance`.
    pub kind: String,
    /// Source path.
    pub source_path: String,
    /// File byte digest (traceably checkable).
    pub sha256: String,
    /// The verbatim JSON.
    pub payload: serde_json::Value,
    /// Artifact contract version (`runtime_trace` / `assurance` v0.1).
    pub version: String,
    /// Whether the collection was truncated (visible prefix is not complete).
    #[serde(default, skip_serializing_if = "is_false")]
    pub truncated: bool,
    /// Whether sensitive payload fields were redacted (never replaced with fabricated values).
    #[serde(default, skip_serializing_if = "is_false")]
    pub redacted: bool,
}

/// A single runtime event artifact, read-only, with stable correlation IDs for
/// end-to-end traceability (ABE-VIS-001 §6.2, Issue #67).
///
/// Fields align with [`crate::conformance::events::RuntimeEvent`] so the frontend
/// can consume them verbatim without re-deriving semantics (ABE-ADR-012 decision 7).
///
/// # Language semantics
///
/// - **Sorting**: events are emitted in `seq` order within an execution; consumers
///   must not re-sort by timestamp (clock skew across hosts invalidates timestamp order).
/// - **Duplicates**: repeated `(execution_id, event_id)` pairs are duplicates; consumers
///   must deduplicate by the pair, not treat them as distinct events.
/// - **Out-of-order delivery**: `seq` gaps indicate missing events; consumers must report
///   `Inconclusive` rather than fabricating missing events.
/// - **Truncation**: if the collection was truncated, `truncated = true` and the consumer
///   must not treat the visible prefix as complete.
/// - **Missing time**: `event_time`/`observed_at` may be absent for in-memory-only
///   collection; absence is explicit, never fabricated as the Unix epoch.
/// - **Redaction**: `payload` may carry redacted fields; `redacted: true` marks that some
///   sensitive content was withheld, never replaced with plausible-looking values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeArtifact {
    /// Artifact kind: `runtime_trace` or `assurance`.
    pub kind: String,
    /// Artifact format version (registry entry; see `RuntimeArtifactKind` registration).
    pub version: String,
    /// Source file path (read-only reference, not a write-back channel).
    pub source_path: String,
    /// File byte digest (traceably checkable).
    pub sha256: String,
    /// The verbatim JSON payload (an array of runtime events, or an assurance report).
    pub payload: serde_json::Value,
    /// Whether the collection was truncated (visible prefix is not complete).
    #[serde(default, skip_serializing_if = "is_false")]
    pub truncated: bool,
    /// Whether sensitive payload fields were redacted (never replaced with fabricated values).
    #[serde(default, skip_serializing_if = "is_false")]
    pub redacted: bool,
}

/// Execution-scoped correlation for a single runtime event (Issue #67).
///
/// Mirrors the provenance fields of [`crate::conformance::events::RuntimeEvent`]
/// so the frontend can render event order, timing, and parent/child span links
/// without re-deriving semantics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeEventRef {
    /// Stable event identifier.
    pub event_id: String,
    /// Monotonic sequence number within the execution (gap/duplicate detection).
    pub seq: u64,
    /// Owning execution identifier.
    pub execution_id: String,
    /// Owning attempt (optional).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt_id: Option<String>,
    /// Owning tool call (optional).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    /// Time the occurrence happened (RFC 3339).
    pub event_time: String,
    /// Time the Runtime observed/recorded the event (RFC 3339).
    pub observed_at: String,
    /// Time the event was durably stored (optional; may be absent for in-memory collection).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persisted_at: Option<String>,
    /// Clock source that produced the timestamps (e.g. `system`, `monotonic`, `external`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clock_source: Option<String>,
    /// Parent span identifier (for parent/child span links); absent for root spans.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_span_id: Option<String>,
    /// Span identifier for this event's own span (optional; present when the event
    /// opens or continues a span).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span_id: Option<String>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// Bundle build request.
#[derive(Debug, Default)]
pub struct BundleRequest {
    /// One or more Canonical IR paths.
    pub models: Vec<PathBuf>,
    /// Optional `abe trace --json` artifact path.
    pub trace: Option<PathBuf>,
    /// Optional `abe assurance --json` artifact path.
    pub assurance: Option<PathBuf>,
}

impl BundleRequest {
    /// Build the read-only bundle.
    pub fn build(&self) -> Result<WorkspaceBundle, String> {
        if self.models.is_empty() {
            return Err(
                "at least one --model <canonical-ir.json> is required; the workspace has no \
                 other authoritative source"
                    .to_string(),
            );
        }

        let mut models = Vec::new();
        // The dedup key is `(package_id, behavior_version)`, not `package_id`:
        // v1 / v2 of the same model share `package_id`, which is exactly the input for "model version comparison".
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
        let artifact = backend.render_diagram(&ir, view).map_err(|diagnostics| {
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

/// IR model element census. The denominator criterion is IR elements, not graph nodes (the criterion established in Phase 4).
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
        percent_basis_points: covered
            .len()
            .saturating_mul(10_000)
            .checked_div(census.total)
            .and_then(|value| u32::try_from(value).ok()),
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
    let right_entries: BTreeMap<&str, usize> =
        right.ir_element_census.entries().into_iter().collect();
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
    let payload: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| {
        format!(
            "{kind} artifact `{}` is not valid JSON: {e}",
            path.display()
        )
    })?;
    let version = match kind {
        "runtime_trace" | "assurance" => RUNTIME_ARTIFACT_V01,
        _ => {
            return Err(format!(
            "unsupported runtime artifact kind `{kind}` (expected `runtime_trace` or `assurance`)"
        ))
        }
    };
    validate_runtime_artifact(kind, version, &payload)?;
    let truncated = payload
        .get("truncated")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let redacted = payload
        .get("redacted")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    Ok(EmbeddedArtifact {
        kind: kind.to_string(),
        source_path: path.display().to_string(),
        sha256: Digest::of_bytes(&bytes).as_str().to_string(),
        version: version.to_string(),
        truncated,
        redacted,
        payload,
    })
}

/// Contract version for runtime/assurance artifacts embedded in a workspace bundle.
pub const RUNTIME_ARTIFACT_V01: &str = "v0.1";

/// True when `(kind, version)` is a registered runtime artifact contract.
pub fn supported_runtime_artifact(kind: &str, version: &str) -> bool {
    matches!(
        (kind, version),
        ("runtime_trace", RUNTIME_ARTIFACT_V01) | ("assurance", RUNTIME_ARTIFACT_V01)
    )
}

/// Validate a runtime/assurance artifact against its registered contract.
///
/// Rejects unknown kind/version pairs, malformed event identity/sequence fields,
/// duplicate `(execution_id, event_id)` pairs, invalid RFC3339 timestamps when
/// present, span-parent cycles, and unknown Assurance statuses/integrity states.
pub fn validate_runtime_artifact(
    kind: &str,
    version: &str,
    payload: &serde_json::Value,
) -> Result<(), String> {
    if !supported_runtime_artifact(kind, version) {
        return Err(format!(
            "unsupported runtime artifact `{kind}` version `{version}`; supported: \
             runtime_trace={RUNTIME_ARTIFACT_V01}, assurance={RUNTIME_ARTIFACT_V01}"
        ));
    }
    match kind {
        "runtime_trace" => validate_trace_payload(payload),
        "assurance" => validate_assurance_payload(payload),
        _ => Err(format!("unknown runtime artifact kind `{kind}`")),
    }
}

fn validate_trace_payload(payload: &serde_json::Value) -> Result<(), String> {
    let events = match payload {
        serde_json::Value::Array(_) => payload.as_array().expect("array checked"),
        serde_json::Value::Object(root) => root
            .get("events")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| {
                "runtime_trace payload must be an array or an object with an `events` array"
                    .to_string()
            })?,
        _ => return Err("runtime_trace payload must be a JSON array or object".to_string()),
    };

    let mut seen: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();
    let mut spans: Vec<(String, Option<String>)> = Vec::new();

    for (index, event) in events.iter().enumerate() {
        let object = event
            .as_object()
            .ok_or_else(|| format!("runtime event at index {index} is not an object"))?;
        let event_id = object
            .get("event_id")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| format!("runtime event at index {index} missing string event_id"))?;
        let execution_id = object
            .get("execution_id")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| format!("runtime event at index {index} missing string execution_id"))?;
        object
            .get("seq")
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| format!("runtime event at index {index} missing integer seq"))?;

        if !seen.insert((execution_id.to_string(), event_id.to_string())) {
            return Err(format!(
                "duplicate runtime event (execution_id=`{execution_id}`, event_id=`{event_id}`) at index {index}"
            ));
        }

        for field in ["event_time", "observed_at"] {
            if let Some(value) = object.get(field) {
                let text = value.as_str().ok_or_else(|| {
                    format!("runtime event index {index} field `{field}` must be a string")
                })?;
                validate_rfc3339(text)
                    .map_err(|e| format!("runtime event index {index} field `{field}`: {e}"))?;
            }
        }

        if let Some(span) = object.get("span_id").and_then(serde_json::Value::as_str) {
            let parent = object
                .get("parent_span_id")
                .and_then(serde_json::Value::as_str);
            spans.push((span.to_string(), parent.map(str::to_string)));
        }
    }

    detect_span_cycle(&spans)?;
    Ok(())
}

fn validate_assurance_payload(payload: &serde_json::Value) -> Result<(), String> {
    let object = payload
        .as_object()
        .ok_or("assurance payload must be a JSON object")?;
    let status = object
        .get("status")
        .and_then(serde_json::Value::as_str)
        .ok_or("assurance report missing string status")?;
    if !matches!(
        status,
        "CONFORMANT" | "NON_CONFORMANT" | "PARTIAL" | "INCONCLUSIVE"
    ) {
        return Err(format!("unknown assurance status `{status}`"));
    }
    if let Some(integrity) = object.get("evidence_integrity_status") {
        let text = integrity
            .as_str()
            .ok_or("evidence_integrity_status must be a string")?;
        if !matches!(text, "VERIFIED" | "NOT_EVALUATED" | "FAILED" | "UNKNOWN") {
            return Err(format!("unknown evidence_integrity_status `{text}`"));
        }
    }
    Ok(())
}

/// Minimal RFC3339 check (calendar/time ranges + zone), without adding a dependency.
fn validate_rfc3339(value: &str) -> Result<(), String> {
    let bytes = value.as_bytes();
    if bytes.len() < 20 {
        return Err("timestamp is too short to be RFC3339".to_string());
    }
    if bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return Err("expected RFC3339 `YYYY-MM-DDTHH:MM:SS`".to_string());
    }
    let number = |range: std::ops::Range<usize>| -> Result<u32, String> {
        let slice = value
            .get(range)
            .ok_or_else(|| "missing timestamp digits".to_string())?;
        if !slice.bytes().all(|b| b.is_ascii_digit()) {
            return Err("timestamp contains non-digit characters".to_string());
        }
        slice
            .parse::<u32>()
            .map_err(|_| "timestamp number out of range".to_string())
    };

    let month = number(5..7)?;
    let day = number(8..10)?;
    let hour = number(11..13)?;
    let minute = number(14..16)?;
    let second = number(17..19)?;
    if !(1..=12).contains(&month) {
        return Err("month out of range".to_string());
    }
    if !(1..=31).contains(&day) {
        return Err("day out of range".to_string());
    }
    if hour > 23 || minute > 59 || second > 60 {
        return Err("time out of range".to_string());
    }

    let mut index = 19;
    if index < bytes.len() && bytes[index] == b'.' {
        index += 1;
        let start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index == start {
            return Err("fractional seconds missing digits".to_string());
        }
    }
    match bytes.get(index) {
        Some(b'Z') => {
            if index + 1 != bytes.len() {
                return Err("unexpected characters after `Z`".to_string());
            }
        }
        Some(b'+') | Some(b'-') => {
            if index + 6 != bytes.len() || bytes[index + 3] != b':' {
                return Err("invalid timezone offset".to_string());
            }
            let offset_hour = value[index + 1..index + 3]
                .parse::<u32>()
                .map_err(|_| "invalid timezone offset".to_string())?;
            let offset_minute = value[index + 4..index + 6]
                .parse::<u32>()
                .map_err(|_| "invalid timezone offset".to_string())?;
            if offset_hour > 23 || offset_minute > 59 {
                return Err("timezone offset out of range".to_string());
            }
        }
        _ => return Err("missing timezone designator".to_string()),
    }
    Ok(())
}

fn detect_span_cycle(spans: &[(String, Option<String>)]) -> Result<(), String> {
    let mut parents: std::collections::HashMap<&str, Option<&str>> =
        std::collections::HashMap::new();
    for (span, parent) in spans {
        parents.insert(span.as_str(), parent.as_ref().map(|p| p.as_str()));
    }
    for start in parents.keys() {
        let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
        let mut current = Some(*start);
        while let Some(node) = current {
            if !seen.insert(node) {
                return Err(format!("span parent cycle detected at `{node}`"));
            }
            current = parents.get(node).and_then(|parent| *parent);
        }
    }
    Ok(())
}

/// Generate the stable JSON text of the read-only bundle for demo / CI use (pretty, key order determined by the structure).
pub fn render_bundle(bundle: &WorkspaceBundle) -> Result<String, String> {
    serde_json::to_string_pretty(bundle).map_err(|e| format!("cannot serialize bundle: {e}"))
}

#[cfg(test)]
mod runtime_artifact_contract_tests {
    use super::*;
    use serde_json::json;

    fn trace_event(event_id: &str, execution_id: &str, seq: u64) -> serde_json::Value {
        json!({
            "event_id": event_id,
            "execution_id": execution_id,
            "seq": seq,
            "event_time": "2026-12-15T00:00:00Z",
            "observed_at": "2026-12-15T00:00:01Z",
        })
    }

    #[test]
    fn accepts_registered_trace_and_assurance_contracts() {
        assert!(
            validate_runtime_artifact(
                "runtime_trace",
                RUNTIME_ARTIFACT_V01,
                &json!([trace_event("tc-1", "exec-1", 0)])
            )
            .is_ok(),
            "valid runtime_trace must be accepted"
        );
        assert!(validate_runtime_artifact(
            "assurance",
            RUNTIME_ARTIFACT_V01,
            &json!({"status": "CONFORMANT", "evidence_integrity_status": "VERIFIED"})
        )
        .is_ok());
    }

    #[test]
    fn rejects_unregistered_kind_or_version() {
        assert!(
            validate_runtime_artifact("runtime_trace", "v0.2", &json!([])).is_err(),
            "unknown version must be rejected, not silently treated as current"
        );
        assert!(
            validate_runtime_artifact("unknown_kind", RUNTIME_ARTIFACT_V01, &json!([])).is_err(),
            "unknown kind must be rejected"
        );
    }

    #[test]
    fn rejects_missing_identity_or_sequence() {
        let missing_id = json!({"execution_id": "exec-1", "seq": 0});
        assert!(
            validate_runtime_artifact("runtime_trace", RUNTIME_ARTIFACT_V01, &json!([missing_id]))
                .is_err(),
            "missing event_id must be rejected"
        );
        let missing_seq = json!({"event_id": "tc-1", "execution_id": "exec-1"});
        assert!(
            validate_runtime_artifact("runtime_trace", RUNTIME_ARTIFACT_V01, &json!([missing_seq]))
                .is_err(),
            "missing seq must be rejected"
        );
    }

    #[test]
    fn rejects_duplicate_event_identity() {
        let events = vec![
            trace_event("tc-1", "exec-1", 0),
            trace_event("tc-1", "exec-1", 1),
        ];
        assert!(
            validate_runtime_artifact("runtime_trace", RUNTIME_ARTIFACT_V01, &json!(events))
                .is_err(),
            "duplicate (execution_id, event_id) must be rejected"
        );
    }

    #[test]
    fn rejects_invalid_timestamps_and_allows_absent_ones() {
        let invalid = json!({"event_id": "tc-1", "execution_id": "exec-1", "seq": 0, "event_time": "not-a-time"});
        assert!(
            validate_runtime_artifact("runtime_trace", RUNTIME_ARTIFACT_V01, &json!([invalid]))
                .is_err(),
            "invalid present timestamp must be rejected"
        );
        let absent = json!({"event_id": "tc-1", "execution_id": "exec-1", "seq": 0});
        assert!(
            validate_runtime_artifact("runtime_trace", RUNTIME_ARTIFACT_V01, &json!([absent]))
                .is_ok(),
            "absent timestamps must remain explicit, not fabricated"
        );
    }

    #[test]
    fn rejects_span_parent_cycle() {
        let events = vec![
            json!({"event_id": "a", "execution_id": "exec-1", "seq": 0, "span_id": "s1", "parent_span_id": "s2"}),
            json!({"event_id": "b", "execution_id": "exec-1", "seq": 1, "span_id": "s2", "parent_span_id": "s1"}),
        ];
        assert!(
            validate_runtime_artifact("runtime_trace", RUNTIME_ARTIFACT_V01, &json!(events))
                .is_err(),
            "cyclic span parent links must be rejected"
        );
    }

    #[test]
    fn rejects_unknown_assurance_status_or_integrity() {
        assert!(
            validate_runtime_artifact(
                "assurance",
                RUNTIME_ARTIFACT_V01,
                &json!({"status": "MAYBE"})
            )
            .is_err(),
            "unknown assurance status must be rejected"
        );
        assert!(
            validate_runtime_artifact(
                "assurance",
                RUNTIME_ARTIFACT_V01,
                &json!({"status": "CONFORMANT", "evidence_integrity_status": "PROBABLY"})
            )
            .is_err(),
            "unknown integrity state must be rejected"
        );
    }

    #[test]
    fn embed_artifact_populates_version_flags_and_digest() {
        let bytes = br#"[{"event_id":"tc-1","execution_id":"exec-1","seq":0}]"#;
        let path = std::env::temp_dir().join(format!(
            "abe-runtime-artifact-{}-{}.json",
            std::process::id(),
            bytes.len()
        ));
        std::fs::write(&path, bytes).expect("temp artifact is writable");

        let embedded = embed_artifact("runtime_trace", &path).expect("valid artifact embeds");
        let _ = std::fs::remove_file(&path);

        assert_eq!(embedded.version, RUNTIME_ARTIFACT_V01);
        assert!(
            !embedded.truncated,
            "absent truncation flag must default to explicit false"
        );
        assert!(
            !embedded.redacted,
            "absent redaction flag must default to explicit false"
        );
        assert_eq!(embedded.sha256.as_str(), Digest::of_bytes(bytes).as_str());
    }
}
