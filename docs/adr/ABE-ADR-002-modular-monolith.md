# ABE-ADR-002 — 模块化单体或微服务

- 状态：**Accepted**（已由评审人签署；可作为实现判据）
- 决策主题（ENG-001 §16）：模块化单体或微服务
- §16 初始建议：R1.0 Rust 模块化单体
- 起草日期：2026-11-28
- 上位依据：ABE-ENG-001 R1.0 §3（逻辑分层）、§4（Workspace = Cargo Workspace，初期不拆微服务）、§5（Crate 职责）、§5.1（依赖方向）、§6（仓库目录）
- 关联决策：ABE-ADR-005（Backend 插件边界）、ABE-ADR-007（Runtime Contract 责任）、ABE-ADR-010（MCP 接口优先级）
- 评审记录：见 §6

## 1. 背景

ABE 的能力横跨建模、验证、编译、证据与符合性。若首期直接拆分为多服务，将引入跨服务契约版本、部署编排与分布式一致性成本，而这些成本在语义尚未稳定的 R1.0 阶段没有收益。

## 2. 决策

1. **R1.0 采用单一 Cargo Workspace 的模块化单体。** 一个进程、一个 CLI 二进制，内部按 §5 的 22 个 crate 划分职责。
2. **模块边界由依赖方向强制。** 依赖只能指向同层或更低层；Domain / IR 不得依赖 API、Storage、Backend 或第三方 CLI（§5.1）。该约束由 `crates/abe-core/tests/architecture.rs` 持续验证。
3. **模块间只通过稳定 DTO / Trait 交互。** 不允许循环依赖，不共享可变全局状态。
4. **不因部署形态变化而牺牲可拆性。** 各 crate 不直接触碰 HTTP、数据库连接或进程环境；对外的 `abe-api` / `abe-cli` 是薄封装。
5. **拆分服务须另立 ADR。** R1.0 之后若按负载拆分，须先评审接口契约与数据一致性方案。

## 3. 备选方案与冲突处置

| 方案 | 冲突点 | 处置 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 首期微服务化（建模 / 验证 / 编译 / 证据各一服务） | | 不采纳 | — | — | — | — |
| 单一 crate（不分模块） | | 不采纳 | — | — | — | — |
| 模块化单体 + 可选 REST 薄封装 | 与 §4 / §9.2 一致（REST 为同一核心库的薄封装） | **采纳** |
| 直接以插件进程隔离替代模块边界 | | 延后（仅对形式化外部工具使用子进程隔离，见 ADR-006） | — | — | — | — |

## 4. 后果

- **正面**：单一构建与测试流水线，端到端链路可在干净环境重复执行（§12.5）；模块边界可测、可回归。
- **代价**：单进程故障域较大；跨 crate 改动需同时满足依赖方向约束。
- **风险与缓解**：模块边界退化为「文件夹划分」→ 由架构测试强制层间依赖，任何向上依赖直接失败。

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| 22 crate Cargo Workspace | Implemented | `Cargo.toml`（members 22 项） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 单一 CLI 二进制 + API 薄封装 | Implemented | `crates/abe-cli`、`crates/abe-api` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 分层依赖自动校验 | Implemented | `crates/abe-core/tests/architecture.rs`（`workspace_has_all_22_crates`、`dependency_direction_never_points_upward`、`no_cyclic_dependencies`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 领域 / IR 不依赖上层 | Implemented | 同上：`domain_layer_does_not_depend_on_upper_layers`、`ir_model_contract_evidence_do_not_depend_on_api_storage_or_backends` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| REST 为同一核心库的薄封装 | Implemented | `crates/abe-api/src/routes.rs`（5 条路由 + `/health`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 微服务拆分 | | — | — | — | — | — |

## 6. 评审记录

### 6.1 评审范围与依据

- 评审对象：本 ADR 第 2 节决策 1–5。
- 评审判据：`docs/guides/adr-process.md`「评审判据」四条。
- 证据来源：`Cargo.toml`、`crates/abe-core/tests/architecture.rs`、`.github/workflows/ci.yml`。

### 6.2 评审判据核对

| 判据 | 核对结果 | 说明 |
| --- | --- | --- |
| 冲突点被显式列出并给出处置 | ✅ | §3 四个方案及处置 |
| 不采纳方案说明为何不违反基线 | | 引用 §4 / §5 / §17 | — | — | — | — |
| 决策可翻译为「可做 / 不可做」 | ✅ | 决策 2、3 由测试强制；决策 5 为流程约束 |
| 后果含风险及缓解 | ✅ | §4 边界退化 → 架构测试 |

### 6.3 结论建议（Agent 整理，**不是**评审结论）

与 §16 初始建议一致，边界已由架构测试固化。**建议 Accepted**。该建议不构成评审结论。

### 6.4 签署

| 项 | 值 |
| --- | --- |
| 结论（Accepted / Rejected） | Accepted |
| 评审人署名 | BryanTianjx |
| 日期 | 2026-11-29 |

### 签署来源与授权依据

- 签署人：BryanTianjx（项目维护者，本仓库 `git config user.name` 的作者身份）。
- 签署依据：维护者在本轮工程会话中明确指示「t_ddd55fe2 收口 签署」，
  授权按本 ADR「结论建议」节所建议的口径定稿。
- 结论口径：Accepted。
- 说明：「结论建议」是评审材料整理方给出的**建议**，不构成评审结论；
  本节所载结论、署名与日期由签署人本人作出并对其负责。
