# ABE-DES-001 正式架构评审报告 R1.0

| 属性 | 内容 |
|---|---|
| 评审对象 | ABE-DES-001 Design Principles & Architectural Boundaries R1.0 |
| 评审日期 | 2026-12-07 |
| 评审范围 | P03、P05、P06、P07；并核对其相关 ADR、Evidence Policy、实现与 ABE-AUD-003 整改项 |
| 评审类型 | 架构一致性与实现符合性评审 |
| 技术评审建议 | **Conditional Acceptance（有条件接受）** |
| 正式状态 | **Under Review；待维护者签署** |
| 评审基准 | 当前 main 分支相关文件 Blob SHA，详见 §8 |

> 本报告由 Agent 整理为技术评审材料，不代替维护者签署。根据 `docs/adr/README.md` 的治理规则，Agent 不得填写人工评审签署栏；在维护者签署前，ABE-DES-001 不得被标记为正式 Accepted 基线。

---

## 1. 执行摘要

**结论：P03、P05 的架构原则与现有 ADR 基本一致；P06、P07 的目标原则正确，但当前实现尚未满足其自身声明的工程判据。ABE-DES-001 可以作为补充性设计基线进入有条件接受评审，但不能据此宣称四项原则已在代码中完整实现，也不能在当前状态下提升为无条件正式基线。**

| 原则 | 与 ADR 一致性 | 当前实现符合性 | 结论 |
|---|---|---|---|
| P03 分层保证链 | 一致 | 部分实现 | 条件通过 |
| P05 Verification ≠ Enforcement | 一致 | Reference Runtime 有证明；真实 Runtime 未证明 | 条件通过 |
| P06 Evidence Trust | 目标决策一致 | 密码学身份验证和策略重算仍有缺口 | 不通过（实现）/原则通过 |
| P07 Provenance | 目标边界一致 | 完整链路与真实 Runtime 绑定未建立 | 不通过（实现）/目标架构通过 |

本评审区分三个层次：
1. **原则正确性**：设计约束是否合理且边界清楚；
2. **ADR 一致性**：是否与已签署决策冲突；
3. **实现符合性**：当前代码和可复核测试是否真正兑现原则。

不得将第一、第二层通过解释为第三层通过。

## 2. P03 — 规范、编译、执行和保证分层

### 2.1 ADR 对照

- **ABE-ADR-007**：ABE 生成 Contract，Runtime 在动作派发前强制执行；ABE 不自称运行正确，只对提交的事件与证据作符合性判定。
- **ABE-ADR-009**：Conformance 是有边界的行为符合性结论；不等于业务完成。
- **ABE-ENG-001**：区分 IR、Validator / Verifier、Compiler、Runtime Contract、Evidence 与 Conformance 的职责。

未发现原则性冲突。

### 2.2 实现核对

已观察到：
- `crates/abe-compiler/src/compiler.rs` 提供编译结果和 `CompilationGate` / `GateDecision`；
- `crates/abe-contract/src/contract.rs` 定义版本化 Contract、源 IR ID / digest、Profile 版本及 Mapping Manifest 引用；
- `crates/abe-conformance/src/runtime.rs` 提供 Reference Runtime；
- `crates/abe-conformance/src/report.rs` 提供 Conformance 评估，`check_with_payloads` 可接收 PayloadRepository。

