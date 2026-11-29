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

/** A single view. */
export interface WorkspaceView {
  view: string;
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

/** Runtime / Assurance artifacts embedded verbatim. */
export interface EmbeddedArtifact {
  kind: string;
  source_path: string;
  sha256: string;
  payload: unknown;
}

/** Root object of the bundle. */
export interface WorkspaceBundle {
  bundle_schema_version: string;
  generator: BundleGenerator;
  read_only: ReadOnlyContract;
  models: WorkspaceModel[];
  comparisons: ModelComparison[];
  runtime_artifacts?: EmbeddedArtifact[];
}
