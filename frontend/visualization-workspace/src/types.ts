/**
 * Types for the read-only workbench bundle (ABE-ADR-012 Decision 9, contract `abe-workspace-bundle/v0.1`).
 *
 * These types **describe only the read side**: the frontend has no `CanonicalIrPackage` write model,
 * nor does it hold an IR Schema write path (Decision 3). All fields come from Rust-side artifacts.
 */

/** Machine-readable restatement of the read-only contract (ADR-011 Decision 1 / VIS-001 §3.2 / ADR-012 Decision 3). */
export interface ReadOnlyContract {
  authoritative_source: string;
  bundle_role: string;
  writes_back_to_ir: boolean;
  statements: string[];
}

/** Generator identity. */
export interface BundleGenerator {
  name: string;
  version: string;
}

/** Graph node (each carries the traceability anchor: `node_id` ⇄ `ir_element_ref`). */
export interface DiagramNode {
  node_id: string;
  node_type: string;
  label: string;
  ir_element_ref?: string;
  attributes?: Record<string, string>;
}

/** Graph relation. */
export interface DiagramEdge {
  edge_id: string;
  source: string;
  target: string;
  relation: string;
  label?: string | null;
  ir_element_ref?: string | null;
}

/** Derived view artifact (fields not trimmed, including `known_semantic_losses`). */
export interface DiagramArtifact {
  diagram_id: string;
  view: string;
  backend_id: string;
  backend_version: string;
  nodes: DiagramNode[];
  edges: DiagramEdge[];
  content: string;
  content_digest: string;
  source_ir_digest?: string;
  source_facts_digest?: string;
  is_derived_view: boolean;
  is_native_artifact: boolean;
  /** Artifact contract version (distinct from the transformation rule-set version). */
  schema_version: string;
  /** Serialization format of `content` (e.g. `mermaid`). */
  format: string;
  /** Origin model as `package_id@behavior_version` for IR-derived views; absent for architecture views. */
  origin_model?: string;
  /** Derived visualizations are read-only projections; must be true. */
  read_only: boolean;
  /** Declared semantic losses (Rust-side `Vec<String>`; each entry is a loss description). */
  known_semantic_losses: string[];
}

/** Bidirectional traceability index. */
export interface DiagramTraceIndex {
  node_to_element: Record<string, string>;
  element_to_nodes: Record<string, string[]>;
}

/** View projection coverage (denominator is IR model elements, not graph node count). */
export interface ProjectionCoverage {
  covered_ir_elements: number;
  model_element_total: number;
  percent_basis_points: number | null;
  denominator_basis: string;
  counting_scope: string;
}

/** IR model element census. */
export interface IrElementCensus {
  requirements: number;
  actors: number;
  goals: number;
  tasks: number;
  actions: number;
  states: number;
  transitions: number;
  interactions: number;
  workflows: number;
  constraints: number;
  evidence_requirements: number;
  resources: number;
  messages: number;
  trace_links: number;
  total: number;
  basis: string;
}

/** Structured diagnostic (passed through verbatim from the Rust side). */
export interface Diagnostic {
  code: string;
  severity: string;
  category: string;
  message: string;
  element_refs?: string[];
  requirement_refs?: string[];
  remediation_hint?: string | null;
}

/** Rust-side validation result (the frontend only renders it). */
export interface ModelValidation {
  status: string;
  blocking_count: number;
  warning_count: number;
  schema_validation: string;
  diagnostics: Diagnostic[];
}

/** A single model (the data surface for multi-model navigation). */
export interface WorkspaceModel {
  model_id: string;
  label: string;
  source_path: string;
  ir_schema_version: string;
  behavior_version: string;
  source_ir_digest: string;
  ir_element_census: IrElementCensus;
  views: WorkspaceView[];
  validation: ModelValidation;
}

/** Machine-readable view kind, aligned with Rust-side `abe_model::visualization::ViewKind`. */
export type ViewKind =
  | 'sequence'
  | 'state'
  | 'flowchart'
  | 'activity'
  | 'workflow'
  | 'architecture'
  | 'dependency';

/** View category: IR-derived (nodes carry ir_element_ref) vs engineering-facts-derived. */
export type ViewCategory = 'ir_derived' | 'engineering_facts';

