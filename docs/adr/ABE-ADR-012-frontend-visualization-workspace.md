# ABE-ADR-012 — 前端 / 可视化工作台的引入决策

- 状态：**Accepted**（已由评审人签署；可作为实现判据）
- 决策主题：引入前端 / 可视化工作台（`frontend/`）及其技术栈与数据边界
- 编号依据：ABE-ENG-001 §16 的决策清单为 ADR-001..010；ADR-011 是清单之外顺延的第一条，
  本 ADR 为顺延的第二条（见 [`docs/adr/README.md`](README.md)「编号约定」）
- 起草日期：2026-11-29
- 上位依据：ABE-VIS-001 R1.0 §4（工作台设计）、§5（技术选型）、§9（分阶段路线）、
  §11.2（前端目录）、§13（风险与缓解）；ABE-ENG-001 R1.0 §4（技术选型）、§5 / §5.1（crate 职责与依赖方向）、
  §6（仓库目录）、§13（实施阶段）、§14（CI 与质量门禁）、§18（首期交付清单）
- 关联决策：ABE-ADR-001（Canonical IR 权威性）、ABE-ADR-005（Backend 插件边界）、
  ABE-ADR-010（先 CLI/API，MCP 后置）、ABE-ADR-011（原生格式为权威产物，可视化为派生视图）
- 评审记录：见 §6

## 1. 背景

### 1.1 触发该决策的问题

`ABE-VIS-001` §9 的 Phase 2「交互式模型工作台」要求：React Flow + ELK.js、节点关系浏览、
多模型导航、模型版本比较、追溯关系展示、诊断与验证结果展示，验收目标是
「建立完整的模型浏览、分析和追溯工作流」。

ABE 当前只有 **CLI + 静态导出**（`abe visualize --format mermaid/svg/png/pdf`）：
这满足 Phase 1（静态模型可视化），但没有交互式浏览的载体。
Phase 2 要落地，就必须回答一个此前被显式推迟的问题 —— **要不要引入前端**。

`ABE-VIS-001` §11.2 原文已把该问题留给 ADR：

> R1.0 **不建立** `frontend/` 目录：ABE-ENG-001 §5 未定义前端 crate，
> §18 首期交付清单也不含 UI。Phase 2 启动时需先补 ADR。

本 ADR 就是这份补充决策。ABE-VIS-02 的验收判据 1（「ADR 已补齐并被评审通过」）
依赖本 ADR 的签署结果。

### 1.2 既有基线约束（逐条给出依据与对本决策的强制含义）

| 约束 | 依据 | 对本决策的强制含义 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| R1.0 crate 清单封闭为 22 个 | ENG-001 §5；机器可读事实 `abe_core::architecture::WORKSPACE_CRATE_COUNT = 22`；门禁 `crates/abe-core/tests/architecture.rs::workspace_has_all_22_crates` | 前端**不得**通过新增 Rust crate 实现 |
| 仓库目录已冻结 | ENG-001 §6：`crates/` `schemas/` `examples/` `fixtures/` `integrations/` `tools/` `docs/` `scripts/` | `frontend/` **不在**清单内 → 需本 ADR 显式授权，并需上位规范增量修订 |
| 依赖方向单向 | ENG-001 §5.1；`docs/architecture/dependency-direction.md`（L0–L7 分层表） | 前端不得被 Domain / IR 反向依赖；不得成为任何 crate 的依赖 |
| 技术选型为 Rust 基线 | ENG-001 §4：主语言 Rust stable、序列化 Serde+JSON、API Axum+OpenAPI（可选）、CLI clap | 引入 TypeScript 工具链属**新增技术栈**，需 ADR 显式授权并严格限定作用域 |
| CI 门禁为 cargo-only | ENG-001 §14；`.github/workflows/ci.yml`（fmt / clippy / build / test / audit / schema fixtures） | 前端构建不得污染 Rust 门禁，需独立 job 与路径过滤 |
| 首期交付清单不含 UI | ENG-001 §18：「扩展 … GUI」列为「后续」 | 前端只能落在 Phase 2，**不得**进入 R1.0 交付承诺 |
| 可视化为派生视图 | ADR-011 决策 1、4、8、9 | 前端不得成为事实源；不得进入 Contract / Evidence / Conformance 链路 |
| Canonical IR 为唯一权威行为语义 | ADR-001 决策 1、2 | 前端不得写回 IR |
| 接口优先级：先 CLI/API | ADR-010 | Phase 2 的数据通路优先复用 CLI 产物，而非先建服务端 |

