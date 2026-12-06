# ABE-ADR-010 — MCP 接口优先级

- 状态：**Accepted**（已由评审人签署；可作为实现判据）
- 决策主题（ENG-001 §16）：MCP 接口优先级
- §16 初始建议：先 CLI/API；MCP 在稳定服务接口后实现
- 起草日期：2026-11-28
- 上位依据：ABE-ENG-001 R1.0 §1.2（集成范围）、§9.1（CLI 命令基线）、§9.2（REST 初始资源）、§5（`abe-api` / `abe-cli` 职责）、§13（阶段顺序）
- 关联决策：ABE-ADR-002（模块化单体）、ABE-ADR-007（Contract 责任）
- 评审记录：见 §6

## 1. 背景

Agent 生态正在标准化 MCP（Model Context Protocol）作为工具/上下文接口。ABE 若首期就以 MCP 作为主接口，会把资源（project / contract / evidence / report）模型绑定到尚未稳定的协议语义上；若完全忽略 MCP，则接入成本转移给集成方。

## 2. 决策

1. **R1.0 以 CLI 与 REST 为第一接口。** CLI 覆盖 `init` / `validate` / `model generate` / `model check` / `visualize` / `verify` / `compile` / `conformance` / `report` 等工作流；REST 为同一核心库的薄封装。
2. **MCP 延后到服务接口稳定之后。** 前置条件是资源模型、错误模型与幂等语义在 REST 上稳定。
3. **MCP 不得成为唯一接口。** 任何功能必须可经 CLI 完成，保证无服务端、可脚本化、可在 CI 中执行。
4. **接口版本与 IR Schema 版本独立演进。** API 版本不随 IR Schema 版本变化（§9.2 末段）。
5. **引入 MCP 须另立 ADR。** 届时明确：暴露哪些资源、认证边界、幂等键、错误码映射。

## 3. 备选方案与冲突处置

| 方案 | 冲突点 | 处置 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 首期以 MCP 为主接口 | | 不采纳 | — | — | — | — |
| 只做 CLI，不做 REST | | 不采纳 | — | — | — | — |
| 只做 REST，CLI 由 REST 派生 | | 不采纳 | — | — | — | — |
| CLI + REST 先行，MCP 后置 | 与 §9 / §13 一致 | **采纳** |

## 4. 后果

- **正面**：核心与协议解耦；CI 与干净环境可复跑；未来接入 MCP 时只需新增适配层。
- **代价**：MCP 原生客户端需要额外的桥接工作。
- **风险与缓解**：MCP 成为事实标准后落后 → 决策 5 保证一旦引入即有明确边界，且资源模型已在 REST 上稳定。

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| CLI 命令基线 | Implemented | `crates/abe-cli/src/commands.rs`（`Command` 枚举：`init` / `validate` / `model` / `run` / `cross-check` / `visualize` / `verify` / `compile` / `conformance` / `report`，共 10 个顶层子命令） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| REST 初始资源 | Implemented | `crates/abe-api/src/routes.rs`（`/v1/projects`、`/validate`、`/contracts`、`/conformance/checks`、`/v1/jobs/{id}`、`/health`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| REST 为同一核心库薄封装 | Implemented | `crates/abe-api` 依赖核心 crate，不复制业务逻辑 | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| API 版本与 IR Schema 版本独立 | Implemented | 同上 | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| MCP Server | | 仓库内无 MCP 代码（实测 grep `mcp` 无命中） | — | — | — | — |

## 6. 评审记录

### 6.1 评审范围与依据

- 评审对象：本 ADR 第 2 节决策 1–5。
- 评审判据：`docs/guides/adr-process.md`「评审判据」四条。
- 证据来源：`crates/abe-cli/src/commands.rs`、`crates/abe-api/src/routes.rs`、ENG-001 §9 / §13。

### 6.2 评审判据核对

| 判据 | 核对结果 | 说明 |
| --- | --- | --- |
| 冲突点被显式列出并给出处置 | ✅ | §3 四个方案及处置 |
| 不采纳方案说明为何不违反基线 | | 引用 §13 / §9.1 / §12.5 | — | — | — | — |
| 决策可翻译为「可做 / 不可做」 | ✅ | 决策 3、5 为禁止性判据 |
| 后果含风险及缓解 | ✅ | §4 标准落后 → 决策 5 的边界前置 |

### 6.3 结论建议（Agent 整理，**不是**评审结论）

与 §16 初始建议一致，且未提前引入 MCP。**建议 Accepted**。该建议不构成评审结论。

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
