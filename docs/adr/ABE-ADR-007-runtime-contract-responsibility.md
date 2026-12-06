# ABE-ADR-007 — Runtime Contract 责任

- 状态：**Accepted**（已由评审人签署；可作为实现判据）
- 决策主题（ENG-001 §16）：Runtime Contract 责任
- §16 初始建议：ABE 生成；Runtime 强制执行
- 起草日期：2026-11-28
- 上位依据：ABE-ENG-001 R1.0 §2（边界表）、§3.1（数据流第 5–8 步）、§7.2（Runtime Contract）、§11（不持有长期凭据）、§12.4（POC-006/007）、§14（Contract 变更门禁）
- 关联决策：ABE-ADR-001（IR 权威性）、ABE-ADR-002（模块化单体）、ABE-ADR-009（Conformance 四态）
- 评审记录：见 §6

## 1. 背景

若 ABE 同时生成契约又负责执行契约，ABE 就成了 Agent Runtime，越过 §1.3「不实现 Agent Loop / 不执行外部 Action」的非目标；若契约只是文档而没有强制执行路径，ABE 会退化为「文档系统」（§17）。责任必须切清楚：谁生成、谁强制、谁判定。

## 2. 决策

1. **ABE 生成 Contract，Runtime 强制执行。** ABE 负责编译、版本化与摘要；接入 Runtime 负责在派发前实际拒绝非法状态、未授权动作与缺失 Capability 的调用。
2. **只有通过门禁的 IR 才能生成 Contract。** 编译带 fail-closed 门禁；门禁不通过时不得产出可发布的 Contract（§3.1 第 5 步）。
3. **Contract 不可携带凭据。** 不包含密钥或 Capability Token；只描述允许行为与约束（§7.2、§11）。
4. **Runtime 必须声明实际强制项。** `RuntimeCompatibility.enforced_features` / `declared_unenforced_features` 区分「支持」与「实际强制」；未实现的约束不得伪装为已执行（§7.2）。
5. **Contract 不可变且可校验。** 携带 `source_ir_id`、`source_ir_digest`、`profile_version`、`mapping_manifest_ref`，可独立解析与摘要校验。
6. **ABE 不自称「运行正确」。** ABE 只对「提交的事件与证据」作符合性判定，业务完成由 Completion Authority 决定（§2）。

## 3. 备选方案与冲突处置

| 方案 | 冲突点 | 处置 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| ABE 内嵌参考执行器作为唯一 Runtime | | 不采纳（参考 Runtime 仅作 PoC 强制力证明） | — | — | — | — |
| Contract 仅为文档，由接入方自行解释 | | 不采纳 | — | — | — | — |
| ABE 生成 + 接入方强制 + 参考 Runtime 示范 | 与 §2 / §7.2 / §12.4 一致 | **采纳** |
| Contract 携带短期 Capability Token 便于强制 | | 不采纳 | — | — | — | — |

## 4. 后果

- **正面**：责任边界清晰；同一 Contract 可被多个 Runtime 消费；强制力可被 POC-006 / POC-007 验证。
- **代价**：ABE 必须提供参考 Runtime 才能证明强制力；接入方需自行实现强制执行。
- **风险与缓解**：接入方声明强制但实际未强制 → 以 `declared_unenforced_features` 显式记录，并在符合性报告中作为可观测性缺口处理。

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| Contract 类型与必填溯源字段 | Implemented | `crates/abe-contract/src/contract.rs`（`contract_version`、`source_ir_digest`、`profile_version`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 编译门禁（fail-closed） | Implemented | `crates/abe-compiler/src/compiler.rs`（`CompilationGate` / `GateDecision`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| Contract 不含凭据 | Implemented | 类型中无密钥 / Token 字段；`crates/abe-contract/tests/contract_safety.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| Runtime 兼容区间声明 | Implemented | `crates/abe-contract/src/compatibility.rs`（`RuntimeCompatibility`、`accepts_version`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 参考 Runtime 强制执行（状态 → 动作 → Capability） | Implemented | `crates/abe-conformance/src/runtime.rs`（`ReferenceRuntime::dispatch`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 缺初始状态拒绝启动（fail-closed） | Implemented | 同上（`ReferenceRuntime::new`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| POC-006 / POC-007 拒绝路径 | Implemented | `crates/abe-conformance/tests/{poc_conformance,reference_runtime_poc}.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 真实接入方 Runtime 实现 | 不在仓库范围（集成方负责） | `integrations/` 目录为契约与样例 |

## 6. 评审记录

### 6.1 评审范围与依据

- 评审对象：本 ADR 第 2 节决策 1–6。
- 评审判据：`docs/guides/adr-process.md`「评审判据」四条。
- 证据来源：`crates/abe-compiler/src/compiler.rs`、`crates/abe-contract/src/*.rs`、`crates/abe-conformance/src/runtime.rs`。

### 6.2 评审判据核对

| 判据 | 核对结果 | 说明 |
| --- | --- | --- |
| 冲突点被显式列出并给出处置 | ✅ | §3 四个方案及处置 |
| 不采纳方案说明为何不违反基线 | | 引用 §1.3 / §7.2 / §11 / §17 | — | — | — | — |
| 决策可翻译为「可做 / 不可做」 | ✅ | 决策 3、4 为禁止性判据 |
| 后果含风险及缓解 | ✅ | §4 声明与实做不一致 → 显式记录为可观测性缺口 |

### 6.3 结论建议（Agent 整理，**不是**评审结论）

与 §16 初始建议一致，强制力有可执行证据（参考 Runtime 拒绝派发）。**建议 Accepted**。该建议不构成评审结论。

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
