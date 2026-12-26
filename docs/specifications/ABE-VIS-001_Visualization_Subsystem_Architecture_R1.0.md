# 《Agent Behavior Engineering（ABE）可视化子系统总体设计方案 R1.0》

> **当前范围说明（2026-12-26）：** 本文保留为历史总体设计基线。当前阶段的交互式可视化界面仅实现 TUI；Web Visualization 不属于当前阶段交付范围，Desktop GUI 不建设。CLI 静态图形导出继续保留。当前产品范围与实现优先级以 [ABE-ADR-014](../adr/ABE-ADR-014-web-tui-visualization-architecture.md) 为准；本文中关于 Web、双入口或桌面 UI 的历史建议不构成当前实施承诺。

| 属性 | 内容 |
| --- | --- |
| 文档编号 / 版本 | ABE-VIS-001 / R1.0 |
| 状态 | 设计基线 / 供评审与分阶段实施 |
| 上位依据 | ABE-ARCH-001《总体架构设计与最终方案》R1.0；ABE-ENG-001《独立项目总体架构、技术选型与工程实施规范》R1.0；ABE-IMPL-001《实施路线图、工程分解与验收方案》R1.0 |
| 关联决策 | [ABE-ADR-011](../adr/ABE-ADR-011-native-formats-and-derived-visualization.md) |
| 适用对象 | ABE 独立仓库开发团队、可视化子系统实现者、集成方 |
| 子系统定位 | ABE 的**派生视图子系统**：消费模型工件、运行事件与验证证据，**不**控制 Agent Runtime 的执行行为 |
| 核心原则 | 一个统一行为模型、多个建模后端、多个可视化视图、一套统一追溯体系 |
| 边界声明 | 本文是**设计方案**，不改变 ABE-ENG-001 R1.0 已冻结的 crate 清单、目录布局与门禁；超出部分标注为后续阶段 |

---

## 1. 建设目标与定位

### 1.1 定位

可视化在 ABE 中是**独立子系统**，而不是「接一个 Mermaid 渲染器」。

子系统名称：**ABE Visualization & Observability System（ABE 可视化与可观测性系统）**。

核心目标：建立覆盖 Agent 工程全生命周期的可视化能力。

| 编号 | 能力 | 内容 | 阶段 |
| --- | --- | --- | --- |
| V01 | 行为设计可视化 | Agent 的架构、交互、状态和工作流 | P0 |
| V02 | 行为模型可视化 | MSC、SDL、Activity、Workflow、状态机 | P0 |
| V03 | 行为执行可视化 | Runtime 实际执行路径、状态变化和事件 | P1 |
| V04 | 行为安全可视化 | Capability、授权决策和外部副作用 | P1 |
| V05 | 行为验证可视化 | 模型验证、测试覆盖和行为偏差 | P1 |
| V06 | 工程追溯可视化 | 需求、Canonical IR、模型、代码、测试和执行证据的关联 | P0 |

### 1.2 与既有基线的关系（重要）

本方案**不得**被理解为对 ABE-ENG-001 R1.0 的基线变更。以下三条是硬约束：

1. **Canonical IR 仍是唯一权威行为语义来源**（ABE-ADR-001）。
   可视化产物恒为 `Projection` 映射，**不得**成为事实来源。
2. **原生格式仍为权威产物**（ABE-ADR-011）。
   MSC / SDL / BPMN 由各自的 `ModelBackend` 产出；Mermaid 是**派生视图**。
3. **可视化不得进入保证链路**（ABE-ENG-001 §7.2、§7.3）。
   Runtime Contract、Evidence Envelope、Conformance 报告只消费原生模型与
   Canonical IR，**不**消费可视化产物。

因此本方案描述的是一个**读取侧**子系统：它把已存在的权威资产
（IR、原生模型、Runtime Event、Evidence）投影成人可读视图，
并在投影过程中保持可追溯。

### 1.3 核心判断

ABE 的可视化系统最终应该能够回答三个问题：

- Agent **应该如何**行动？—— 行为模型（V01 / V02）。
- Agent **实际做了什么**？—— 运行轨迹（V03）。
- Agent 的行为**是否可信**？—— 验证证据（V05 / V06）。

三者结合，才能真正形成从行为设计到运行验证的工程闭环。

---

## 2. 总体架构

### 2.1 分层结构