### 1.3 现状（实测）

| 事实 | 实测证据 |
| --- | --- |
| 工作区 22 个 crate，无 `frontend/` `web/` `ui/` `apps/` | `ls crates \| wc -l` → `22`；`ls -d frontend web ui apps` → 四个路径均 `No such file or directory` |
| `abe visualize` 已实现，输出 `DiagramArtifact` | |  | — | — | — | — |
| `--json` 输出整份图工件（节点 + 边 + 摘要 + 损失清单） | `DiagramArtifact::to_index_json`（`crates/abe-model/src/visualization/diagram.rs:362`）序列化结构体本身 |
| 节点已带稳定 ID 与 IR 引用 | `DiagramNode { node_id, node_type, label, ir_element_ref, attributes }`（`diagram.rs:96`） |
| 节点级 IR 双向定位已实现 | |  | — | — | — | — |
| 视图携带源摘要与派生标记 | `source_ir_digest` / `source_facts_digest` / `is_derived_view` / `known_semantic_losses`（`diagram.rs:271`） |
| `abe-api` 已有 REST 路由，但**无**可视化端点 | `crates/abe-api/src/routes.rs:31-36`：`/v1/projects`、`/v1/projects/{id}/validate`、`/v1/projects/{id}/contracts`、`/v1/conformance/checks`、`/v1/jobs/{job_id}`、`/health` |
| 仓库无 Node / JS 工具链 | 无 `package.json`；`.github/workflows/` 仅 `ci.yml`（cargo） |

实测输出（2026-11-29，worktree `abe/t_adr012`，`cargo build -p abe-cli` 后执行）：

