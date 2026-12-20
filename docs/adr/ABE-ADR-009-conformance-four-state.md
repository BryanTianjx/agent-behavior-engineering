# ABE-ADR-009 — Conformance 四态

- 状态：**Accepted**（已由评审人签署；可作为实现判据）
- 决策主题（ENG-001 §16）：Conformance 四态
- §16 初始建议：CONFORMANT / NON_CONFORMANT / PARTIAL / INCONCLUSIVE
- 起草日期：2026-11-28
- 上位依据：ABE-ENG-001 R1.0 §7.2、§8.3（六态验证结果）、§12.4（POC-008/009/010/011）、§12.5（PoC 完成定义）、§17（虚假安全感）
- 关联决策：ABE-ADR-007（Contract 责任）、ABE-ADR-008（Evidence 信任模型）、ABE-ADR-011（覆盖度与符合性分离）
- 关联文档：[证据策略](../architecture/evidence-policy.md) §6
- 评审记录：见 §6

## 1. 背景

符合性不是一个布尔值。接入方的可观测性天然有缺口：事件可能缺失、无法关联 IR 元素、证据不全。若只有「符合 / 不符合」，缺口会被迫归入其中一端——要么掩盖问题（判为符合），要么误伤（判为不符合）。同时「符合」与「覆盖度」是两件事，必须分开表达。

## 2. 决策

1. **四态枚举固定。** `CONFORMANT` / `NON_CONFORMANT` / `PARTIAL` / `INCONCLUSIVE`，不得增加或合并。
2. **判定优先级固定。** 出现违规（禁止行为 / 非法转换 / 非授权动作）→ `NON_CONFORMANT`；无违规但强制证据缺失或事件无法关联 → `PARTIAL`；无违规且证据齐备 → `CONFORMANT`；信息不足 → `INCONCLUSIVE`。
3. **「部分符合」不得读作「基本通过」。** `PARTIAL` 表示可观测性不足，永远不蕴含「完整符合」。
4. **符合性四态只表达符合性，不表达覆盖度。** 可视化中的 `Uncovered`、覆盖率指标不得进入 `ConformanceReport.status`（ADR-011 决策 8）。
5. **缺证据不得判定成功。** 强制证据缺失时不得给出 `CONFORMANT`（POC-010）。
6. **报告必须携带统计与说明。** `checked_events`、`checked_evidence`、`assurance_note` 为必填语义字段，用于解释结论强度。
7. **provenance 链矛盾不得报告为符合。** 从同一批 contract / events / evidence 推导的 8 阶段
   provenance 链（`ProvenanceChain::from_execution`）出现 `Contradiction` 时，报告最多为 `PARTIAL`；
   仅不完整（缺 tool_call 绑定 / producer 未绑定）时附 `ABE-CONF-019` 诊断与备注，不据此
   降级（该字段上轮才引入，既有执行多为 `None`）。

## 3. 备选方案与冲突处置

| 方案 | 冲突点 | 处置 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 二元（符合 / 不符合） | | 不采纳 | — | — | — | — |
| 三态（并入「部分符合」为不符合） | | 不采纳 | — | — | — | — |
| 引入第五态（如「超出范围」） | | 不采纳（范围外情况用 `INCONCLUSIVE` + 诊断表达） | — | — | — | — |
| 四态 + 优先级 + 统计字段 | 与 §12.4 / §12.5 一致 | **采纳** |

## 4. 后果