```mermaid
flowchart TB
    subgraph CORE["ABE Core（权威语义层）"]
        A["Domain Model"]
        B["Canonical IR"]
        C["Agent Runtime"]
        D["Durable Execution"]
        E["Capability Security"]
        F["Assurance Engine"]
    end

    subgraph MODEL["Modeling Subsystem（原生格式，权威产物）"]
        G["MSC Backend"]
        H["SDL Backend"]
        I["Workflow Backend"]
        J["Architecture Backend"]
    end

    subgraph DATA["Visualization Data Layer（只读投影数据）"]
        K["Model Artifact Repository"]
        L["Runtime Event Collector"]
        M["Execution Trace Store"]
        N["Evidence Repository"]
        O["Traceability Index"]
    end

    subgraph VIS["Visualization Subsystem（派生视图）"]
        P["Visualization API"]
        Q["Model Visualization"]
        R["Runtime Visualization"]
        S["Security Visualization"]
        T["Assurance Visualization"]
        U["Comparison Engine"]
    end

    A --> B
    B --> G
    B --> H
    B --> I
    B --> J

    G --> K
    H --> K
    I --> K
    J --> K

    C --> L
    D --> L
    E --> L
    F --> N

    L --> M
    K --> O
    M --> O
    N --> O

    K --> P
    M --> P
    N --> P
    O --> P

    P --> Q
    P --> R
    P --> S
    P --> T
    P --> U
```

**架构边界**：可视化子系统消费模型工件、运行事件和验证证据，
**不直接控制 Agent Runtime 的执行行为**。它没有写入 Runtime 状态的路径。

### 2.2 数据流

1. Canonical IR 经各 Backend 生成**原生模型工件**，存入 Model Artifact Repository。
2. Runtime / Durable Execution / Capability Security 产生**运行事件**，由 Event Collector 采集。
3. Assurance Engine 产生**验证证据**，存入 Evidence Repository。
4. Traceability Index 在工件、轨迹、证据之间建立**追溯索引**。
5. Visualization API 读取上述四类只读数据源，向各视图提供统一查询。
6. 各视图渲染图形；Comparison Engine 对比「设计模型」与「运行轨迹」。

**关键方向性**：所有数据流都是「从权威层流向可视化层」，**不存在反向写入**。

### 2.3 与 ABE 现有 crate 的对应

本方案**不新增** crate。R1.0 阶段复用 `abe-model` 中已定义的契约：

| 本方案组件 | R1.0 落点 | 状态 |
| --- | --- | --- |
| Model Visualization | `abe_model::VisualizationBackend` + `MermaidBackend` | ✅ 已实现 |
| Visualization API | `abe-api`（L7） | 🟡 骨架已实现 |
| Model Artifact Repository | `abe-storage::FileStore` / `SqliteIndex` | 🟡 骨架已实现 |
| Runtime Event Collector | `abe-conformance::trace::RuntimeEventCollector` | ✅ 已实现（VIS Phase 3） |
| Execution Trace Store | `abe-conformance::trace` + `abe-storage::TraceStore` | ✅ 已实现（VIS Phase 3） |
| Evidence Repository | `abe-evidence::EvidenceEnvelope` | ✅ 已实现 |
| Traceability Index | `abe-project::ArtifactGraph` | 🟡 骨架已实现 |
| Comparison Engine | `abe-conformance::ConformanceEngine` | 🟡 骨架已实现 |
| Assurance Visualization | `abe-formal-tla` / `abe-formal-alloy` 的报告 | 🟡 骨架已实现 |

---

## 3. 功能体系设计

可视化子系统划分为六个功能域。

### 3.1 V01 — Architecture Visualization

**展示内容**：ABE 总体架构、Runtime 内部组件结构、crate 与模块依赖、
Agent / Tool / Provider 关系、数据流与控制流、子系统接口与依赖边界。

| 视图 | 内容 |
| --- | --- |
| System View | 系统级总体架构 |
| Component View | 组件和模块内部结构 |
| Dependency View | 依赖方向、循环依赖和耦合关系 |

**已有资产**：`docs/architecture/dependency-direction.md` 与
`crates/abe-core/tests/architecture.rs` 已提供依赖方向的**机器可读事实源**，
Dependency View 应直接消费该结果，而不是重新推导。

### 3.2 V02 — Behavior Model Visualization

ABE 可视化的核心功能。

