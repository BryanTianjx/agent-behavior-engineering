# ABE-VIS-002 — ABE 多类型行为模型可视化与 Renderer 接口规范 R1.0

- 规范编号：ABE-VIS-002
- 标题：ABE 多类型行为模型可视化与 Renderer 接口规范 R1.0
- 状态：设计基线（本文）
- 上位依据：ABE-VIS-001 §5.2、§6.1、§9 Phase 1；ABE-ADR-011 决策 1/4/8/9；ABE-ENG-001 §5/§5.1
- 实现落点：`crates/abe-model/src/visualization/`（`mod.rs`、`mermaid.rs`、`diagram.rs`、`dependency.rs`、`export/`）
- 关联 ADR：ABE-ADR-011（原生格式为权威产物，可视化为派生视图）

## 1. 范围与目的

本规范定义 ABE 可视化子系统的 Renderer 接口契约：`abe_model::VisualizationBackend` trait 及其 Mermaid 实现、图数据类型（`DiagramNode` / `DiagramEdge` / `DiagramArtifact`）、导出格式（Mermaid / SVG / PNG / PDF）、以及 `abe visualize` CLI 的行为。

本规范的核心原则：**可视化为派生视图，绝非事实来源。** 所有图产物均由 Canonical IR 投影而来，必须携带源 IR 摘要与语义损失声明，绝不进入 Contract / Evidence / Conformance 链路（ABE-ADR-011 决策 8/9）。

## 2. 规范引用

- ABE-VIS-001《可视化子系统总体设计方案 R1.0》
- ABE-ADR-011《原生格式与派生可视化》（Accepted）
- ABE-ENG-001《独立项目架构技术工程规范 R1.0》§5（crate 职责）、§5.1（依赖方向）
- Canonical IR Schema（`abe_ir::CanonicalIrPackage`）

## 3. 核心定义

### 3.1 可视化后端契约：`VisualizationBackend`

`VisualizationBackend` 定义在 `crates/abe-model/src/visualization/mod.rs`，是所有可视化后端的统一 trait。后端不解析 IR 语义，仅将 IR 元素投影为图节点与边，并声明语义损失。

后端版本固定为 `0.1.0`（`backend_version`），与转换规则集版本 `DIAGRAM_RULE_SET_VERSION` 独立演进。

### 3.2 视图类型：`ViewKind`

R1.0 支持 7 种视图，每种对应固定的数据源与节点类型：

| 视图 | 值 | 数据源 | 节点类型 |
|------|-----|--------|----------|
| `sequence` | 序列图 | Canonical IR `actors` / `messages` | actor, message |
| `state` | 状态图 | Canonical IR `states` / `transitions` | state, transition |
| `flowchart` | 流程图 | Canonical IR states + actions | state, action |
| `activity` | 活动图 | Canonical IR `actions` + 声明顺序 | action |
| `workflow` | 工作流图 | Canonical IR `workflows` + `actions` | workflow, action |
| `architecture` | 架构图 | `abe_core::architecture` 事实 | crate（按层分组） |
| `dependency` | 依赖图 | `abe_core::architecture` 事实 | crate（平面依赖图） |

架构 / 依赖视图复用 `abe_core::architecture` 的机器可读依赖事实，不依赖 Canonical IR，因此不携带 `source_ir_digest`，而携带 `source_facts_digest`。

### 3.3 节点数据类型：`DiagramNode`

```text
DiagramNode {
    node_id: StableId,              // 稳定节点 ID，由 IR element ref 生成，不依赖 Mermaid 行号/渲染顺序/坐标
    node_type: DiagramNodeType,     // actor / state / transition / action / workflow / interaction / message / crate
    label: String,                  // 可读标签
    ir_element_ref: Option<StableId>, // IR 元素引用，IR-derived 视图恒为 Some
    attributes: BTreeMap<String, String>, // 扩展属性（如 actor_kind、state_kind 等）
}
```

- `node_id` 具有**统一身份**：同一 IR 元素在不同视图中获得相同的 `node_id`，这是“统一节点 ID”的可验证含义。
- `ir_element_ref` 可通过 `CanonicalIrPackage::contains_element` 在 IR 中解析（IR 是仲裁者，视图是被告）。

### 3.4 边数据类型：`DiagramEdge`

```text
DiagramEdge {
    edge_id: StableId,
    source: StableId,               // 引用目标 node_id
    target: StableId,
    relation: DiagramEdgeRelation,  // 依赖 / 调用 / 转换 / 包含 等
    label: Option<String>,
    attributes: BTreeMap<String, String>,
}
```

### 3.5 图工件：`DiagramArtifact`

```text
DiagramArtifact {
    diagram_id: StableId,
    view: ViewKind,
    backend: String,                // 如 "mermaid@0.1.0"
    backend_version: String,
    nodes: Vec<DiagramNode>,
    edges: Vec<DiagramEdge>,
    summary: DiagramSummary,        // 节点/边统计、语义损失清单
    source_ir_digest: Option<Digest>, // IR-derived 视图携带；架构/依赖视图为 None
    source_facts_digest: Option<Digest>, // 架构/依赖视图携带；IR-derived 视图为 None
    is_derived_view: bool,          // 恒为 true
    known_semantic_losses: Vec<String>, // 非空，后端级 + 视图级合并
    rule_set_version: String,       // DIAGRAM_RULE_SET_VERSION
}
```