未满足：
- 尚无真实第三方 Runtime Collector / Adapter 证明端到端执行采集；Issue [#56](https://github.com/BryanTianjx/agent-behavior-engineering/issues/56) 明确指出 integrations 目录仍以契约和样例为主。
- Issue [#48](https://github.com/BryanTianjx/agent-behavior-engineering/issues/48) 指出 Verified Contract Loading 在缺少预期 Trust Anchor 时仍可能给出 `verification_passed=true`。
- P03 原文“Evidence / Assurance：采集执行事实”容易把事实采集职责归给 ABE。应明确 Runtime / Adapter / Collector 负责产生和采集事实，ABE 负责接收、校验、关联和判定。

### 2.3 判定

**原则通过，实现部分。** 修订 P03 的事实采集职责表述；不得宣称完整端到端分层保证已经实现，直至 #48、#56 的验收证据完成。

## 3. P05 — Verification 不等于 Enforcement

### 3.1 ADR 对照

ABE-ADR-007 明确：
- ABE 生成 Contract；
- 接入 Runtime 在派发前拒绝非法状态、未授权动作和缺失 Capability；
- Reference Runtime 仅用于证明 Contract 强制语义，不替代真实接入方 Runtime。

P05 与该决策一致，且将“事前拒绝”与“事后发现轨迹违规”区分，边界正确。

### 3.2 实现核对

`ReferenceRuntime::dispatch` 当前具有：
- Runtime Adapter interception；
- Contract allowed action 检查；
- 当前状态约束检查；
- Capability scope 检查；
- 在调用 `ToolExecutor::execute` 前拒绝不合规动作；
- 记录拒绝事件。

`crates/abe-conformance/tests/reference_runtime_poc.rs` 包含缺失 Capability、非法状态、Capability 撤销等拒绝路径测试。

但这些测试证明的是**仓库内 Reference Runtime / 测试 Adapter 的行为**。它们不证明真实 Hermes、Codex 或 Claude Runtime 已在其真实 ToolCall 派发路径接入 ABE。Issue #56 仍开放，并明确要求至少一个真实 Runtime Collector / Hook、事件关联和实际强制能力声明。

### 3.3 判定

**原则通过，实现部分。** P05 必须明确区分：
- `reference-runtime-enforced`：参考实现内有可复跑拒绝路径；
- `third-party-runtime-enforced`：真实 Runtime 的真实派发路径有可复核 Hook 和拒绝证据；
- `declared-but-unverified`：只有能力声明、样例或静态映射。

在真实 Runtime 证据完成前，不得使用笼统的“ABE 已实现 Runtime Enforcement”表述。

## 4. P06 — Evidence Trust

### 4.1 ADR 对照

ABE-ADR-008 决策要求：
- 五级来源分级；
- Agent 自述封顶；
- TrustPolicy 决定信任等级；
- 摘要完整性与关联校验；
- Envelope 存在不代表 Payload 为真；
- 缺失强制证据不得判定完成。

P06 的原则方向与 ADR-008 一致。但 ADR-008 签署时已附整改条件 GAP-EV-01 / GAP-EV-02；这些条件必须继续作为约束，不可因后来新增函数或字段而自动视为关闭。

### 4.2 实现核对

已观察到：
- `crates/abe-evidence/src/integrity.rs` 提供 SHA-256 Payload 重算与比对；
- `EvidenceEnvelope::verify_integrity` 暴露该能力；
- `ConformanceEngine::check_with_payloads` 可在有 PayloadRepository 时调用摘要重算；
- 不提供 PayloadRepository 的 `check()` 会把 Evidence Integrity 标记为 `NotEvaluated`，并降低 Conformance 结果；
- `TrustPolicy::evaluate` 有来源分级和 Agent 自述封顶逻辑；
- `report.rs` 检查超出策略上限的自报 trust_level。

仍未满足：
- [Issue #47](https://github.com/BryanTianjx/agent-behavior-engineering/issues/47) 指出 `TrustPolicy::effective_trust` 检查签名字符串是否存在，但未消费 `signature_valid`；密钥过期仅比较年份，无法正确处理同年过期；缺少真实 Consumer 验签和 Key Resolution。
- 当前 `effective_trust` 不能把“存在签名字符串”当作“签名有效”。身份认证、签名真实性、密钥版本 / 撤销 / 过期、Envelope 元数据签名覆盖范围必须由消费者侧验证器建立。
- 当前 Conformance 检查路径不能仅因 `TrustPolicy::evaluate` 计算出策略上限，就等同于已按该策略重算并使用有效信任等级。必须证明导入与判定路径消费的是 Consumer 验证后的结果，而不是 Envelope 自报字段。
- #47 的负向测试和独立验签证据尚未完成。

### 4.3 判定

**原则通过，实现不通过。** P06 可以保留为目标约束，但必须将其实现状态明确标记为未完成。#47 未关闭前，不得宣称已经建立密码学 Producer Authentication 或完整 Evidence Trust；摘要重算能力也只能在实际提供 Payload 并执行 `check_with_payloads` 的路径上声明。

## 5. P07 — Provenance

### 5.1 ADR 对照

- ADR-007 要求 Contract 绑定源 IR 标识 / digest 和 Mapping Manifest；
- ADR-008 要求 Evidence 有 Execution、Correlation、ToolCall、Behavior Element 等关联；
- ADR-009 要求 Conformance 结论有明确证据范围和诊断边界。

P07 将这些约束提升为端到端来源链，方向合理，没有与现有 ADR 的原则冲突。但 P07 中的完整链路属于待实现的目标架构，不是现有 ADR 已经证明的事实。

### 5.2 实现核对

现有结构已具备部分链路字段：
- RuntimeContract：`source_ir_id`、`source_ir_digest`、`contract_id`、`contract_version`、`mapping_manifest_ref`；
- RuntimeEvent：`event_id`、`seq`、`execution_id`、`tool_call_id`、时间字段和 `behavior_element_refs`；
- EvidenceEnvelope：`evidence_id`、`execution_id`、`attempt_id`、`tool_call_id`、`correlation_id`、`behavior_element_refs`、`integrity_digest`；
- Conformance：存在元素引用解析与事件 / 证据检查逻辑。

仍未满足：
- [Issue #57](https://github.com/BryanTianjx/agent-behavior-engineering/issues/57) 明确指出 Reference Runtime E2E 尚未建立真实第三方 ToolCall 与 Evidence 的一对一绑定。
- [Issue #56](https://github.com/BryanTianjx/agent-behavior-engineering/issues/56) 要求真实 Runtime 事件采集、ToolCall 请求 / 响应关联、可信时间和真实事件 ID。
- [Issue #48](https://github.com/BryanTianjx/agent-behavior-engineering/issues/48) 的 Contract Trust Anchor 缺口影响 IR → Contract → Runtime Binding 的可信锚定。
- 当前 RuntimeEvent / EvidenceEnvelope 虽包含部分关联字段，但字段存在不等于关系已经验证；不能据此证明每个节点均由可信 Producer 产生，也不能证明事件未被遗漏、重放或跨 Execution 混用。
- 缺少至少一个真实 Runtime 上可复核的端到端正向 / 负向 Provenance 验证报告。

### 5.3 判定

**目标架构通过，实现不通过。** P07 应明确写成“目标 Provenance 链及其验收要求”，不得使用会被读成“当前已实现”的完成时表述。Issue #57 及其依赖 #47、#48、#49、#56 的证据闭环完成前，不得宣称端到端 Provenance Verified。

## 6. 跨文档一致性与需要同步的事项

1. **ADR-008 / Evidence Policy**：ADR-008 已记载 GAP-EV-01 / 02；Evidence Policy §5.6 / §7 记载摘要重算、TrustPolicy 导入路径、IR 元素解析和 INCONCLUSIVE 路径等缺口。后续代码已有摘要重算接口及部分关联检查，文档现状应在对应 Issue 完成并有独立证据后统一更新，不能只更新 DES。
2. **ADR-009 / Evidence Policy 的状态陈述**：当前 `report.rs` 已包含空事件流 → `INCONCLUSIVE` 的分支；ADR-009 和 Evidence Policy 中“INCONCLUSIVE 不可达”的历史现状陈述需要基于当前 main 和负向测试复核后更新，保留历史变更依据。
   - **已处理（2026-12-17，`main@755955c` 起的本地提交）**：ADR-009 §5「`INCONCLUSIVE` 产生路径」行由「未实现」更新为 `Tested`（代码 `crates/abe-conformance/src/report.rs:985`；用例 `crates/abe-conformance/tests/element_reference_and_empty_stream.rs:59`、`crates/abe-conformance/tests/poc_conformance.rs:218`）；ADR §6 签署附注保留原文并加注整改闭环；ADR 索引状态列与 §5 最高状态同步为 `Tested`；`evidence-policy.md` §6.1 判定表与 §7 已按当前实现改写。
   - 仍未闭环部分：本节第 1 项（ADR-008 / Evidence Policy 的其余现状陈述）与 Issue #57 依赖的 Provenance 端到端证据链未在此处理。
3. **ADR-007 / Runtime Integration**：Reference Runtime 的测试证据与真实第三方 Runtime 的接入证据必须分开登记。
4. **ABE-AUD-003**：#47、#48、#56、#57 仍为开放整改项。本评审不关闭、不重写这些 Issue，也不替代 ABE-AUD-003。
5. **P03 用词**：将“ABE 采集执行事实”修订为“Runtime / Adapter / Collector 产生与采集，ABE 接收、校验、关联和判定”。

## 7. 正式基线建议与准入条件

### 7.1 技术评审建议

**Conditional Acceptance（有条件接受），仅作为补充性设计原则与架构边界文档。**

原因：
- P03 / P05 与 ADR 的责任边界一致；
- P06 / P07 的原则方向正确且与 ADR 不冲突；
- P06 / P07 的当前实现存在已被审计记录的 P0 / P1 缺口；
- ABE-DES-001 作为“原则基线”可以约束后续整改，但不能作为“实现已符合”的证据。

### 7.2 正式确立前必须满足

- [ ] ABE-DES-001 明确状态为 `Under Review`，不伪造维护者签署。
- [ ] P03 明确区分 Runtime 事实采集与 ABE Evidence 消费 / 验证职责。
- [ ] P05 明确 Reference Runtime 与真实第三方 Runtime 的证据等级差异。
- [ ] P06 明确真实验签、Key Resolution、签名覆盖、密钥撤销 / 过期及 Consumer TrustPolicy 重算要求；Issue #47 完成后复核。
- [ ] P07 明确目标链路与当前实现状态差异；Issue #48、#56、#57 及依赖项完成后复核。
- [ ] ADR-008、ADR-009、Evidence Policy 的现状陈述与当前代码同步核对，保留历史基线和变更记录。
  - 部分已处理（2026-12-17）：ADR-009 与 Evidence Policy 的 `INCONCLUSIVE` 现状陈述已核对并更新（见 §6 第 2 项）。
  - 仍待处理：ADR-008 与 Evidence Policy 其余现状陈述（摘要重算 / TrustPolicy 导入路径 / IR 元素解析）须在对应 Issue 完成并有独立证据后统一更新。
- [ ] 维护者人工审阅并签署；Agent 不代签。

### 7.3 正式确立后的适用边界

维护者签署后，ABE-DES-001 可成为**补充性设计原则与架构边界基线**，用于新设计、ADR、实现评审和审计判据；它仍不取代 ABE-ARCH-001、ABE-ENG-001、ABE-IMPL-001，也不把未完成的 P06 / P07 实现自动转化为 Verified。

## 8. 可复核的代码与治理证据

本次评审读取的 main 分支文件及 Blob SHA：

| 文件 | Blob SHA | 用途 |
|---|---|---|
| `crates/abe-compiler/src/compiler.rs` | `8e9f918ac37725e7139130677d02bb1c592053aa` | Contract 编译门禁 |
| `crates/abe-contract/src/contract.rs` | `e74749ccaa630a4d0fd2088c31d037567b4c6fec` | IR / Contract 溯源字段 |
| `crates/abe-evidence/src/trust.rs` | `9a244b184744185301f6454fe1f670422623ae9e` | TrustPolicy / ProducerIdentity |
| `crates/abe-evidence/src/envelope.rs` | `a2e9bff972fa154a8b8e8e04aad94a47ab31dde2` | Evidence Envelope |
| `crates/abe-evidence/src/integrity.rs` | `ba2d4f14da9bb0fc5c33d451d3e4e38d74158ad7` | Payload digest verification |
| `crates/abe-conformance/src/report.rs` | `ab7f8e0922de5d66a18f7fca4d9ee7758de1c73f` | Evidence / Conformance consumer |
| `crates/abe-conformance/src/runtime.rs` | `88e95f1635d71b3c62912af4f39f115a7ffdd73c` | Reference Runtime dispatch enforcement |
| `crates/abe-conformance/src/events.rs` | `6078f80f4e9bfe4c97a0293cfb32d3d5e61c683f` | Runtime Event provenance fields |
| `docs/adr/ABE-ADR-007-runtime-contract-responsibility.md` | `af211b54f2857fa64418e2ba4aac689b30ddabfc` | Contract 责任边界 |
| `docs/adr/ABE-ADR-008-evidence-trust-model.md` | `38c45ace945709a06555ca6e58d245772c18d7c7` | Evidence Trust 与遗留条件 |
| `docs/adr/ABE-ADR-009-conformance-four-state.md` | `70b80d47372ef7d81afe01cf4354ade7f44972a1` | Conformance 四态 |

关联整改 Issue：[#47](https://github.com/BryanTianjx/agent-behavior-engineering/issues/47)、[#48](https://github.com/BryanTianjx/agent-behavior-engineering/issues/48)、[#49](https://github.com/BryanTianjx/agent-behavior-engineering/issues/49)、[#56](https://github.com/BryanTianjx/agent-behavior-engineering/issues/56)、[#57](https://github.com/BryanTianjx/agent-behavior-engineering/issues/57)。

## 9. 人工签署（必须由维护者填写）

| 项目 | 值 |
|---|---|
| 技术评审建议 | Conditional Acceptance |
| 最终结论（Accepted / Rejected / Accepted with Conditions） | **待维护者填写** |
| 评审人署名 | **待维护者填写** |
| 日期 | **待维护者填写** |
| 整改条件 / 风险接受 | **待维护者填写** |

---

## 变更记录

| 版本 | 日期 | 变更 |
|---|---|---|
| R1.0 | 2026-12-07 | 首次正式架构评审；评估 P03 / P05 / P06 / P07 与 ADR、代码及 ABE-AUD-003 Issue 的一致性；给出 Conditional Acceptance 技术建议 |