| 模型 | 展示内容 | 交互功能 | R1.0 状态 |
| --- | --- | --- | --- |
| MSC | 消息、参与者、交互顺序 | 消息定位、路径展开 | ✅ `MermaidBackend` sequence |
| SDL | 状态、事件、转换 | 状态追踪、转换条件查看 | ✅ `MermaidBackend` state |
| Activity | 活动、条件、分支 | 路径浏览 | 🟡 `MermaidBackend` flowchart |
| Workflow | 任务、依赖、并行节点 | 节点展开、依赖分析 | ⬜ |
| UML | 类、组件、时序、状态 | 模型关系浏览 | ⬜ R1.1+ |
| Security Model | 主体、资源、权限 | 授权链路分析 | ⬜ R1.1+ |

**支持的交互**：

- 图形缩放、平移。
- 节点选择与详情面板。
- 节点间关系定位。
- 按 Agent、Task、Capability 过滤。
- 图形与 Canonical IR **双向定位**。
- 模型版本比较。
- Mermaid 源码查看与导出。

> **「双向定位」的准确含义**：图形节点与 IR 节点之间的**导航**。
> 用户编辑 Mermaid 后**不会**自动修改 Canonical IR ——
> 后者必须经过解析、语义检查和变更审批（ABE-ENG-001 §12.3 步骤 5）。
> 可视化层是只读投影，不提供写回权威层的通道。

### 3.3 V03 — Runtime Visualization

**A. Execution Timeline** —— 展示一次 Agent 执行过程的时间线。

```mermaid
flowchart LR
    A["Task Created"] --> B["Agent Started"]
    B --> C["LLM Request"]
    C --> D["Tool Call"]
    D --> E["Capability Check"]
    E --> F["Tool Execution"]
    F --> G["Result Returned"]
    G --> H["Task Completed"]
```

**B. Runtime Sequence** —— 将真实执行事件转换为时序图，展示 Agent、Runtime、
Policy Engine、Tool 和外部 Provider 的交互。

**C. Runtime State** —— 实时展示 Agent、Task、Tool 等对象的状态变化。

**D. Execution Trace** —— 展示执行树：

```
Execution
 ├── Agent Initialization
 ├── Context Preparation
 ├── Model Invocation
 ├── Tool Execution
 │    ├── Capability Validation
 │    ├── Tool Request
 │    └── Tool Response
 ├── Result Processing
 └── Completion
```

每个执行节点建议支持：开始 / 结束时间、持续时间、执行状态、父子 Span 关系、
输入输出摘要、错误与重试次数、关联 Trace ID、对应的设计模型节点。

> **事件时序的正确性要求**：实时事件展示必须区分**事件发生时间**
> 与**采集时间**，并处理**乱序、重复和迟到事件**。
> ABE 已有对应机制：`abe-conformance` 对重复 Evidence ID 做幂等处理
> （诊断码 `ABE-CONF-012`），对无法关联 IR 元素的事件给出 `PARTIAL`
> （`ABE-CONF-011`）。`abe-conformance` 还会从同一批 contract / events / evidence 推导 8 阶段
> provenance 链：链 `Contradiction` 时报告至多 `PARTIAL` 并附 `ABE-CONF-025`；链仅不完整
> （缺 tool_call 绑定 / producer 未绑定）时同样附 `ABE-CONF-025` 但不据此降级。
> 可视化层必须复用这些判定（含 `provenance_verdict` 与 `ABE-CONF-025`），**不得**另起一套。

### 3.4 V04 — Security Visualization

重点解决 Agent 外部副作用和权限边界的可视化。

| 视图 | 主要内容 |
| --- | --- |
| Capability Map | Agent 拥有的能力及其范围 |
| Authorization Flow | 请求、策略评估、授权或拒绝 |
| Trust Boundary | 内部组件与外部系统的信任边界 |
| Side Effect Map | 文件、网络、数据库等外部副作用 |
| Approval Flow | 人工审批、授权确认与撤销 |

```mermaid
flowchart TD
    A["Agent"] --> B["Capability Request"]
    B --> C["Policy Engine"]
    C --> D{"Authorization"}
    D -->|Allow| E["Execute Tool"]
    D -->|Deny| F["Reject Request"]
    E --> G["External Side Effect"]
    G --> H["Audit Evidence"]
```

**强制要求**：每次授权决策必须与实际执行事件关联，
避免仅展示静态权限配置 —— 静态配置图**不是**授权证据。

ABE 侧的责任边界（ABE-ENG-001 §2、§11）：ABE **只声明需要什么** Capability；
签发、校验、撤销由 S4 Security & Governance 负责。可视化层不得越界展示为
「ABE 授予了权限」。

### 3.5 V05 — Assurance Visualization

展示 ABE 的行为可信保证结果。

核心指标：

