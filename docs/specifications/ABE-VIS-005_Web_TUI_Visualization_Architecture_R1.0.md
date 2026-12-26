# ABE-VIS-005 — Web UI + TUI 双入口可视化架构补充设计 R1.0

> **历史提案 / 已取代（2026-12-26）：** 本文记录曾提出的 Web UI + TUI 双入口方案，仅供历史追溯，不再作为当前实施依据。维护者已通过 [ABE-ADR-014](../adr/ABE-ADR-014-web-tui-visualization-architecture.md) 确定当前阶段 TUI-only：Web Visualization 不纳入当前阶段交付，现有 Web 前端资产保留但不要求继续开发；不建设 Desktop GUI。CLI 静态导出继续保留。若未来重新考虑 Web UI，须先完成独立范围决策。

| 属性 | 内容 |
| --- | --- |
| 文档编号 / 版本 | ABE-VIS-005 / R1.0 |
| 状态 | **Superseded / Historical**；已由 ABE-ADR-014 TUI-only 决策取代 |
| 日期 | 2026-12-07 |
| 上位依据 | ABE-ADR-001、ABE-ADR-010、ABE-ADR-011、ABE-ADR-012 |
| 关联决策 | [ABE-ADR-014](../adr/ABE-ADR-014-web-tui-visualization-architecture.md) |
| 适用范围 | ABE Web UI、TUI、Rust 服务、图形渲染、事件传输与持久化 |
| 替代范围 | 取代 ABE-VIS-001 R1.0 §5.1 中的 Tauri 桌面技术栈建议；不废止 R1.0 的其他设计内容 |

> 本文是历史架构补充提案，不再定义当前交付范围。若本文与 ABE-ADR-014 的 TUI-only 决策冲突，以 ABE-ADR-014 为准。本文中的 Web UI、双入口、REST/SSE 统一客户端及相关实施阶段均不得视为当前阶段要求。

## 1. 架构目标

采用 **Web-first Visualization + TUI Operations + Rust Unified Backend**：

- Web UI：模型浏览、行为视图、关系分析、执行追踪、验证与 Evidence 展示、文档导出。
- TUI：项目与任务状态、执行进度、Runtime 事件、验证结果、诊断和运维操作。
- Rust Backend：统一承载模型语义、查询、追溯、验证结果、事件分发和持久化。
- 图形引擎：按图形类型提供可替换的派生视图，不成为模型权威数据源。

不建设 Tauri、Electron 或其他桌面容器。浏览器和终端是两种客户端形态，不是两套业务系统。

## 2. 总体架构

```mermaid
flowchart TB
  subgraph Clients["Client Interfaces"]
    WEB["Web UI<br/>React + TypeScript"]
    TUI["TUI<br/>Rust + Ratatui + Crossterm"]
  end

  subgraph Transport["Versioned Service API"]
    REST["HTTP REST API"]
    SSE["SSE Event Stream"]
  end

  subgraph Backend["Rust Unified Backend"]
    MODEL["Model / Visualization Service"]
    TRACE["Execution Trace / Conformance Query"]
    EVIDENCE["Evidence / Provenance Query"]
    EXPORT["Graph / Report Export"]
    DISPATCH["Event Dispatcher"]
    BUS["Internal Event Bus"]
  end

  subgraph Core["ABE Core and Runtime Integration"]
    IR["Canonical IR + Native Model Artifacts"]
    RUNTIME["Runtime Adapter / Collector"]
    VERIFY["Validation / Assurance / Conformance"]
  end

  STORE["SQLite: Metadata / Execution / Evidence Index"]

  WEB --> REST
  WEB --> SSE
  TUI --> REST
  TUI --> SSE
  REST --> MODEL
  REST --> TRACE
  REST --> EVIDENCE
  REST --> EXPORT
  RUNTIME --> BUS
  VERIFY --> STORE
  IR --> MODEL
  BUS --> DISPATCH
  DISPATCH --> SSE
  MODEL --> STORE
  TRACE --> STORE
  EVIDENCE --> STORE
```

**方向约束：** Web UI 与 TUI 只依赖公开 API；内部事件总线仅存在于 Rust 服务边界内；SQLite 由后端数据访问层管理。客户端不得直连 SQLite、读取内部进程内通道或绕过服务端授权。

## 3. 推荐技术栈