`known_semantic_losses` 必填且非空，明确声明该视图无法表达的语义维度，绝不静默丢失。

### 3.6 节点类型：`DiagramNodeType`

| 值 | 含义 |
|-----|------|
| `Actor` | 行为参与方 |
| `State` | 行为状态 |
| `Transition` | 状态转换 |
| `Action` | 行为动作 |
| `Workflow` | 工作流容器 |
| `Interaction` | 交互场景 |
| `Message` | 消息 |
| `Crate` | 架构 / 依赖视图中的 crate |

## 4. Mermaid 后端：`MermaidBackend`

`MermaidBackend` 是 R1.0 唯一实现的 `VisualizationBackend`，产出 Mermaid 文本及 SVG / PNG / PDF 导出。

### 4.1 语义损失声明（视图级）

每种视图声明自身无法表达的构造：

- `sequence`：消息顺序按 IR `messages` 声明顺序渲染；IR 未声明跨交互的全序，渲染顺序不构成语义准则；MSC 的 `loop` / `alt` / `par` / `opt` 构造不可表达。
- `state`：初始 / 终结标记 `[*]` 由 state kind 推导，非独立 IR 元素；无声明转换的状态仅作为孤立节点出现，视图不推断隐式转换。
- `flowchart` / `activity` / `workflow`：并行分支、复合状态、时间约束等 Mermaid 无法精确表达的语义。
- `architecture` / `dependency`：依赖方向为静态代码依赖，不等于运行时调用依赖。

### 4.2 后端级语义损失

Mermaid 作为轻量派生视图，不支持完整 MSC 语义、SDL 进程语义、BPMN 补偿等。这些损失在 `known_semantic_losses` 中统一声明，渲染结果不得被视为验证成功的模型证据（ABE-ADR-011）。

## 5. 导出格式

| 格式 | 后缀 | 说明 |
|------|------|------|
| Mermaid | `.mmd` | Mermaid 源文本，可被 Mermaid 渲染器消费 |
| SVG | `.svg` | 矢量图，内置写出器，无外部工具依赖 |
| PNG | `.png` | 位图，文本限 ASCII |
| PDF | `.pdf` | 文档级矢量，文本限 ASCII |

PNG / PDF 的文本限制为 ASCII，非 ASCII 字符会被替换或省略。

## 6. CLI：`abe visualize`

```
abe visualize --ir <canonical-ir.json> --view <kind> --format <fmt> --output <dir>
```

- `--view`：`sequence` / `state` / `flowchart` / `activity` / `workflow` / `architecture` / `dependency` / `all`
- `--format`：`mermaid` / `svg` / `png` / `pdf`，可组合
- `--json`：输出整份 `DiagramArtifact` 的 JSON 序列化（`to_index_json`，`diagram.rs:362`）
- `--architecture-root`：架构 / 依赖视图的 crate 根目录

未指定 `--view` 时渲染所有视图。视图名称未知时直接失败，不进行静默回退。

## 7. 规范符合性要求

1. **派生视图标记**：每个 `DiagramArtifact` 必须 `is_derived_view = true`，且 `known_semantic_losses` 非空。
2. **源摘要透传**：IR-derived 视图必须携带 `source_ir_digest`；架构 / 依赖视图必须携带 `source_facts_digest`。
3. **节点稳定性**：相同 IR 元素必须在不同视图中获得相同的 `node_id`。
4. **IR 双向定位**：每个 IR-derived 节点必须携带 `ir_element_ref`，并可通过 `CanonicalIrPackage::contains_element` 解析。
5. **不入保证链路**：可视化产物不得进入 Contract / Evidence / Conformance 链路，不得作为验证结论的依据。
6. **未知视图失败**：未知视图名称必须直接报错，不得静默回退。
7. **后端封闭**：R1.0 仅实现 `MermaidBackend`，不得新增 `abe-visualization` crate（ABE-ADR-011 决策 3）。

## 8. 实施状态

| 项 | 状态 | 落点 |
|-----|------|------|
| `VisualizationBackend` trait | 已实现 | `crates/abe-model/src/visualization/mod.rs:45` |
| `MermaidBackend`（7 视图） | 已实现 | `crates/abe-model/src/visualization/mermaid.rs` |
| `DiagramNode` / `DiagramEdge` | 已实现 | `crates/abe-model/src/visualization/diagram.rs:96` |
| `DiagramArtifact`（摘要 + 损失声明） | 已实现 | `diagram.rs:271` |
| 节点级 IR 双向定位 | 已实现 | `diagram.rs:211`、`diagram.rs:315` |
| SVG / PNG / PDF 导出 | 已实现 | `crates/abe-model/src/visualization/export/` |
| `abe visualize` CLI | 已实现 | `crates/abe-cli/src/main.rs:299` `run_visualize` |

---\n本规范由 ABE-VIS-001 §12 第 2 份配套规范生成，接口部分已在 R1.0 落地为 `abe_model::VisualizationBackend`。