| 指标 | 定义来源 |
| --- | --- |
| 行为模型完整性 | ABE-IMPL-001 §14 `Model Coverage` |
| 状态转换覆盖率 | 本节公式 |
| 消息交互路径覆盖率 | 同上 |
| 异常路径覆盖率 | 同上 |
| 安全约束验证结果 | `abe-formal-*` 报告 |
| 不变量验证结果 | `abe-formal-*` 报告 |
| 测试通过率 | CI 结果 |
| 需求追溯完整率 | ABE-IMPL-001 §14 `Requirement Traceability` |
| 模型与实现偏差 | Comparison Engine 输出 |

**指标计算口径（强制）**：

所有指标必须具有明确的**计算口径、统计范围和证据来源**。例如状态转换覆盖率：

```
C_transition = (已执行的有效转换数 / 模型定义的有效转换总数) × 100%
```

**禁止的误导**：

- 不能把**图形节点数量**直接当成测试覆盖率。
- 不能把**模型检查通过**等同于实际 Runtime 已经正确 ——
  `UNKNOWN` / `TIMEOUT` / `TOOL_ERROR` 不得映射为通过（ABE-ENG-001 §8.3）。

### 3.6 V06 — Traceability & Comparison

连接其他五个功能域的关键模块。

```mermaid
flowchart TD
    A["Requirement"] --> B["Design Decision"]
    B --> C["Canonical IR"]
    C --> D["Behavior Model"]
    D --> E["Implementation Contract"]
    E --> F["Runtime Trace"]
    F --> G["Test Result"]
    G --> H["Assurance Evidence"]
```

每个对象使用稳定 ID，支持：

- 从需求找到相关行为模型。
- 从行为模型找到实现契约。
- 从实现契约找到运行轨迹。
- 从运行轨迹找到测试和验证证据。
- 对比两个版本的模型变化。
- 定位缺少实现或测试证据的模型节点。

---

## 4. 可视化工作台设计

提供统一的 **ABE Visualization Workspace**，而不是每种图形单独开发一个页面。

### 4.1 布局

```
┌──────────────────────────────────────────────────────────────────┐
│  Project / Agent / Model          Version R1.0    视图切换  导出  │
├──────────────┬───────────────────────────────────┬───────────────┤
│  模型导航     │            模型画布                │  属性 / 追溯   │
│              │                                   │   / 诊断       │
│ Architecture │   Zoom · Fit · Export              │               │
│ MSC Models   │                                   │  Selected     │
│ SDL Models   │   Agent · Policy · Runtime        │  Node         │
│ Workflow     │   Tool Execution                   │               │
│ Security     │                                   │  IR ID        │
│ Runtime      │                                   │  Req ID       │
│ Assurance    │                                   │  Valid. Status│
├──────────────┴───────────────────────────────────┴───────────────┤
│  底部：执行时间线 / 验证结果                                        │
│  Created · Running · Tool Call · Retry · Completed                │
└──────────────────────────────────────────────────────────────────┘
```

（示意布局，不代表最终 UI 设计。模型画布、属性面板和时间线根据当前视图动态切换。）

### 4.2 交互结构

| 区域 | 内容 |
| --- | --- |
| 顶部 | 模型版本、筛选、视图切换、导出 |
| 左侧 | 项目、模型和执行记录导航 |
| 中间 | 图形画布 |
| 右侧 | 节点属性、模型语义、追溯信息 |
| 底部 | 执行时间线、诊断和验证结果 |

### 4.3 两种模式

工作台必须支持：

- **只读模式**（第一阶段默认）：浏览、节点定位、过滤、导出。
- **受控编辑模式**：经审批的变更流程，**不在** R1.0 范围内。

---

## 5. 技术选型

沿用 ABE 的 Rust 核心架构，将模型处理、事件采集、数据存储和 UI 展示分离。

### 5.1 推荐技术栈

| 层次 | 推荐技术 | 职责 |
| --- | --- | --- |
| Desktop UI | Tauri 2 + React + TypeScript | 可视化工作台 |
| 图形渲染 | Mermaid | MSC、SDL、流程图 |
| 交互式图编辑 | React Flow | 节点、边、交互操作 |
| 自动布局 | ELK.js | 复杂模型布局 |
| 关系网络 | Cytoscape.js | 复杂依赖关系 |
| 专业图形输出 | PlantUML | UML 图形 |
| 架构图 | Structurizr DSL | C4 架构表达 |
| 图形导出 | SVG / PNG / PDF | 文档和报告 |
| 后端 | Rust | 模型服务、事件处理、追溯 |
| 事件传输 | 内部事件总线 | Runtime 事件传递 |
| 持久化 | SQLite | 本地模型、执行和证据索引 |