```text
$ ./target/debug/abe visualize --ir examples/tool-agent/canonical-ir.json \
    --view sequence --json --output /tmp/abe-adr012-check
visualization backend mermaid@0.1.0 (derived view, not authoritative)
  semantic loss: MSC loop / alt / par / opt constructs are not representable
  sequence view: 3 node(s), 2 edge(s), derived=true
  wrote /tmp/abe-adr012-check/tool-agent.sequence.mmd (mermaid)
{ "diagram_id": "diagram:mermaid:sequence:project:tool-agent", "view": "sequence",
  "nodes": [ { "node_id": "actor:user", "node_type": "actor", "label": "User",
               "ir_element_ref": "actor:user", "attributes": { "actor_kind": "user" } }, ... ],
  ... "content_digest": "743440ec…e9eb",
      "source_ir_digest": "0a742c99…8aa4", "is_derived_view": true, ... }

$ ./target/debug/abe visualize --ir examples/tool-agent/canonical-ir.json \
    --view sequence --format svg,png,pdf --output /tmp/abe-adr012-check
  wrote tool-agent.sequence.svg (svg, 1983 bytes, digest c67dba0c…4deb)
  wrote tool-agent.sequence.png (png, 324928 bytes, digest 64bb12b5…3523)
  wrote tool-agent.sequence.pdf (pdf, 1565 bytes, digest 6f393b29…7bd20)

$ cargo test -p abe-core --test architecture
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

**结论性事实**：Rust 侧已经具备「可被前端直接消费的只读数据面」——
`abe visualize --json` 输出的 `DiagramArtifact` 已包含节点、边、`node_id` ⇄ `ir_element_ref`、
`source_ir_digest`。因此 Phase 2 的前端**不需要** Rust 侧新增语义，只需要一个渲染与导航载体。

## 2. 评估

评估四个候选方案，逐条列出与既有基线的**冲突点**与**处置结论**。

### 2.1 方案 A — React Flow + ELK.js 前端（VIS-001 §9 Phase 2 推荐技术基线）

| 冲突点 | 依据 | 处置 |
| --- | --- | --- |
| 仓库目录已冻结，清单内无 `frontend/` | ENG-001 §6 | **采纳并显式授权**：只新增一个目录 `frontend/visualization-workspace/`；同时提出对 §6 的增量修订要求（并入 ENG-001 R1.1，见决策 10） |
| 22 个 crate 封闭 + 架构门禁硬编码 22 | ENG-001 §5；`WORKSPACE_CRATE_COUNT`；`architecture.rs` 门禁 | **前端不作为 Cargo crate**：不加入 `[workspace] members`，不新增 Rust crate；§5 与门禁保持不变（决策 2 给出复跑判据） |
| 技术选型为 Rust-only | ENG-001 §4 | **限定范围授权**：TypeScript 只允许存在于 `frontend/` 内；任何 `crates/**` 不得出现前端依赖或前端源码 |
| VIS-001 §5.1 推荐 Tauri 2 桌面壳 | | **不采纳 Tauri**：改用浏览器 + 静态站点分发；桌面封装延后，且重启需另立 ADR | — | — | — | — |
| CI 为 cargo-only 门禁 | ENG-001 §14；`ci.yml` | **新增独立前端 job**（`paths: frontend/**` 过滤），与 Rust job 并行；Rust 门禁仍是合入的必要条件，不被前端替代也不被前端放宽 |
| §18 首期交付不含 UI | ENG-001 §18（GUI 列为「后续」） | **不进入 R1.0 交付**：限定为 Phase 2，且本 ADR 签署前不得创建目录 |
| 交互式前端天然要展示「判定/覆盖率」类结论 | ADR-011 决策 4、8、9；ENG-001 §7.2 / §7.3 | **前端只渲染、不自算**：Conformance 状态、覆盖率、证据等级一律逐字取自 Rust 产物（决策 7） |

**结论：采纳**（按上表 7 条处置约束），作为 Phase 2 主路径。

### 2.2 方案 B — Rust 内嵌 Web UI（egui / leptos）

| 冲突点 | 依据 | 处置 |
| --- | --- | --- |
| 需新增 Rust crate（如 `abe-ui` / `abe-web`） | | **不采纳**：不新增 crate | — | — | — | — |
| 需为 UI 引入 `egui` / `leptos` / `wasm-bindgen` 等大依赖面进入 Cargo 依赖树 | | **不采纳**：依赖面与 R1.0 交付无关 | — | — | — | — |
| egui 为原生窗口，无法产出可共享、可远程浏览的 Web 工作台 | | **不采纳**：不满足 Phase 2 的交互形态 | — | — | — | — |
| leptos 走 wasm32 + 端到端 Rust 前端，与 VIS-001 §5.2 的 Mermaid / React Flow 职责分工无对应实现 | | **不采纳**：需重写 VIS-001 的技术基线 | — | — | — | — |
| 与「单一 Rust 二进制自带 UI」的分发诉求相符 | — | 记录为**未采纳但有价值**的方向：若未来要走此路，须另立 ADR，明确新增 crate 的分层（它只能位于 L7，且 Domain / IR 不得依赖它），并同步修改 `CRATE_LAYERS` 与 `WORKSPACE_CRATE_COUNT` |

**结论：不采纳。** 该方案需要一条**新基线**（ENG-001 §5 增 crate、§5.1 增分层），本 ADR 不提供。

### 2.3 方案 C — 不引入前端：CLI + 静态导出（SVG / PNG / PDF）

| 冲突点 | 依据 | 处置 |
| --- | --- | --- |
| 静态文件无法提供节点关系浏览、多模型导航、版本比较、追溯跳转 | VIS-001 §9 Phase 2 验收目标 | **不足以覆盖 Phase 2**，不作为 Phase 2 载体 |
| 与 §18 首期交付、ADR-011 决策 1（派生视图）、§4 选型完全一致 | | **保留为 R1.0 交付形态**（现状，已实现），不因引入前端而废弃 | — | — | — | — |
| 审阅者只能肉眼对照图与 IR，无法定位到元素 | — | 部分缓解已存在：`abe visualize --json` + `DiagramTraceIndex` 提供 `node_id` ⇄ `ir_element_ref` |

**结论：保留为现状与兜底形态，不采纳为 Phase 2 方案。** 两者是补充关系而非替代关系：
前端缺失或构建失败时，CLI + 静态导出链路必须仍然可用、且是唯一权威的产物来源。

### 2.4 方案 D — WASM：把现有 Rust 可视化层编译到浏览器

| 冲突点 | 依据 | 处置 |
| --- | --- | --- |
| `abe-model::visualization` 产出 **Mermaid 文本 + 静态导出**，不产出带布局坐标的可交互图模型；交互仍要 React Flow / ELK.js | | **单靠 WASM 不能覆盖 Phase 2**，不采纳为主路径 | — | — | — | — |
| 为 wasm32 目标需给 L2 crate 增加条件依赖（`wasm-bindgen` 等），扩大 L2 依赖面并让 `cargo build --workspace --locked` 的目标矩阵复杂化 | | **不采纳（当前）**：R1.0 不引入 wasm 目标 | — | — | — | — |
| 无后端离线运行是真实收益（无需 CLI / 服务即可在浏览器内看模型） | | **延后至 R1.1+**，前提：只读 bundle 契约（决策 9）已冻结稳定；届时若需按 target 条件编译，须另立 ADR | — | — | — | — |

**结论：延后（R1.1+），不采纳为 Phase 2 主路径。**

### 2.5 方案对比汇总

| 方案 | 覆盖 VIS-001 Phase 2 | 违反基线（未处置前） | 对 §5 crate 的影响 | 处置 |
| --- | --- | --- | --- | --- |
| A — React Flow + ELK.js | 是 | §6 目录、§4 选型、§14 CI、§18 交付（共 4 处） | 无（非 Cargo 资产） | **采纳**（附 7 条约束） |
| B — Rust 内嵌 Web UI | | §5 crate 清单、§5.1 分层、§4 选型 | 需 +1 crate | 不采纳 | — | — | — | — |
| C — CLI + 静态导出 | 否 | 无 | 无 | 保留为现状/兜底 |
| D — WASM | | §5.1 L2 依赖面、§14 目标矩阵 | 需 crate 或 feature 分支 | 延后 R1.1+ | — | — | — | — |

## 3. 决策

以下条目均为**可执行判据**，下游实现可直接翻译为「可做 / 不可做」。

### 决策 1 — 允许且仅允许一个前端目录

- **可做**：在 `frontend/visualization-workspace/` 下放置 TypeScript / React 源码、`package.json`、
  锁文件、构建配置与静态资源。
- **不可做**：创建 `web/` `ui/` `apps/`；创建 `frontend/<第二个子目录>`；把前端源码放进
  `crates/` `tools/` `integrations/` `examples/`。
- **判据（可复跑）**：`ls -d frontend/*` 输出恰好一个条目；
  `grep -rn "frontend" Cargo.toml` 无输出（前端不在 workspace members 内）。

### 决策 2 — 前端不作为 Cargo crate，不新增任何 Rust crate

- **不可做**：把前端加入 `[workspace] members`；为前端新增 `abe-web` / `abe-ui` /
  `abe-server` 等 crate；修改 `WORKSPACE_CRATE_COUNT`；修改 `CRATE_LAYERS` 以容纳 UI crate。
- **允许的 Rust 侧改动**：仅为导出只读 bundle 而在既有 `abe-cli` / `abe-model` 中增加
  序列化与子命令，**不新增 crate、不新增第二个 binary**。
- **判据（可复跑）**：`ls crates | wc -l` → `22`；
  `cargo test -p abe-core --test architecture` 全绿（含 `workspace_has_all_22_crates`、
  `every_crate_is_registered_in_the_layer_table`）。
- **若确需 Rust 侧服务**（如 `abe serve`）：必须另立 ADR，且该 ADR 须同时更新
  `crates/abe-core/src/architecture.rs` 的 `CRATE_LAYERS` / `WORKSPACE_CRATE_COUNT`、
  `docs/architecture/dependency-direction.md` 分层表与 `architecture.rs` 门禁测试；
  依赖方向只能是「服务 crate 位于 L7，依赖 L0–L7；Domain / IR 不得依赖它」。
  **本 ADR 不授权任何新 crate。**

### 决策 3 — 前端不得写回 Canonical IR（禁止性判据）

- **不可做**：前端不得解析、编辑、生成或提交 `CanonicalIrPackage`；不得调用任何写 IR 的接口；
  不得持有 IR Schema 的写入路径；不得在 bundle 之外维护「前端侧模型状态」并回灌 IR。
- **唯一合法数据流**：`Canonical IR`（Rust）→ 只读 JSON bundle → 前端（渲染 / 导航 / 筛选 / 导出）。
  方向单向，前端是叶子节点。
- **一致性**：ABE-ADR-001 决策 1、2（IR 唯一权威）；ABE-ADR-011 决策 1（原生格式与 IR 为权威，
  可视化为派生视图）。
- **可被下游直接翻译的判据（可复跑）**：
  1. `grep -rnE "CanonicalIrPackage|IrPackage" frontend/ --include=*.ts --include=*.tsx`
     命中只允许是读取侧类型别名或注释，不得出现写方法；
  2. `grep -rnE 'method: *(POST|PUT|PATCH|DELETE)' frontend/ --include=*.ts --include=*.tsx`
     结果为空（Phase 2 只读，不存在写请求）；
  3. bundle 文件必须携带 `source_ir_digest`，且前端 UI 必须显示该摘要
     （可用组件快照测试断言该文本存在）。
- **用户编辑意图的合法路径**：前端只能把编辑意图转成 CLI 动作
  （`abe validate` / `abe model generate`），由 CLI 重写 IR 并走评审。
  「受控编辑模式」不在本 ADR 范围（VIS-001 §4.3 明确不在 R1.0 范围）。

### 决策 4 — 技术栈冻结

- **采纳**：TypeScript + React + Vite + React Flow + ELK.js。
- **Mermaid**：继续由 Rust 侧 `abe visualize` 产出文本/图工件，前端不复刻 Mermaid 渲染
  （VIS-001 §5.2「不要强行用 React Flow 重写 Mermaid 的时序图与状态图」）。
- **不采用**：Tauri 2 桌面壳（见 2.1 冲突点 4）；Cytoscape.js / PlantUML / Structurizr
  不进入 v1（VIS-001 §5.1「不建议把所有图形库都集成进第一版」）。
- **判据**：`frontend/visualization-workspace/package.json` 的 `dependencies` 只含上述集合
  及其 React 必需项；新增图形库须先修订本 ADR。

### 决策 5 — 构建与分发

- **构建**：只在 `frontend/visualization-workspace/` 内执行（`npm ci && npm run build`），
  产物为静态站点 `dist/`，**不入库**（`.gitignore` 覆盖）。
- **CI**：新增独立 job（`paths: frontend/**` 过滤），内容为 `tsc --noEmit` + `vite build`；
  与 Rust job 并行，**不替代、不放宽** Rust 门禁；Rust 门禁仍是合入的必要条件。
- **分发**：静态站点归档作为 release 附件（`abe-workspace-<version>.tar.gz`），
  **不是** Cargo 产物，**不进入** `cargo install` 路径。
- **运行环境**：Node LTS + 锁文件；不得依赖运行时 CDN；构建与运行均须离线可复现
  （ENG-001 §6「外部工具安装方式应可复现」的同口径要求）。
- **判据**：CI 配置中存在仅作用于 `frontend/**` 的 job；`git ls-files frontend` 不含 `dist/`
  与 `node_modules/`。

### 决策 6 — 依赖引入策略

- 前端依赖只进 `package.json` + 锁文件，**不进** `Cargo.toml`；Rust 侧不得为前端新增依赖。
- 许可证必须与 Apache-2.0 兼容；前端依赖纳入发布 SBOM（ENG-001 §14「发布：生成 SBOM」）。
- 版本锁定；升级须在 PR 中附 bundle 兼容性说明（是否影响决策 9 的契约版本）。
- 审计：前端 job 内含依赖审计（`npm audit --omit=dev` 或等价命令）。
- **判据**：`frontend/` 内存在锁文件；release 流程的 SBOM 清单包含前端依赖条目。

### 决策 7 — 前端不进入保证链路，也不得自造判定

- **不可做**：前端不得计算或改写 Conformance 状态、覆盖率、Evidence 可信级别；
  不得以图形节点数当作覆盖率；不得把 `UNKNOWN` / `TIMEOUT` / `TOOL_ERROR` 映射为通过；
  不得把前端产出的任何内容写入 Contract / Evidence / Conformance。
- **可做**：逐字渲染 Rust 产物中的判定字段，并在界面上标明来源与版本。
- **依据**：ADR-011 决策 4、8、9；ENG-001 §7.2、§7.3、§17「验证结论被过度解读」。

### 决策 8 — 追溯锚点必须透传

- 每个可选节点必须携带 `node_id` 与 `ir_element_ref`（IR 派生视图恒为 `Some`）；
  每个视图必须携带 `source_ir_digest`（IR 派生）或 `source_facts_digest`（架构 / 依赖视图）；
  前端**不得**自行生成或重编 `node_id`。
- **判据**：前端 bundle 中 `nodes[].node_id` 的集合与 `abe visualize --json` 输出的集合相等
  （可用一致性/快照测试断言）。

### 决策 9 — 只读 bundle 契约版本化

- 只读 bundle 的 schema 版本固定为 `abe-workspace-bundle/v0.1`，字段**取自**既有
  `DiagramArtifact`（`diagram.rs:271`），不新增语义、不裁剪 `known_semantic_losses`。
- 破坏性变更须升版本并保留旧版本读取路径
  （与 [`docs/architecture/versioning-and-migration-policy.md`](../architecture/versioning-and-migration-policy.md) 一致）。
- **判据**：bundle 根对象含 `bundle_schema_version` 字段；无该字段的 bundle 前端必须拒绝加载
  （不得静默降级）。

### 决策 10 — 阶段门与生效条件

- 本 ADR 未获 `Accepted` 前，**不得创建** `frontend/` 目录（VIS-001 §11.2 原文要求）。
- ABE-VIS-02 的判据 1（「ADR 已补齐并被评审通过」）以本 ADR 的签署结果为前提。
- 本 ADR 对 ENG-001 §6 / §18 属**增量扩展**：需在 ENG-001 R1.1 修订时并入正文
  （§6 增 `frontend/` 条目、§18 增「前端工作台（Phase 2）」一行）。
  **R1.1 发布前以本 ADR 为授权依据，不得据本 ADR 修改规范正文**；R1.1 发布后以修订后的规范为准。
- 若评审人要求先修订 ENG-001 再签署，本 ADR 转 `Blocked`，不得跳过。

## 4. 后果

### 4.1 正面收益

- VIS-001 Phase 2 的交互式工作台有了可执行的决策依据与明确边界，实施不再依赖口头约定。
- Rust 侧仍是唯一产物来源：前端只消费 `DiagramArtifact`，因此前端**可替换**——
  换掉 React 不影响任何 Rust 契约（决策 3、8、9）。
- 不新增 crate、不改分层：`cargo test -p abe-core --test architecture` 继续作为
  §5 / §5.1 的硬约束，架构不会因引入 UI 而松动。
- 只读 bundle 一份数据面服务三种消费方式：浏览器工作台、命令行 `--json` 的人工追溯核对、
  未来的 WASM 离线模式（2.4 已延后，但契约先冻结，后路不被堵死）。

### 4.2 代价

- 引入第二套工具链（Node + npm 锁文件 + TS），CI 从一个 job 族变成两个，维护面扩大。
- 前端产物需要独立的版本与分发渠道（release 附件），与 Cargo release 并行。
- 只读 bundle 成为**新的对外契约**，需要版本化、快照测试与兼容性说明（决策 9）。
- 决策 10 使 ENG-001 §6 / §18 存在「规范滞后于 ADR」的窗口期，窗口期内靠 ADR 授权，
  需要 R1.1 修订来收口。

### 4.3 风险与缓解

| 风险 | 影响 | 缓解（对应决策） |
| --- | --- | --- |
| 前端演变为「第二事实源」，出现前端口径的模型状态 | 语义分叉、审阅结论不可裁定 | 单向数据流 + 禁止写回 IR（决策 3）；追溯锚点透传（决策 8）；bundle 契约版本化（决策 9） |
| 前端把判定/覆盖率算错或做过解读 | 虚假安全感（ENG-001 §17） | 前端只渲染 Rust 判定，禁止自算（决策 7） |
| Node 依赖供应链与许可证风险 | 供应链攻击、分发合规问题 | 锁文件 + 依赖审计 + SBOM（决策 6）；禁止运行时 CDN（决策 5） |
| 双工具链拖慢主线、Rust 门禁被前端噪音干扰 | 端到端闭环延迟（VIS-001 §13 同名风险） | 前端 job 路径过滤且与 Rust 门禁并行（决策 5）；前端缺失时 CLI 链路仍可用（2.3） |
| 前端目录失控（`web/` `ui/` `apps/` 并行出现） | §6 布局事实分裂、构建入口歧义 | 只允许一个路径（决策 1）+ CI 路径守卫 |
| bundle 契约漂移导致前端静默错渲染 | 图上结论与 IR 不一致 | 契约版本号必填、无版本拒绝加载（决策 9）+ 节点集合一致性测试（决策 8） |
| 未签署即开工 | 治理失序：无判据的实现无法验收 | 决策 10：签署前不得建目录；实现先于评审时须在评审记录中显式标注并由评审人确认是否追认（`adr-process.md`「状态与签署」） |

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| `abe visualize`（mermaid / svg / png / pdf） | Implemented | `crates/abe-cli/src/main.rs:299` `run_visualize`；`crates/abe-model/src/visualization/export/` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 视图种类（sequence / state / flowchart / activity / workflow / architecture / dependency） | Implemented | `crates/abe-model/src/visualization/mod.rs:45` `ViewKind` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| `DiagramNode` / `DiagramEdge`（`node_id` + `ir_element_ref`） | Implemented | `crates/abe-model/src/visualization/diagram.rs:96` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| `DiagramArtifact`（`source_ir_digest` / `source_facts_digest` / `is_derived_view` / `known_semantic_losses`） | Implemented | `diagram.rs:271` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| `DiagramTraceIndex`（节点级 IR 定位） | Implemented | `diagram.rs:211`、`diagram.rs:315` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| `abe visualize --json`（只读图工件序列化） | Implemented | `diagram.rs:362` `to_index_json`；`main.rs` `--json` 分支 | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 架构 / 依赖视图复用机器可读依赖事实 | Implemented | `abe_core::architecture` + `--architecture-root` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 22 个 crate 与分层门禁 | Implemented | `abe_core::architecture::WORKSPACE_CRATE_COUNT = 22`；`crates/abe-core/tests/architecture.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| `frontend/visualization-workspace/` 目录 | Implemented | `frontend/visualization-workspace/`（React Flow + ELK.js 工作台） | 5c955a5 | — | — | — |
| 只读 bundle 契约 `abe-workspace-bundle/v0.1` | Implemented | `crates/abe-cli/src/workspace.rs:24` `BUNDLE_SCHEMA_VERSION` | 5c955a5 | — | — | — |
| React Flow + ELK.js 工作台 | Implemented | `frontend/visualization-workspace/src/`（App.tsx、bundle.ts、types.ts、layout.ts、components/） | 5c955a5 | — | — | — |
| 前端 CI job（`paths: frontend/**`） | Implemented | `.github/workflows/frontend.yml`（typecheck / test / check:read-only / vite build / npm audit） | 5c955a5 | .github/workflows/frontend.yml | — | — |
| Tauri 2 桌面壳 | | — | — | — | — | — |
| WASM 离线模式 | | — | — | — | — | — |
| 受控编辑模式（前端写回 IR） | **不在范围**（VIS-001 §4.3；现由决策 3 禁止） | — |
| ENG-001 §6 / §18 的增量修订 | | — | — | — | — | — |

## 6. 评审记录

### 6.1 评审范围与依据

- 评审对象：本 ADR §3 的 10 条决策，以及 §2 对 4 个候选方案的冲突处置。
- 评审判据：[`docs/guides/adr-process.md`](../guides/adr-process.md)「评审判据」四条。
- 证据来源：仓库实测（`crates/abe-model/src/visualization/`、`crates/abe-cli/src/main.rs`、
  `crates/abe-api/src/routes.rs`、`crates/abe-core/src/architecture.rs`、
  `crates/abe-core/tests/architecture.rs`、`.github/workflows/ci.yml`、`Cargo.toml`）；
  ABE-ENG-001 R1.0 §4 / §5 / §5.1 / §6 / §13 / §14 / §18；ABE-VIS-001 R1.0 §4 / §5 / §9 / §11.2 / §13。

### 6.2 评审判据核对

| 判据（`adr-process.md`） | 核对结果 | 说明 |
| --- | --- | --- |
| 冲突点被**显式列出**并给出处置结论（采纳 / 不采纳 / 延后 + 原因） | | §2.1–§2.4 每个方案均为「冲突点 / 依据 / 处置」三列表；处置用词统一为采纳 / 不采纳 / 保留 / 延后，并给原因（§2.1 7 条、§2.2 5 条、§2.3 3 条、§2.4 4 条） | — | — | — | — |
| 不采纳的方案说明了**为什么不违反**既有基线，或说明需要哪条新基线 | | 方案 B：需新基线（§5 增 crate + §5.1 增分层，须另立 ADR）；方案 C：不违反任何基线，且与 §18 一致，故保留；方案 D：当前不违反，因不引入 wasm 目标；延后条件写在 2.4 第 3 行 | — | — | — | — |
| 决策条目可被下游实现直接翻译成「可做 / 不可做」的判据 | ✅ | §3 每条决策分「可做 / 不可做 / 判据（可复跑）」；禁止性判据为决策 3（前端不得写回 Canonical IR），与本 ADR 关联的 ADR-001 决策 1 及 ADR-011 决策 1 一致（IR 为唯一权威，可视化为派生视图）。该条已给出 3 条可 `grep` 的检查命令与「编辑意图只转 CLI 动作」的替代路径 |
| 后果一节包含至少一条风险及其缓解手段 | ✅ | §4.3 列出 7 条风险，逐条给出缓解手段并标注对应决策编号（例：第二事实源 → 决策 3 / 8 / 9；Node 供应链 → 决策 6） |

### 6.3 结论建议（Agent 整理，**不是**评审结论）

四个候选方案中，方案 A 是唯一能覆盖 VIS-001 Phase 2 验收目标、且在不新增 crate、
不改分层的前提下可行的路径；其 4 处基线冲突（§6 目录、§4 选型、§14 CI、§18 交付）
均已在 §2.1 给出可执行的处置，并且处置方式本身可复跑验证
（`ls crates | wc -l` = 22、`cargo test -p abe-core --test architecture` 全绿）。

需要评审人特别裁定的两点：

1. **§6 / §18 的修订时序**：本 ADR 以「ADR 授权 + ENG-001 R1.1 收口」的方式处理规范滞后
   （决策 10）。若评审人要求「先改规范再授权」，则本 ADR 应转 `Blocked`。
2. **不采纳 Tauri**：VIS-001 §5.1 的技术基线写的是 Tauri 2 + React，本 ADR 只采纳 React 侧，
   桌面壳延后。这与 VIS-001 是**偏差**，需要评审人确认该偏差可接受
   （VIS-001 是设计基线，本 ADR 只冻结边界，修改 VIS-001 不在本卡范围）。

**建议 Accepted**（前提：上述两点由评审人裁定，且 ABE-VIS-02 实施前完成 ENG-001 R1.1 修订登记）。
该建议不构成评审结论。

### 6.4 签署栏（**待评审人填写**）

| 项 | 值 |
| --- | --- |
| 结论（Accepted / Rejected） | Accepted（附评审人裁定条件） |
| 评审人署名 | BryanTianjx |
| 日期 | 2026-11-29 |

### 6.5 评审人裁定记录

本 ADR §6.3 提出两点需评审人裁定的事项，维护者已于签署当日裁定如下：

1. **§6 / §18 的规范滞后时序 —— 裁定：接受「ADR 先行」。**
   本 ADR 授权前端边界，同时登记 ABE-ENG-001 R1.1 修订待办
   （§6 目录布局、§18 首期交付清单），该登记须在 **ABE-VIS-02 实施开工前完成**。

2. **不采纳 Tauri（VIS-001 §5.1 偏差）—— 裁定：接受该偏差。**
   本 ADR 只冻结前端边界与技术栈的 React 侧；桌面壳延后到后续 ADR 单独决策。
   该偏差已获评审人确认，与 ABE-VIS-001 §5.1 技术基线的差异记录在案。


### 6.6 签署来源与授权依据

- 签署人：BryanTianjx（项目维护者，本仓库 `git config user.name` 的作者身份）。
- 签署依据：维护者在本轮工程会话中明确指示「按建议闭环」，并就 §6.3 的两点
  需裁定事项逐项确认（见 §6.5 评审人裁定记录）。
- 结论口径：Accepted（附评审人裁定条件）。
- 说明：§6.3 是评审材料整理方给出的**建议**，不构成评审结论；
  本节所载结论、署名与日期由签署人本人作出并对其负责。
