/**
 * 只读工作台 bundle 的类型（ABE-ADR-012 决策 9，契约 `abe-workspace-bundle/v0.1`）。
 *
 * 这些类型**只描述读取侧**：前端没有任何 `CanonicalIrPackage` 的写入模型，
 * 也不持有 IR Schema 的写入路径（决策 3）。所有字段来自 Rust 侧产物。
 */

/** 只读契约的机器可读复述（ADR-011 决策 1 / VIS-001 §3.2 / ADR-012 决策 3）。 */
export interface ReadOnlyContract {
  authoritative_source: string;
  bundle_role: string;
  writes_back_to_ir: boolean;
  statements: string[];
}

/** 生成器身份。 */
export interface BundleGenerator {
  name: string;
  version: string;
}

/** 图形节点（逐个携带追溯锚点：`node_id` ⇄ `ir_element_ref`）。 */
export interface DiagramNode {
  node_id: string;
  node_type: string;
  label: string;
  ir_element_ref?: string;
  attributes?: Record<string, string>;
}

/** 图形关系。 */
export interface DiagramEdge {
  edge_id: string;
  source: string;
  target: string;
  relation: string;
  label?: string | null;
  ir_element_ref?: string | null;
}

/** 派生视图工件（字段不裁剪，含 `known_semantic_losses`）。 */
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

/** 双向追溯索引。 */
export interface DiagramTraceIndex {
  node_to_element: Record<string, string>;
  element_to_nodes: Record<string, string[]>;
}

/** 视图投影覆盖率（分母为 IR 模型元素，不是图形节点数）。 */
export interface ProjectionCoverage {
  covered_ir_elements: number;
  model_element_total: number;
  percent_basis_points: number | null;
  denominator_basis: string;
  counting_scope: string;
}

/** IR 模型元素普查。 */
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

/** 结构化诊断（Rust 侧原样透传）。 */
export interface Diagnostic {
  code: string;
  severity: string;
  category: string;
  message: string;
  element_refs?: string[];
  requirement_refs?: string[];
  remediation_hint?: string | null;
}

/** Rust 侧验证结果（前端只渲染）。 */
export interface ModelValidation {
  status: string;
  blocking_count: number;
  warning_count: number;
  schema_validation: string;
  diagnostics: Diagnostic[];
}

/** 单个模型（多模型导航的数据面）。 */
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

/** 单个视图。 */
export interface WorkspaceView {
  view: string;
  artifact: DiagramArtifact;
  trace_index: DiagramTraceIndex;
  projection_coverage: ProjectionCoverage;
}

/** 单类元素的普查差异。 */
export interface CensusDelta {
  element_kind: string;
  left: number;
  right: number;
  delta: number;
}

/** 节点标签变化。 */
export interface NodeLabelChange {
  node_id: string;
  left_label: string;
  right_label: string;
}

/** 单视图差异（由 Rust 侧计算）。 */
export interface ViewDiff {
  view: string;
  nodes_added: string[];
  nodes_removed: string[];
  nodes_relabeled: NodeLabelChange[];
  edges_added: string[];
  edges_removed: string[];
}

/** 两个模型的比较结果（由 Rust 侧计算，前端只渲染）。 */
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

/** 原样嵌入的 Runtime / Assurance 产物。 */
export interface EmbeddedArtifact {
  kind: string;
  source_path: string;
  sha256: string;
  payload: unknown;
}

/** bundle 根对象。 */
export interface WorkspaceBundle {
  bundle_schema_version: string;
  generator: BundleGenerator;
  read_only: ReadOnlyContract;
  models: WorkspaceModel[];
  comparisons: ModelComparison[];
  runtime_artifacts?: EmbeddedArtifact[];
}
