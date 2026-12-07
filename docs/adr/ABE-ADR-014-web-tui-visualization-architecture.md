# ABE-ADR-014 — Web UI 与 TUI 双入口可视化架构

- 状态：**Under Review**（待人工评审签署；签署前不作为正式实现判据）
- 决策主题：可视化子系统采用 Web UI + TUI 双入口，不建设桌面客户端
- 起草日期：2026-12-07
- 上位依据：ABE-ADR-001（Canonical IR 权威性）、ABE-ADR-010（CLI/API 优先）、ABE-ADR-011（原生格式权威、可视化派生）、ABE-ADR-012（Web 前端边界）
- 配套设计：[ABE-VIS-005《Web UI + TUI 双入口架构补充设计 R1.0》](../specifications/ABE-VIS-005_Web_TUI_Visualization_Architecture_R1.0.md)
- 关联规范：[ABE-VIS-001 R1.0](../specifications/ABE-VIS-001_Visualization_Subsystem_Architecture_R1.0.md)

## 1. 背景

ABE-VIS-001 R1.0 §5.1 曾将 Tauri 2 + React + TypeScript 列为桌面 UI 技术栈。但 ABE-ADR-012 后续明确不采纳 Tauri / Electron，采用浏览器访问的 React Web 工作台，并将桌面封装延后为独立决策。现有工作台已经位于 `frontend/visualization-workspace/`，是独立于 Cargo Workspace 的 Web 前端。

本次进一步明确：ABE 不建设桌面客户端。可视化与运维交互以 Web UI 和 TUI 为主，两者共享 Rust 服务端、API、事件模型和权威数据源。该决策消除 VIS-001 §5.1 与 ADR-012 之间的历史技术栈表述偏差，并明确 TUI 的架构位置。

## 2. 决策

### D1 — 双入口，不建设桌面客户端

- 主交互入口为浏览器 Web UI：React + TypeScript。
- 终端交互入口为 TUI：Rust + Ratatui + Crossterm。
- 不建设 Tauri、Electron 或其他桌面容器；不维护独立桌面客户端发行物。
- Web UI 作为静态 Web 应用交付；TUI 作为终端客户端运行。两者均通过统一服务接口访问 ABE 能力。

### D2 — 共享 Rust 后端，不复制领域逻辑

Rust 后端负责模型查询、图视图生成、验证结果读取、执行轨迹查询、Evidence / Provenance 查询、导出和事件分发。Web UI 与 TUI 不得各自实现 Canonical IR 语义、Conformance 判定、覆盖率计算或 Evidence Trust 判定。

优先复用既有 Rust Workspace 与 `abe-api` / `abe-cli` 能力。此 ADR 不授权新增 Cargo crate；若实现确需新增 crate，必须另行提出 ADR 并同步更新 crate 数量、依赖分层和架构门禁。

### D3 — 通信接口

- HTTP REST：项目、模型、图视图、执行记录、验证结果、追溯和导出等请求/响应式查询。
- Server-Sent Events（SSE）：服务端向 Web UI / TUI 推送执行状态、Runtime Event、任务进度和诊断更新。
- WebSocket：不是首期必需项；仅在有明确双向实时交互需求且 SSE 不足以满足时，通过 ADR 或本 ADR 修订引入。
- API 版本、分页、错误语义、身份认证、授权、超时和资源限制由服务端统一定义；客户端不得绕过 API 访问数据库或内部事件总线。

### D4 — 图形技术分工

- Mermaid：MSC / sequence、SDL state、流程图等轻量派生图形表达与静态渲染。
- React Flow：Web UI 的交互式节点画布，承担节点选择、过滤、定位、关系浏览和视图级交互；不成为行为模型事实源。
- ELK.js：复杂图的自动布局，只计算布局信息，不解释或修改模型语义。
- Cytoscape.js：复杂依赖网络、影响分析和关系网络的可选视图引擎，按实际需求后置引入。
- PlantUML：UML 专业图形输出适配器，后置能力。
- Structurizr DSL：C4 架构表达与架构模型输入/输出能力，后置能力。
- SVG / PNG / PDF：文档、报告和审计材料的导出格式。

不得为了“统一图形技术栈”而将所有图形引擎同时纳入首期依赖。引擎选择应由图形类型和实际需求驱动。

### D5 — 交互编辑边界

React Flow 的“交互”首先指只读画布操作：选择、展开、折叠、过滤、定位、布局和导航。不得将画布拖拽、节点增删或边修改直接解释为 Canonical IR 编辑能力。

任何行为语义变更必须回到受控的模型输入/CLI 流程，经过 Schema、语义和一致性验证及必要审批。前端不得写回 Canonical IR，不得自算或改写 Conformance、覆盖率和 Evidence Trust 结论。

### D6 — 事件总线与持久化分离

- Rust 内部事件总线负责进程内事件发布、订阅和分发；其实现不得依赖 SQLite 轮询来模拟实时消息传输。
- API 层负责把允许对外暴露的事件转换为有版本的 SSE 消息。
- SQLite 用于模型元数据、执行索引、事件索引、追溯关系和 Evidence 索引等持久化数据。
- SQLite 不承担实时事件总线、跨节点消息代理或高可用分布式队列职责。
- 事件发生时间、采集时间、事件序号、Execution 关联和来源身份必须保持区分；不得由展示层伪造。