- **正面**：结论强度可解释；证据缺口与违规分离，整改方向明确；与 ADR-011 的覆盖度指标解耦。
- **代价**：下游消费方必须处理四种状态，不能只判断 `== CONFORMANT` 的反面。
- **风险与缓解**：`INCONCLUSIVE` 被滥用为「逃避判定」 → 要求报告必须给出诊断说明为何无法判定，不得空报告。

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| 四态枚举 | Implemented | `crates/abe-conformance/src/report.rs`（`ConformanceStatus`，`SCREAMING_SNAKE_CASE` 序列化） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 违规 → `NON_CONFORMANT` | Implemented | 同上（`violations` 非空分支） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 强制证据缺失 → `PARTIAL` + 阻塞诊断 | Implemented | 同上（`ABE-CONF-10`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 事件无法关联 IR → 至少 `PARTIAL` | Implemented | 同上（`unlinked_events`，`ABE-CONF-11`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 统计与说明字段 | Implemented | `checked_events` / `checked_evidence` / `assurance_note` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| provenance 链矛盾 → 至多 `PARTIAL`（`ABE-CONF-019`） | Implemented | `crates/abe-conformance/src/report.rs` `evaluate` 中 `provenance_contradicted` 分支；链由 `ProvenanceChain::from_execution` 推导 | 4abbceb | .github/workflows/ci.yml#quality | | v0.1.0 |
| `INCONCLUSIVE` 产生路径 | Tested | `crates/abe-conformance/src/report.rs:985`（空事件流 → `ConformanceStatus::Inconclusive`）；`crates/abe-conformance/tests/element_reference_and_empty_stream.rs:59`、`crates/abe-conformance/tests/poc_conformance.rs:218`（空事件流判 `INCONCLUSIVE` 并附阻断级诊断） | 787700e | .github/workflows/ci.yml#quality | | v0.1.0 |
| 负向轨迹用例（POC-008..011） | Implemented | `crates/abe-conformance/tests/poc_conformance.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |

> 差距说明（已于 `787700e` 闭环，2026-12-17 复核）：`INCONCLUSIVE` 现已有产生路径——空事件流判 `INconclusive`
> 并附阻断级诊断，不再退化为 `PARTIAL`。上表「`INCONCLUSIVE` 产生路径」行已据此更新为 `Tested`。
> 本 ADR 的签署附注（下方 §6）保留签署当时的原文，作为决策历史。

## 6. 评审记录

### 6.1 评审范围与依据

- 评审对象：本 ADR 第 2 节决策 1–6。
- 评审判据：`docs/guides/adr-process.md`「评审判据」四条。
- 证据来源：`crates/abe-conformance/src/report.rs`、`crates/abe-conformance/tests/poc_conformance.rs`。

### 6.2 评审判据核对

| 判据 | 核对结果 | 说明 |
| --- | --- | --- |
| 冲突点被显式列出并给出处置 | ✅ | §3 四个方案及处置 |
| 不采纳方案说明为何不违反基线 | | 引用 §12.5 冻结的四态 | — | — | — | — |
| 决策可翻译为「可做 / 不可做」 | ✅ | 决策 2、4、5 为硬性判据 |
| 后果含风险及缓解 | ✅ | §4 `INCONCLUSIVE` 滥用 → 必须附诊断 |

### 6.3 结论建议（Agent 整理，**不是**评审结论）

与 §16 初始建议一致。存在一项实现差距（`INCONCLUSIVE` 不可达）。**建议 Accepted 并附整改条件**：补齐不可判定路径后，四态才完整可用。该建议不构成评审结论。

### 6.4 签署

| 项 | 值 |
| --- | --- |
| 结论（Accepted / Rejected） | Accepted（附整改条件） |
| 评审人署名 | BryanTianjx |
| 日期 | 2026-11-29 |

> **签署附注**（2026-11-29 签署原文，保留不改）：整改条件：`INCONCLUSIVE` 状态当前不可达（`ConformanceEngine::check` 只返回三种状态，信息不足时退化为 `PARTIAL`）。补齐不可判定路径后，四态才完整可用。
>
> **整改条件闭环（2026-12-17 复核）**：该条件已于 `787700e` 落实并有实测覆盖——
> 空事件流判 `INconclusive` 并附阻断级诊断（`crates/abe-conformance/src/report.rs:985`；
> 用例 `crates/abe-conformance/tests/element_reference_and_empty_stream.rs:59`、
> `crates/abe-conformance/tests/poc_conformance.rs:218`）。四态现已完整可用。

### 6.5 决策 7 的补充（2026-12-20，签署后增量，1–6 保持不变）

签署后实施 AUD3-F14 时，8 阶段 provenance 链接入真实报告管线，发现仅凭"证据齐备"不足以
允许 `CONFORMANT`：链自身的矛盾是独立的、不得以证据齐备掩盖的信号。故以**新增决策 7**
（不修改 1–6，不改四态、不改优先级既有分支）补充：链 `Contradiction` → 至多 `PARTIAL`，
并附 `ABE-CONF-019`；链仅不完整时同样附诊断但不据此降级。
实施：`crates/abe-conformance/src/report.rs`（`evaluate` 末段）与
`crates/abe-conformance/src/provenance.rs`（`from_execution`）；测试见
`report::tests::provenance_chain_*`（3 条，真实契约与 evidence 样例）。
本节为实施记录，非新增评审结论；如需将决策 7 纳入签署范围，由评审人按 ADR 流程另行确认。

### 签署来源与授权依据

- 签署人：BryanTianjx（项目维护者，本仓库 `git config user.name` 的作者身份）。
- 签署依据：维护者在本轮工程会话中明确指示「t_ddd55fe2 收口 签署」，
  授权按本 ADR「结论建议」节所建议的口径定稿。
- 结论口径：Accepted（附整改条件）。
- 说明：「结论建议」是评审材料整理方给出的**建议**，不构成评审结论；
  本节所载结论、署名与日期由签署人本人作出并对其负责。