| 层次 | 推荐技术 | 职责 | 首期策略 |
| --- | --- | --- | --- |
| Web UI | React + TypeScript + Vite | 浏览器工作台、模型浏览、追溯与报告 | 现有前端延续 |
| TUI | Rust + Ratatui + Crossterm | 终端工作台、任务状态、事件与诊断 | 新增设计能力，待实施 |
| Graph Rendering | Mermaid | MSC / Sequence、SDL State、流程图等派生表达 | 首期保留 |
| Interactive Graph Canvas | React Flow | 节点选择、关系浏览、过滤、定位与视图交互 | Web 端只读交互 |
| Auto Layout | ELK.js | 复杂图布局、层级和边路由 | 按视图需要启用 |
| Relationship Network | Cytoscape.js | 大规模依赖图、影响分析、关系查询 | 后置，按性能评估引入 |
| Professional UML | PlantUML | UML 专业图形生成 | 后置适配器，不作为首期必选依赖 |
| Architecture Modeling | Structurizr DSL | C4 架构表达与视图 | 后置能力 |
| Export | SVG / PNG / PDF | 文档、报告和审计材料 | 通过服务端/专用渲染器实现 |
| Backend | Rust（复用现有 Workspace） | 模型服务、验证查询、事件处理、追溯和导出 | 不因本设计新增 crate |
| API | HTTP REST + SSE | 查询/命令接口与服务端事件推送 | REST + SSE 优先 |
| Internal Event Transport | Rust 内部事件总线 | Runtime Event、执行状态、任务进度的进程内分发 | 与 API 和持久化解耦 |
| Persistence | SQLite | 模型元数据、执行记录索引、事件索引、Evidence / Traceability 索引 | 本地/单实例优先 |

WebSocket 仅在确有双向实时通信需求时评估，不作为默认组件。首期不引入 Kafka、NATS、Redis Streams 等外部消息中间件；如未来出现跨进程或多实例需求，另行评估。

## 4. 客户端职责分工

| 能力 | Web UI | TUI |
| --- | --- | --- |
| Canonical IR / 原生模型浏览 | 完整视图 | 摘要与查询 |
| MSC / SDL / 流程图 | 图形渲染 | 文本或摘要视图 |
| 节点与关系导航 | 主能力 | ID / 关系查询 |
| 图形布局和过滤 | 完整交互 | 参数化过滤 |
| Runtime 事件 | 时间线与关联图 | 实时事件流 |
| 执行追踪 | 交互式轨迹 | 树状/列表视图 |
| Conformance / Evidence | 完整详情与追溯 | 状态、摘要和诊断 |
| 任务与验证状态 | 工作台面板 | 主要操作面 |
| SVG / PNG / PDF 导出 | 下载/预览 | 调用服务端导出命令 |

两端显示的权威状态必须来自同一后端响应；客户端不得自行推导验证结论。

## 5. 图形引擎边界

### 5.1 Mermaid

适合文本化、可版本管理的轻量图形输出。继续作为 ABE 派生视图后端，不承担 Canonical IR 存储、语义验证或执行。

### 5.2 React Flow + ELK.js

React Flow 是 Web 端交互画布；ELK.js 是布局引擎。React Flow 的节点选择、展开、过滤、定位、视图级分组和布局操作属于展示交互，不意味着允许修改行为语义。所有节点必须保留稳定 ID 和 IR / Artifact 引用。

### 5.3 Cytoscape.js

面向高密度关系网络，例如 crate 依赖、模型引用、需求追溯和影响分析。仅当 React Flow 在目标规模下无法满足性能或分析需求时再引入，避免两个图引擎在首期重复承担同一职责。

### 5.4 PlantUML 与 Structurizr DSL

PlantUML 用于专业 UML 输出；Structurizr DSL 用于 C4 架构表达。两者是可选专业后端/交换格式，不应成为所有 ABE 模型的统一权威格式，也不应被误认为首期已实现能力。

## 6. API 与事件模型

### 6.1 REST

REST API 提供项目、模型、图视图、执行、验证、Evidence、追溯和导出查询。涉及状态变更的命令必须由服务端鉴权、授权和审计；只读工作台不应暴露未授权写接口。

### 6.2 SSE

SSE 用于服务端向 Web UI / TUI 推送事件。事件信封至少应包含：

```json
{
  "schema_version": "abe-visualization-event/v1",
  "event_id": "evt-unique-id",
  "sequence": 1042,
  "event_type": "execution.state_changed",
  "occurred_at": "2026-12-07T15:00:00Z",
  "observed_at": "2026-12-07T15:00:01Z",
  "execution_id": "exec-001",
  "source_ref": "runtime-adapter/example",
  "payload": {}
}
```

字段仅为契约草案；最终 Schema 必须由实现与契约测试确定。事件发生时间与采集时间不可混淆。事件 ID / 序号用于去重、排序诊断和断线恢复，不能单独证明事件真实性。

### 6.3 可靠性语义

- SSE 断线重连后，客户端使用事件游标恢复；若游标过期或存在序号缺口，服务端返回明确的 gap / resync 语义，客户端重新获取权威快照。
- 事件推送失败不能被解释为 Runtime 执行失败或成功。
- 持久化失败必须单独报告，不能静默丢弃事件后继续显示完整审计轨迹。
- UI 时间戳仅展示服务端提供的时间字段，不伪造 `clock_source` 或补造 Epoch 时间。
- 实时 UI 展示不自动构成 Evidence；审计结论仍须依赖 Evidence Trust 与 Conformance 的权威验证流程。