**不建议把所有图形库都集成进第一版。**

第一阶段推荐技术基线：

> **Tauri 2 + React + TypeScript + Mermaid + React Flow + ELK.js + Rust + SQLite。**

### 5.2 Mermaid 与 React Flow 的职责边界

这是必须提前确定的架构问题。

| 能力 | Mermaid | React Flow |
| --- | --- | --- |
| 标准化文本图形描述 | 强 | 弱 |
| Sequence Diagram | 原生支持 | 需要自行实现 |
| State Diagram | 原生支持 | 需要自行实现 |
| Flowchart | 原生支持 | 原生支持节点画布 |
| 节点交互 | 有限 | 强 |
| 复杂节点属性编辑 | 有限 | 强 |
| 自定义节点 | 有限 | 强 |
| 运行时动态更新 | 需重新渲染或更新定义 | 更适合 |
| 图形布局 | 内置 | 配合 ELK.js |

**推荐实现方式**：

- **Mermaid**：负责静态模型渲染和可移植的图形工件。
- **React Flow**：负责交互式架构图、运行时拓扑和节点详情。
- **ELK.js**：负责复杂模型自动布局。
- **不要**强行使用 React Flow 重写 Mermaid 的时序图和状态图渲染能力。

---

## 6. 数据模型设计

可视化不能只保存图形文件，需要建立统一的可视化数据模型。

| 实体 | 核心字段 | 作用 | R1.0 落点 |
| --- | --- | --- | --- |
| VisualizationProject | project_id、version | 项目 | `abe_project::ProjectManifest` |
| ModelArtifact | model_id、model_type、ir_ref | 模型工件 | `abe_model::ModelArtifact` |
| DiagramArtifact | diagram_id、format、content_ref | 图形工件 | `abe_model::ModelArtifact`（`Mermaid` kind） |
| DiagramNode | node_id、ir_element_ref、attributes | 图形节点 | ✅ `abe_model::visualization::DiagramNode`（`node_id` + `ir_element_ref`） |
| DiagramEdge | edge_id、source、target、relation | 图形关系 | ✅ `abe_model::visualization::DiagramEdge` |
| RuntimeTrace | trace_id、execution_id | 执行轨迹 | ✅ `abe_conformance::ExecutionTimeline`（VIS Phase 3） |
| RuntimeEvent | event_id、timestamp、event_type | 运行事件 | ✅ `abe_conformance::RuntimeEvent`（采集记录为 `CollectedEvent`，区分发生/采集时间） |
| Evidence | evidence_id、source_ref、result | 验证证据 | `abe_evidence::EvidenceEnvelope` |
| TraceLink | source_id、target_id、relation | 追溯关系 | `abe_ir::TraceLink` |

### 6.1 统一节点标识

每个模型节点必须有**稳定标识**，而不是依赖 Mermaid 行号或图形位置。

```yaml
node_id: abe.agent.lifecycle.running
node_type: state
model_id: abe.agent.lifecycle
ir_ref: ir.state.agent.running

metadata:
  requirement_id: REQ-AGENT-001
  version: 1.0.0
  source: canonical-ir

visualization:
  renderer: mermaid
  style: default
```

同一个节点可以同时关联：Canonical IR、Mermaid 图形节点、Runtime Event、
测试用例、Assurance Evidence。这样可以实现图形、模型、运行数据之间的统一定位。

> **实现约束**：R1.0 已实现在 `abe_model::ModelArtifact` 上携带
> `source_ir_digest`（源 IR 摘要），这是「派生视图可回溯核对」的最小保证。
> `DiagramNode` / `DiagramEdge` 已随 VIS Phase 1 落地：节点 `node_id` 由 IR 元素引用
> （`kind:id`）或 crate 名派生，**不依赖** Mermaid 行号或图形坐标；IR 派生节点的
> `ir_element_ref` 由 `CanonicalIrPackage::contains_element` 判定可解析性
> （IR 是判据，视图是被告）。

### 6.2 Runtime Event 统一事件契约

```json
{
  "event_id": "evt-001",
  "event_type": "agent.state_changed",
  "timestamp": "2026-11-28T11:00:00Z",
  "trace_id": "trace-001",
  "span_id": "span-001",
  "execution_id": "exec-001",
  "agent_id": "agent-001",
  "model_ref": "abe.agent.lifecycle",
  "ir_node_ref": "ir.state.agent.running",
  "payload": {
    "from_state": "initialized",
    "to_state": "running"
  }
}
```