/** Registered metadata for a single view kind. */
export interface ViewKindInfo {
  kind: ViewKind;
  /** User-facing display label. */
  label: string;
  /** Whether the view is derived from Canonical IR (vs engineering facts). */
  category: ViewCategory;
  /** Whether this view is rendered as an Interactive Graph Projection (React Flow). */
  is_interactive_graph_projection: boolean;
  /** Whether the artifact is a native model artifact (as opposed to a derived graph projection). */
  is_native_artifact: boolean;
}

/** Authoritative registry of view kinds, labels and categories. */
export const VIEW_KIND_REGISTRY: Record<ViewKind, ViewKindInfo> = {
  sequence: {
    kind: 'sequence',
    label: 'Sequence / Interaction',
    category: 'ir_derived',
    is_interactive_graph_projection: true,
    is_native_artifact: false,
  },
  state: {
    kind: 'state',
    label: 'State Machine',
    category: 'ir_derived',
    is_interactive_graph_projection: true,
    is_native_artifact: false,
  },
  flowchart: {
    kind: 'flowchart',
    label: 'Flowchart',
    category: 'ir_derived',
    is_interactive_graph_projection: true,
    is_native_artifact: false,
  },
  activity: {
    kind: 'activity',
    label: 'Activity',
    category: 'ir_derived',
    is_interactive_graph_projection: true,
    is_native_artifact: false,
  },
  workflow: {
    kind: 'workflow',
    label: 'Workflow',
    category: 'ir_derived',
    is_interactive_graph_projection: true,
    is_native_artifact: false,
  },
  architecture: {
    kind: 'architecture',
    label: 'Architecture',
    category: 'engineering_facts',
    is_interactive_graph_projection: true,
    is_native_artifact: false,
  },
  dependency: {
    kind: 'dependency',
    label: 'Dependency',
    category: 'engineering_facts',
    is_interactive_graph_projection: true,
    is_native_artifact: false,
  },
};

/** Look up view kind info by machine-readable name; throws on unknown kind (fail-closed). */
export function viewKindInfo(view: string): ViewKindInfo {
  const info = VIEW_KIND_REGISTRY[view as ViewKind];
  if (!info) {
    throw new Error(`Unknown view kind: ${view}`);
  }
  return info;
}

/** A single view. */
export interface WorkspaceView {
  view: ViewKind;
  artifact: DiagramArtifact;
  trace_index: DiagramTraceIndex;
  projection_coverage: ProjectionCoverage;
}

/** Census difference for a single element class. */
export interface CensusDelta {
  element_kind: string;
  left: number;
  right: number;
  delta: number;
}

/** Node label change. */
export interface NodeLabelChange {
  node_id: string;
  left_label: string;
  right_label: string;
}

/** Per-view difference (computed on the Rust side). */
export interface ViewDiff {
  view: string;
  nodes_added: string[];
  nodes_removed: string[];
  nodes_relabeled: NodeLabelChange[];
  edges_added: string[];
  edges_removed: string[];
}

/** Comparison result of two models (computed on the Rust side; the frontend only renders it). */
export interface ModelComparison {
  left_model_id: string;
  right_model_id: string;
  same_package: boolean;
  left_behavior_version: string;
  right_behavior_version: string;
  left_ir_digest: string;
  right_ir_digest: string;
  ir_digest_changed: boolean;
  census: CensusDelta[];
  views: ViewDiff[];
}

/** Runtime / Assurance artifacts embedded verbatim (read-only, no semantic parsing). */
export interface EmbeddedArtifact {
  kind: string;
  source_path: string;
  sha256: string;
  payload: unknown;
}

/** A single runtime event artifact with stable correlation IDs for end-to-end traceability (Issue #67).
 *
 * Fields mirror Rust-side `RuntimeArtifact` in `crates/abe-cli/src/workspace.rs` so the frontend
 * consumes them verbatim without re-deriving semantics (ABE-ADR-012 decision 7).
 *
 * Language semantics:
 * - Sorting: events are emitted in `seq` order within an execution; do not re-sort by timestamp.
 * - Duplicates: repeated (execution_id, event_id) pairs are duplicates; deduplicate by the pair.
 * - Out-of-order delivery: `seq` gaps indicate missing events; report Inconclusive, never fabricate.
 * - Truncation: `truncated = true` means the visible prefix is not complete.
 * - Missing time: timestamps may be absent; absence is explicit, never fabricated as the epoch.
 * - Redaction: `redacted = true` means sensitive content was withheld, never replaced with fabrications.
 */