### D7 — 权威性与追溯边界

Canonical IR 和各建模后端的原生格式仍是权威模型资产。Mermaid、React Flow、Cytoscape、PlantUML 和 Structurizr 所产生的图形均按其来源类型标记为原生模型或派生视图，不得混淆。

图形节点和边应尽可能携带稳定标识，并关联 IR 元素、模型工件、Execution、Runtime Event 和 Evidence。派生视图必须保留 `source_ir_digest` 或适用的 `source_facts_digest`。可视化产物不得进入 Contract / Evidence / Conformance 保证链路。

### D8 — 服务部署与客户端边界

Web UI 通过浏览器访问 ABE 服务；TUI 通过同一 API 访问 ABE 服务。服务可在开发者本机或受控主机运行，但桌面 UI 不作为部署单元。首期部署形态不承诺多节点高可用、分布式事件总线或多租户隔离；这些能力须有独立需求和安全设计。

SQLite 适用于本地或单实例持久化场景。若未来需要多实例并发写入或高可用部署，应重新评估存储和事件基础设施，而不是把 SQLite 扩展为消息代理。

## 3. 对既有决策和文档的影响

| 既有内容 | 处置 |
| --- | --- |
| ABE-ADR-011 | 保持有效；Canonical IR / 原生模型权威、图形为派生视图的边界不变 |
| ABE-ADR-012 | 保持其 Web 前端、只读数据面、禁止写回 IR、独立前端 CI 等决策；本 ADR 补充 TUI 与统一服务接口 |
| ABE-VIS-001 R1.0 §5.1 | 其 Tauri 技术栈建议由本 ADR 和 ABE-VIS-005 取代；R1.0 文件保留作为历史版本，不回写历史评审记录 |
| `frontend/visualization-workspace/` | 保持现有 Web UI，不引入桌面运行时；继续遵守只读 bundle 契约 |
| Rust Workspace | 不因本 ADR 自动新增 crate 或改变既有分层 |

## 4. 验收判据（设计约束）

1. 仓库不存在 Tauri / Electron 桌面应用、桌面打包流水线或桌面发行物要求。
2. Web UI 和 TUI 使用同一套版本化 API 契约；不得各自访问 SQLite 或内部事件总线。
3. 领域语义、验证、Conformance、Evidence Trust 和追溯判定只由 Rust 后端权威实现。
4. SSE 断线后客户端能够按 API 契约重新获取状态；事件游标/序号语义需定义，不能假定网络推送绝不丢失。
5. SQLite 持久化与内部事件总线职责分离；持久化失败、事件推送失败和客户端断线须有显式错误语义。
6. React Flow 的交互不能产生未经验证的 Canonical IR 写入。
7. 所有派生图视图保留源摘要、稳定节点标识和语义损失信息（适用时）。
8. Cytoscape.js、PlantUML、Structurizr DSL 不因列入技术雷达而自动成为首期依赖。

## 5. 实施状态

| 项 | 状态 | 证据 |
| --- | --- | --- |
| React Web 工作台 | Existing implementation | `frontend/visualization-workspace/`；其实现状态不代表本 ADR 已签署 |
| Rust CLI / API 基础 | Existing implementation | `crates/abe-cli/`、`crates/abe-api/` |
| Ratatui + Crossterm TUI | Not implemented | 本 ADR 提议能力，尚无实现证据 |
| REST + SSE 统一事件接口 | Partially specified | 现有 API 与事件基础需进一步核验；本 ADR 不声明已完成 |
| SQLite 索引与持久化 | Existing foundation | `crates/abe-storage/`；不代表已覆盖本 ADR 全部数据模型 |
| Web UI / TUI 共享 API 契约测试 | Not implemented | 待后续实施与验证 |
| 图形引擎分阶段接入 | Partially implemented | Mermaid / React Flow / ELK 已有对应基础；其余引擎为后置候选 |

## 6. 风险与缓解

- **双入口能力漂移**：通过共享 API 契约、服务端权威判定和契约测试缓解。
- **SSE 事件丢失或乱序**：定义事件 ID / 序号、重连游标、快照重同步和显式 gap 诊断；不能将实时推送当作审计证据的唯一来源。
- **图形交互越权成为模型编辑**：Web 端保持只读语义；所有行为变更走受控模型验证流程。
- **SQLite 被误用为消息代理**：在模块边界和架构测试中区分 Event Bus 与 Storage。
- **图形引擎依赖膨胀**：按视图类型分阶段引入，未使用的引擎不进入首期依赖。

## 7. 评审记录

- 评审状态：**Under Review**。
- 本文由 Agent 整理为评审材料，未获得人工签署。
- 评审人、结论和日期：留空，须由维护者人工填写。
- 在 Accepted 前，本 ADR 不得作为实现授权或完成声明。

## 8. 签署

| 项 | 值 |
| --- | --- |
| 结论（Accepted / Rejected） | 待人工评审 |
| 评审人署名 | — |
| 日期 | — |