生产实现还应增加：Schema Version、Tenant / Project Scope、事件序号、
采集时间、数据分类和完整性校验字段。

**数据安全（强制）**：敏感输入、模型上下文、凭据和 Tool 输出
**不能默认完整展示**，应采用脱敏、摘要和访问控制。
ABE 不持有业务系统长期凭据（ABE-ENG-001 §11）。

---

## 7. 关键工程能力：设计模型与运行轨迹关联

建立一个独立的 **Model-to-Runtime Mapping Engine**。

```mermaid
flowchart TD
    A["Canonical IR"] --> B["Model Generator"]
    B --> C["Design Model"]
    C --> D["Node Mapping"]

    E["Runtime Event"] --> F["Trace Processor"]
    F --> G["Runtime Trace"]
    G --> H["Event Mapping"]

    D --> I["Behavior Correlation Engine"]
    H --> I

    I --> J["Expected vs Actual"]
    J --> K["Conformance Analysis"]
    K --> L["Deviation Report"]
```

### 7.1 五种分析结果

| 类型 | 含义 | 与 ABE 四态的关系 |
| --- | --- | --- |
| `Conformant` | 实际行为符合模型 | `ConformanceStatus::Conforming` |
| `Uncovered` | 设计路径尚未被执行覆盖 | ABE 四态中**无对应**（见下） |
| `Unexpected` | 发生模型未定义的行为 | `NonConforming` 的一种 |
| `Violated` | 违反行为约束 | `NonConforming` 的一种 |
| `Inconclusive` | 证据不足，无法判断 | `ConformanceStatus::Inconclusive` |

> **必须特别区分 `Uncovered` 与 `Violated`**：
> 没有执行某条路径**不代表**行为错误。
>
> `Uncovered` 是**覆盖度**问题，不是**符合性**问题。
> ABE 的 Conformance 四态（`CONFORMANT` / `NON_CONFORMANT` / `PARTIAL` /
> `INCONCLUSIVE`）是**符合性**判定，不表达覆盖度。
> 因此本方案将 `Uncovered` 定义为**独立于 Conformance 四态的覆盖度指标**，
> 不把它塞进 `ConformanceReport.status`。
>
> 这一区分必须在实现时保持，否则会重演
> ABE-ENG-001 §17 「验证结论被过度解读 → 虚假安全感」的风险。

### 7.2 对比分析能力

支持三种对比：

1. 设计模型与运行轨迹对比。
2. 模型 R1.0 与 R1.1 版本对比。
3. 两次 Runtime Execution 对比。

用途：行为回归分析、版本变更影响分析、异常行为定位、
测试覆盖缺口分析、Runtime 行为符合性验证。

---

## 8. 非功能需求

| 指标 | 第一阶段建议目标 |
| --- | --- |
| 普通图形首次渲染 | P95 ≤ 2 秒 |
| 图形节点选择响应 | P95 ≤ 100ms |
| 常规模型导航 | P95 ≤ 300ms |
| Runtime 事件展示延迟 | P95 ≤ 1 秒（本地运行） |
| 追溯查询 | P95 ≤ 500ms |
| 大模型图形 | 支持分层、过滤和按需加载 |
| 离线能力 | 核心浏览、渲染和查询完全离线 |
| 数据安全 | 按项目隔离，敏感信息脱敏 |
| 可扩展性 | 支持新增 Renderer 和 Model Backend |

> 以上是初期工程验收目标，**不是未经基准测试的性能承诺**。

---

## 9. 分阶段实施路线

不要一开始就建设完整的实时监控平台。

| 阶段 | 优先级 | 内容 | 验收目标 |
| --- | --- | --- | --- |
| **Phase 1** 静态模型可视化 | P0 | Mermaid Renderer；MSC / SDL / Activity / Workflow 展示；架构图与依赖关系；模型节点属性查看；Canonical IR 节点定位；SVG / PNG / PDF 导出 | 从 Canonical IR 生成模型图形，并能够定位到原始模型对象 |
| **Phase 2** 交互式模型工作台 | P1 | React Flow + ELK.js；节点关系浏览；多模型导航；模型版本比较；追溯关系展示；诊断与验证结果展示 | 建立完整的模型浏览、分析和追溯工作流 |
| **Phase 3** Runtime 动态可视化 | P2 | Runtime Event Collector；Execution Timeline；Runtime Sequence；Agent State Monitor；Tool Invocation Trace；Durable Execution 恢复过程展示 | 能够从真实执行事件重建执行时间线和行为轨迹 |
| **Phase 4** 行为符合性与可信保证可视化 | P3 | Design vs Runtime；Behavior Conformance；Security Violation Analysis；Model Coverage；Assurance Evidence；行为回归与偏差分析 | 建立设计模型、实际运行和验证证据之间的闭环 |

