# ABE-ADR-008 — Evidence 信任模型

- 状态：**Accepted**（已由评审人签署；可作为实现判据）
- 决策主题（ENG-001 §16）：Evidence 信任模型
- §16 初始建议：来源分级、完整性验证、关联检查；不信任 Agent 自述
- 起草日期：2026-11-28
- 上位依据：ABE-ENG-001 R1.0 §7.3（Evidence Envelope）、§11（证据可信度不得由 Agent 声明提升）、§12.4（POC-008/009/010/012）、§17
- 关联决策：ABE-ADR-009（Conformance 四态）
- 关联文档：[证据策略](../architecture/evidence-policy.md)（本决策的执行细则与差距登记）
- 评审记录：见 §6

## 1. 背景

Agent 能轻易声称「已完成」。若把 Agent 自述当证据，整个保证链退化为自证。同时证据来自异构生产者（Runtime、工具、外部系统、人工），强度天然不同；若不分级，就无法判断一条结论到底依赖了多强的证据。

## 2. 决策

1. **证据按来源分级。** 五级：`unverified` < `self_reported` < `runtime_observed` < `externally_confirmed` < `human_authorized`。
2. **Agent 自述封顶在 `self_reported`。** 无论 `verification_status` 是否为 `verified`，自述都不得升级；升级只能由其他来源重新产生证据。
3. **信任等级由策略计算，不由生产者声明。** `TrustPolicy` 按 `producer_kind` + `evidence_type` + `verification_status` 计算；`verification_status = failed` 强制落到 `unverified`。
4. **完整性校验与关联检查为必要条件。** `integrity_digest` 用于校验载荷一致性；`execution_id` / `correlation_id` / `behavior_element_refs` / `tool_call_id` 用于关联到执行与行为元素。
5. **Envelope 存在不等于 payload 为真。** Envelope 只声明「有人提供了这样一条证据」；真实性由外部来源策略与校验结果共同确定（§7.3）。
6. **缺失强制证据不得判定完成。** 对应 POC-010。
7. **重复证据幂等。** 同一 `evidence_id` 重复提交只计一次（POC-012）。

## 3. 备选方案与冲突处置

| 方案 | 冲突点 | 处置 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 信任所有生产者（二元 trust） | | 不采纳 | — | — | — | — |
| 由生产者自报 `trust_level` 并直接采信 | | 不采纳（要求由策略重算） | — | — | — | — |
| 只信 `human_authorized`，其余一律拒绝 | | 不采纳 | — | — | — | — |
| 五级来源分级 + 策略计算 + 完整性/关联校验 | 与 §7.3 / §11 / §12.4 一致 | **采纳** |

## 4. 后果

- **正面**：结论强度可解释；自述无法自证；不同 Runtime 的证据可比较。
- **代价**：需要维护来源策略；每条证据要带足够关联信息才能达到高等级结论。
- **风险与缓解**：策略与导入路径脱节，导致实际采信的是自报等级 → 以「策略重算必须发生在导入路径」为硬性判据，并在证据策略文档中登记当前差距（GAP-EV-02）。

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| `TrustLevel` 五级与顺序 | Implemented | `crates/abe-evidence/src/trust.rs`（`PartialOrd` 派生，顺序即强弱） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| `TrustPolicy::evaluate` 策略 | Implemented | 同上 | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 自述封顶（含 `Verified` 也不升级） | Implemented | `crates/abe-evidence/src/trust.rs`（`agent_self_report_is_capped_at_self_reported`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| `failed` → `unverified` | Implemented | 同上（`failed_verification_is_unverified`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| Envelope 结构（含摘要、关联字段） | Implemented | `crates/abe-evidence/src/envelope.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 幂等去重 | Implemented | `crates/abe-conformance/src/report.rs`（`seen_evidence`） | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 摘要重算校验 | **未实现**（只存储摘要） | 见证据策略 GAP-EV-01 |
| 策略重算用于符合性判定 | **未实现**：判定读取信封自报 `trust_level` | 见证据策略 GAP-EV-02 |

> 差距不影响本 ADR 的决策正确性，但**影响当前版本能宣称的结论强度**：在 GAP-EV-01/02 修复前，涉及「外部确认 / 人工授权」的结论必须标注为待验证。

## 6. 评审记录

### 6.1 评审范围与依据

- 评审对象：本 ADR 第 2 节决策 1–7。
- 评审判据：`docs/guides/adr-process.md`「评审判据」四条。
- 证据来源：`crates/abe-evidence/src/{trust,envelope}.rs`、`crates/abe-conformance/src/report.rs`。

### 6.2 评审判据核对

| 判据 | 核对结果 | 说明 |
| --- | --- | --- |
| 冲突点被显式列出并给出处置 | ✅ | §3 四个方案及处置 |
| 不采纳方案说明为何不违反基线 | | 引用 §7.3 / §11 / §12.4 | — | — | — | — |
| 决策可翻译为「可做 / 不可做」 | ✅ | 决策 2、3、6 为硬性判据，均有测试或代码固化 |
| 后果含风险及缓解 | ✅ | §4 策略脱节 → 硬性判据 + 差距登记 |

### 6.3 结论建议（Agent 整理，**不是**评审结论）

与 §16 初始建议一致。存在两项实现差距（摘要未重算、判定读取自报等级），**建议 Accepted 并附整改条件**：GAP-EV-01/02 修复前不得宣称外部确认级结论。该建议不构成评审结论。

### 6.4 签署

| 项 | 值 |
| --- | --- |
| 结论（Accepted / Rejected） | Accepted（附整改条件） |
| 评审人署名 | BryanTianjx |
| 日期 | 2026-11-29 |

> **签署附注**：整改条件：GAP-EV-01（证据载荷摘要未重算）与 GAP-EV-02（符合性判定直接读取信封自报 `trust_level`，未按 `TrustPolicy` 重算）修复前，**不得宣称任何「外部确认」或「人工授权」级结论**；本 ADR「不得自我提升」的约束在这两项修复前不成立。

### 签署来源与授权依据

- 签署人：BryanTianjx（项目维护者，本仓库 `git config user.name` 的作者身份）。
- 签署依据：维护者在本轮工程会话中明确指示「t_ddd55fe2 收口 签署」，
  授权按本 ADR「结论建议」节所建议的口径定稿。
- 结论口径：Accepted（附整改条件）。
- 说明：「结论建议」是评审材料整理方给出的**建议**，不构成评审结论；
  本节所载结论、署名与日期由签署人本人作出并对其负责。