export interface RuntimeArtifact extends EmbeddedArtifact {
  /** Artifact format version (registry entry). */
  version: string;
  /** Whether the collection was truncated (visible prefix is not complete). */
  truncated: boolean;
  /** Whether sensitive payload fields were redacted (never replaced with fabrications). */
  redacted: boolean;
}

/** Execution-scoped correlation for a single runtime event (Issue #67).
 *
 * Mirrors Rust-side `RuntimeEventRef` in `crates/abe-cli/src/workspace.rs`, aligned with
 * `crate::conformance::events::RuntimeEvent` provenance fields.
 */
export interface RuntimeEventRef {
  event_id: string;
  seq: number;
  execution_id: string;
  attempt_id?: string;
  tool_call_id?: string;
  event_time: string;
  observed_at: string;
  persisted_at?: string;
  clock_source?: string;
  parent_span_id?: string;
  span_id?: string;
}

/** Authoritative conformance four-state verdict (Rust-side `ConformanceStatus`, serialized verbatim).
 *
 * The frontend must **not** recompute the verdict from raw events; it renders
 * `status` as decided by the Rust-side `ConformanceEngine` (ABE-ADR-012 decision 7).
 */
/**
 * Authoritative Assurance verdict (Rust-side `ConformanceStatus`, serialized verbatim).
 *
 * The four-state verdict is CONFORMANT / NON_CONFORMANT / PARTIAL / INCONCLUSIVE.
 * TIMEOUT / TOOL_ERROR / UNKNOWN are tool/execution outcomes that must never be
 * rendered as a pass; they are included here so a producer cannot silently fold them
 * into CONFORMANT or a generic "success" state.
 */
export type AssuranceStatus =
  | 'CONFORMANT'
  | 'NON_CONFORMANT'
  | 'PARTIAL'
  | 'INCONCLUSIVE'
  | 'TIMEOUT'
  | 'TOOL_ERROR'
  | 'UNKNOWN';

/** Evidence integrity status (Rust-side `EvidenceIntegrityStatus`, serialized verbatim). */
export type EvidenceIntegrityStatus =
  | 'VERIFIED'
  | 'NOT_EVALUATED'
  | 'FAILED'
  | 'UNKNOWN';

/** A single violation record (Rust-side `Violation`, serialized verbatim). */
export interface AssuranceViolation {
  kind: string;
  description: string;
  event_id?: string | null;
  element_refs: string[];
}

/** A single diagnostic (Rust-side `Diagnostic`, serialized verbatim). */
export interface AssuranceDiagnostic {
  code: string;
  severity: string;
  category: string;
  message: string;
  element_refs?: string[];
  requirement_refs?: string[];
  remediation_hint?: string | null;
}

/** One coverage dimension. Coverage is not a conformance state. */
export interface CoverageDimension {
  evaluated: boolean;
  covered: number | null;
  total: number | null;
  note: string | null;
}

/** The five coverage dimensions required by Issue #69. */
export interface CoverageDimensions {
  projection: CoverageDimension;
  model: CoverageDimension;
  requirement: CoverageDimension;
  runtime: CoverageDimension;
  test: CoverageDimension;
}

/** Authoritative Assurance report (Rust-side `ConformanceReport`, serialized verbatim).
 *
 * The frontend only renders `status`, `evidence_integrity_status`, `violations`,
 * `diagnostics`, `checked_events`, `checked_evidence` and `assurance_note`; it never
 * recomputes the verdict (ABE-ADR-012 decision 7).
 */
export interface AssuranceReport {
  status: AssuranceStatus;
  evidence_integrity_status: EvidenceIntegrityStatus;
  violations: AssuranceViolation[];
  diagnostics: AssuranceDiagnostic[];
  checked_events: number;
  checked_evidence: number;
  assurance_note: string | null;
  /** Optional coverage dimensions; absent means "not evaluated", never a pass. */
  coverage?: CoverageDimensions;
}

/** Root object of the bundle. */
export interface WorkspaceBundle {
  bundle_schema_version: string;
  generator: BundleGenerator;
  read_only: ReadOnlyContract;
  models: WorkspaceModel[];
  comparisons: ModelComparison[];
  runtime_artifacts?: RuntimeArtifact[];
}