### 9.1 与 ABE 主路线的并行关系

ABE-ENG-001 §13 的推荐顺序是 `E0 → E1 → E2 → E4 → E5 → E3 深化 → E6`，
明确要求「不要因形式化工具集成先行而延迟 IR 和端到端执行契约」。

**本子系统不得打乱该顺序**：

- **Phase 1 / Phase 2** 可与 E1 / E2 并行 —— 它们只消费已存在的 IR 与原生模型。
- **Phase 3** 依赖 E4 / E5 产出的 Runtime Event 与 Evidence 契约，**必须后置**。
- **Phase 4** 依赖 Conformance Engine 的完整实现，**必须后置**。

---

## 10. 首期 PoC

选取一个有代表性的场景，而不是简单的流程图：

> **Agent Tool Invocation with Capability Authorization & Durable Recovery**

场景覆盖：

1. 用户提交任务。
2. Agent 启动。
3. Agent 请求 Capability。
4. Policy Engine 进行授权。
5. Agent 调用 Tool。
6. Tool 执行超时。
7. Durable Execution 保存 Checkpoint。
8. Runtime 恢复执行。
9. Tool 返回结果。
10. Agent 完成任务。

首期应交付：

| 交付物 | 验收内容 |
| --- | --- |
| MSC 模型 | 完整消息交互时序 |
| SDL 模型 | Agent 状态及转换 |
| Workflow 模型 | 执行任务依赖 |
| Mermaid 工件 | 三类模型可视化 |
| Runtime Trace | 实际执行轨迹 |
| Model Mapping | IR 节点与图形节点关联 |
| Comparison | 设计与实际行为对照 |
| Validation Report | 状态、路径和异常验证结果 |

> **与 ABE-ENG-001 §12 首期 PoC 的关系**：
> ABE-ENG-001 的首期 PoC 是 **Bounded Tool Execution Agent**（场景 A），
> 强调「验证 → 契约 → 参考 Runtime → 符合性」。
> 本节的场景是它的**超集**（叠加了 Capability 授权与 Durable 恢复）。
> R1.0 先交付 ABE-ENG-001 §12 的场景 A 作为**最小可运行基线**，
> 本节的扩展场景作为 Phase 3 的验收场景。

---

## 11. 工程架构建议

### 11.1 责任边界（避免职责堆叠）

| 关注点 | 职责 | R1.0 落点 |
| --- | --- | --- |
| 模型生成与模型语义 | 定义模型工件与 IR 映射 | `abe-model` + 各 Backend crate |
| 图形展示 | 渲染派生视图 | `abe-model::visualization` |
| Runtime 事件与轨迹 | 事件契约、轨迹存储 | `abe-conformance` + `abe-storage` |
| 对象关联 | 追溯索引 | `abe-project::ArtifactGraph` |
| 验证与可信保证 | 验证报告、符合性判定 | `abe-formal-*` + `abe-conformance` |

**不要**把这些职责全部堆进一个可视化 Crate。

### 11.2 前端目录（Phase 2 起）

```
frontend/
└── visualization-workspace/
    ├── architecture/
    ├── behavior-model/
    ├── runtime/
    ├── security/
    ├── assurance/
    └── traceability/
```

R1.0 **不建立** `frontend/` 目录：ABE-ENG-001 §5 未定义前端 crate，
§18 首期交付清单也不含 UI。Phase 2 启动时需先补 ADR。

### 11.3 目录调整说明

外部建议中的目录（`abe-modeling/`、`abe-visualization/`、`abe-observability/`、
`abe-traceability/`、`abe-assurance/`、`backends/`、`specifications/`）
与 ABE-ENG-001 §6 已冻结的仓库布局冲突。

**本方案不采纳该目录重构**，理由与 ABE-ADR-011 相同：
ABE-ENG-001 §5 的 crate 清单与 §18 的首期交付清单对 R1.0 是封闭的。
新增 crate 须先走 ADR 评审。

---

## 12. 配套规范文件建议

为使方案可直接进入实施，建议形成以下五份工程规范：

