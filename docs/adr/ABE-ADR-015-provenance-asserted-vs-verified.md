# ABE-ADR-015 — Provenance 已断言(Asserted) vs 已核验(Verified) 分离

- 状态：**Proposed**（待评审人签署）
- 决策主题（ENG-001 §11, §14）：Provenance 链中「已断言」与「已核验」的严格分离
- 起草日期：2026-12-27
- 上位依据：ABE-ENG-001 §11（evidence trustworthiness 必须由验证策略决定，而非 agent 自身声明）、§14（负向测试与四类完整性校验）、ABE-ADR-008（Evidence 信任模型）
- 关联决策：ABE-ADR-008（Evidence 信任模型）、ABE-ADR-009（Conformance 四态）
- 关联文档：[证据策略](../architecture/evidence-policy.md)、`crates/abe-conformance/src/provenance.rs`、`crates/abe-evidence/src/trust.rs`
- 评审记录：见 §6

## 1. 背景

Provenance 链由 8 个阶段组成（IR 元素 → 契约声明 → 运行绑定 → ToolCall → Runtime Event → 证据信封 → 消费者验证 → 合规结果）。每个阶段都携带两类信息：

- **已断言（Asserted / Claimed）**：由 producer 自己声明的字段，例如 `producer_kind`、`trust_level`、`producer_identity`、`signature`。这些信息出现在证据信封中，是 producer 的自我陈述。
- **已核验（Verified / Confirmed）**：由 consumer 独立验证后成立的结论，例如 consumer 出具的 `VerificationReceipt`、签名验证结果、密钥链（key ring）解析、replay 防护结果。

当前实现中，producer 可以在证据信封中声明 `producer_kind = Runtime` 并配合 `trust_level = RuntimeObserved`，但在缺少 consumer 端独立核验（无 receipt、无 authenticated identity）的情况下，这种声明不应被提权。`TrustPolicy::unverified_policy_level()` 已作相应收紧（不再因裸 `ProducerKind::Runtime` 直接授予 `RuntimeObserved`），但工程文档层面仍缺少一份正式的「已断言 vs 已核验」分离声明，导致审计时难以判定某个字段究竟来自 producer 的自我声明，还是 consumer 的独立核验。

## 2. 决策

1. **字段来源必须可追溯。** Provenance 链的每个链接（`ChainLink`）必须携带 `source_kind`（`Adapter` / `Runtime`）与 `verified`（consumer 是否独立核验）两个标记，且两者不得混为一谈。
2. **Producer 的自我声明永远不足以提升信任等级。** `producer_kind`、`trust_level`、`producer_identity`、`signature` 等均为 producer 已断言信息，在 consumer 独立核验前，其信任上限由 `TrustPolicy::evaluate` 与 `max_assertable` 决定，且不得超过 `SelfReported`（除非 evidence type 本身允许更高，如 `Tool` + `ExternalConfirmation`）。
3. **Consumer Verification Receipt 是「已核验」的唯一入口。** 只有 consumer 端 verifier 出具、并与 evidence_id / execution_id / key_id 绑定的 `VerificationReceipt`，才能将信任等级提升至 `SelfReported` 以上。
4. **`ChainVerdict::Verified` 要求全部 8 个链接均被 consumer 独立核验。** 任何一个链接仅为「已断言」而未「已核验」，链路 verdict 必须降至 `PartiallyVerified` 或更低；出现 `Contradiction` 时至多 `PARTIAL`。
5. **报告必须显式标注分离。** `ConformanceReport` 必须携带 `provenance_verdict` 与逐链接的 `verified` 标记，消费方不得将 producer-asserted 的 `trust_level` 字段误读为 consumer-verified 的结论。

## 3. 备选方案与冲突处置

| 方案 | 冲突点 | 处置 |
|---|---|---|
| 允许 producer 自我声明 `trust_level` 直接生效 | 与 ABE-ENG-001 §11 冲突（agent 不得自行提升信任等级） | 不采纳 |
| 仅在 `ConformanceReport.status` 中体现分离，不在 `ChainLink` 中体现 | 链路层缺乏来源可追溯性，审计时无法定位具体哪个链接未被核验 | 不采纳 |
| `ChainLink.verified` + `source_kind` 双标记，报告层携带 `provenance_verdict` | 与现有代码结构一致，可逐链接追溯 | **采纳** |

## 4. 后果

- **正面**：producer 的虚假声明（如冒充 Reference Runtime）无法在 consumer 端提升信任；审计可逐链接定位「已断言但未核验」的环节；与 TrustPolicy 的 fail-closed 语义一致。
- **代价**：下游消费方必须检查 `ChainLink.verified` 而非仅信任 `trust_level` 字段；报告生成需要额外的逐链接核验逻辑。
- **风险与缓解**：开发者可能在构造 `ChainLink` 时误将 `verified` 置为 `true` → 通过负向测试（TD-008、TD-009）和 CI 门禁（ADR 一致性检查）发现。

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
|---|---|---|---|---|---|---|
| `ChainLink.verified` 字段 | Implemented | `crates/abe-conformance/src/provenance.rs:58` | 2e6ed5012d67ab2626481c719f7ef51f2caef272 | .github/workflows/ci.yml#quality | | v0.1.0 |
| `ChainLink.source_kind` 字段 | Implemented | `crates/abe-conformance/src/provenance.rs:53` | 2e6ed5012d67ab2626481c719f7ef51f2caef272 | .github/workflows/ci.yml#quality | | v0.1.0 |
| `ChainVerdict::Verified` 要求全部 verified | Implemented | `crates/abe-conformance/src/provenance.rs`（`from_execution`） | 99365a3377e5e8801a464382846cb985bd5607be | .github/workflows/ci.yml#quality | | v0.1.0 |
| `TrustPolicy::unverified_policy_level` 不再因裸 Runtime 授予 RuntimeObserved | Implemented | `crates/abe-evidence/src/trust.rs:139-151` | 3b4a5eb3 | .github/workflows/ci.yml#quality | | v0.1.0 |
| 「已断言 vs 已核验」正式分离文档 | **Proposed**（本文档） | `docs/adr/ABE-ADR-015-provenance-asserted-vs-verified.md` | — | — | — | — |

## 6. 评审记录

> 本 ADR 尚未签署。签署后，「已断言 vs 已核验」分离将作为 provenance 链的正式判据，TD-008 可据此申请状态升级至 TESTED。

| 角色 | 签署 | 日期 | 范围 |
|---|---|---|---|
| 实施方 | — | — | 代码实施完整性 |
| 独立复核方（未参与实现） | — | — | **TD-008 判定** |