## 7. 内部事件总线与 SQLite 边界

**内部事件总线**负责 Rust 服务进程内发布/订阅、异步解耦和事件路由。其接口应抽象为领域事件流，不将具体 UI 框架、SSE 连接或数据库类型泄漏到 Domain / IR。

**SQLite**负责持久化查询数据，例如项目元数据、模型工件索引、Execution 索引、Runtime Event 索引、Evidence 索引、Traceability 关系和事件游标。SQLite 不负责实时消息广播、客户端连接管理或跨实例分布式协调。

如果事件需要持久化后再推送，应由后端明确设计持久化顺序、失败恢复和重放语义；不得假设内存事件总线本身提供 durable delivery。

## 8. 部署拓扑与安全边界

```text
Browser (React Web UI) ----                            +---- HTTPS/HTTP API + SSE ---- Rust ABE Service ---- SQLite
Terminal (ABE TUI) --------/
```

- 开发环境可在本机启动 Rust 服务，浏览器和 TUI 作为独立客户端连接。
- 受控环境可在一台主机部署静态 Web 资产、Rust 服务和 SQLite。
- 本设计不默认承诺公网暴露；部署到非 Loopback 网络时必须采用认证、授权、传输保护和安全配置。
- 浏览器静态资产与 Rust 服务可独立部署，但必须使用兼容的 API Schema 版本。
- 不将数据库文件、运行时凭据或内部事件总线暴露给浏览器。
- SQLite 单实例部署不代表具备多节点 HA、租户隔离或横向扩展能力。

## 9. 非目标

本设计不包含：

1. Tauri / Electron 桌面客户端。
2. Web 端直接编辑或写回 Canonical IR。
3. 在前端重算 Conformance、Evidence Trust 或覆盖率。
4. 首期引入所有候选图形引擎。
5. Kafka / NATS 等分布式消息中间件。
6. 多节点高可用、复杂多租户或跨区域部署。
7. 以实时 UI 事件流替代可验证 Evidence。

## 10. 分阶段实施建议

| 阶段 | 范围 | 退出条件 |
| --- | --- | --- |
| V5-A — Architecture Alignment | ADR-014 评审；VIS-001 技术栈口径同步；API / event schema 草案 | 评审签署；文档无冲突 |
| V5-B — API Contract | REST 查询契约、SSE 事件 Schema、游标与重同步语义 | OpenAPI / JSON Schema、契约测试和负向测试 |
| V5-C — TUI Foundation | Ratatui / Crossterm 终端入口 | 状态、任务、事件、诊断展示；断线与错误状态测试 |
| V5-D — Unified Event Flow | 内部事件总线到 SSE / TUI 客户端 | 重连、去重、乱序、gap、持久化失败测试 |
| V5-E — Visualization Expansion | 按需接入 Cytoscape / PlantUML / Structurizr | 每种引擎有独立适用范围、语义损失声明和成本评估 |

阶段建议不构成实现完成声明；各阶段必须以代码、测试、CI 和独立验收证据更新状态。

## 11. 验收与负向测试

至少覆盖：

- API Schema 不兼容时客户端拒绝或显式降级，不猜测字段。
- SSE 断线、重连、重复事件、乱序事件、事件序号缺口和游标过期。
- Event Bus 发布成功但 SQLite 持久化失败；以及持久化成功但 SSE 推送失败。
- 同一 Execution 的事件不得被错误关联到其他 Execution。
- 前端尝试调用 IR 写入接口时被只读门禁拒绝。
- 客户端不得提交自报 Conformance / Evidence Trust 结论。
- 非 Loopback 服务缺少认证配置时启动策略必须 fail closed（具体策略由 API 安全设计定义）。
- SQLite 文件不可用、锁冲突和损坏时，服务端返回明确错误，不将缺失索引解释为“无记录”。
- TUI 终端尺寸、颜色能力、非交互 CI 环境和用户中断场景。
- Web UI / TUI 对同一事件快照显示一致的权威状态。

## 12. 历史状态与实现声明

本文件记录 2026-12-07 提出的 Web UI + TUI 双入口设计。该方案已于 2026-12-26 被维护者的 TUI-only 产品范围决策取代。当前 Web 工作台目录、Rust CLI/API、Mermaid 派生视图和 SQLite 基础设施属于仓库资产；本文不据此宣称 Ratatui TUI、SSE 统一事件流、跨客户端契约测试或新增图形引擎已实现。

当前阶段的唯一交互式可视化交付目标是 TUI。Web UI 不在当前阶段范围，Desktop GUI 不建设。具体实施判据以 ABE-ADR-014 为准。