1. 《ABE Visualization & Observability 子系统总体架构设计 R1.0》（本文）
2. 《ABE 多类型行为模型可视化与 Renderer 接口规范 R1.0》
3. 《ABE Runtime Event、Execution Trace 与动态可视化数据规范 R1.0》
4. 《ABE Design Model 与 Runtime Trace 关联及符合性分析规范 R1.0》
5. 《ABE Visualization Workspace UI/UX 设计与交互规范 R1.0》

其中第 2 份的接口部分已在 R1.0 落地为 `abe_model::VisualizationBackend`。

---

## 13. 风险与缓解

| 风险 | 影响 | 缓解 |
| --- | --- | --- |
| 可视化被当作权威模型 | 产生虚假保证 | 类型层面区分 `ModelArtifactKind`；可视化产物恒带 `source_ir_digest`；`is_derived_view` 显式标记 |
| 可视化与原生模型语义漂移 | 审阅者被误导 | `known_semantic_losses` 必填；渲染时打印损失清单；产物可回溯到 IR 摘要核对 |
| `Uncovered` 被误读为 `Violated` | 误判行为错误 | §7.1 明确覆盖度与符合性分离；`Uncovered` 不进入 Conformance 四态 |
| 图形节点数被当作覆盖率 | 指标失真 | §3.5 规定计算口径与证据来源；覆盖率必须以模型元素为分母 |
| 模型检查通过被当作运行正确 | 虚假安全感 | `UNKNOWN` / `TIMEOUT` / `TOOL_ERROR` 不映射为通过；运行时符合性由 Conformance 独立判定 |
| 前端引入过早拖慢主线 | 端到端闭环延迟 | Phase 1 复用既有 CLI 与 Rust 契约；Phase 2 才引入前端，且需先补 ADR |
| 敏感信息经可视化泄露 | 安全事故 | 脱敏 + 摘要 + 访问控制；ABE 不持有长期凭据 |

---

## 14. 实施状态

| 项 | 状态 |
| --- | --- |
| `VisualizationBackend` 契约 | ✅ 已实现 |
| `MermaidBackend`（sequence / state / flowchart / activity / workflow / architecture / dependency） | ✅ 已实现（VIS Phase 1） |
| `ModelArtifactKind::Mermaid` + `source_ir_digest` | ✅ 已实现 |
| `is_derived_view` 显式标记 | ✅ 已实现（描述符 + 产物双层） |
| `known_semantic_losses` 必填 | ✅ 已实现（后端级 + 视图级） |
| `abe visualize` CLI 命令 | ✅ 已实现（`--view` / `--format` / `--json` / `--architecture-root`） |
| 依赖关系视图（复用 architecture 测试结果） | ✅ 已实现（`abe_core::architecture` + `--view architecture,dependency`） |
| `DiagramNode` / `DiagramEdge` 数据类型 | ✅ 已实现（VIS Phase 1，稳定 `node_id` + `ir_element_ref`） |
| 节点级 IR 双向定位 | ✅ 已实现（`DiagramTraceIndex` + `contains_element`） |
| SVG / PNG / PDF 导出 | ✅ 已实现（内置写出器，无外部工具；PNG/PDF 文本限 ASCII） |
| Runtime 事件采集与轨迹存储 | ✅ 已实现（VIS Phase 3：`abe_conformance::trace` + `abe_storage::TraceStore`） |
| Runtime 动态视图（Execution Timeline / Runtime Sequence / Agent State / Tool Trace / Durable Recovery） | ✅ 已实现（VIS Phase 3：`abe_conformance::trace_view` + `abe trace`） |
| Model-to-Runtime Mapping Engine | ⬜ Phase 4 |
| Comparison Engine（五种分析结果） | ⬜ Phase 4 |
| 可视化工作台前端 | ⬜ Phase 2（需先补 ADR） |
| UML / Security Model 视图 | ⬜ R1.1+ |
| 其余四份配套规范 | ✅ 已实现（ABE-VIS-002 Renderer 接口、ABE-VIS-003 Runtime Event/Trace、ABE-VIS-004 Design/Runtime Trace 映射分析、ABE-VIS-005 Workspace UI/UX） |

---

## 15. 结论

ABE 可视化子系统的价值不在于「画出多少张图」，而在于让行为的**设计意图**、
**实际执行**与**可信证据**三者可对照、可定位、可追溯。

第一阶段的实施原则：

> **先完成静态模型、统一节点 ID、模型追溯和基础工作台，
> 再接入 Runtime 动态事件。**

并且始终遵守：Canonical IR 是唯一权威行为语义来源，
原生格式是权威产物，可视化是派生视图。
