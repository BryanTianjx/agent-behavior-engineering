# 证据策略（Evidence Policy）

| 属性 | 内容 |
| --- | --- |
| 文档编号 / 版本 | ABE-POL-EVID-001 / 1.0 |
| 状态 | 生效（治理文档） |
| 上位依据 | ABE-ENG-001 R1.0 §7.3（Evidence Envelope）、§8.3（VerificationReport）、§11（安全与可信边界）、§12.4（验收矩阵）、§12.5（PoC 完成定义）、§14（质量门禁）、§17（风险清单） |
| 关联决策 | [ABE-ADR-008](../adr/ABE-ADR-008-evidence-trust-model.md)（Evidence 信任模型）、[ABE-ADR-009](../adr/ABE-ADR-009-conformance-four-state.md)（Conformance 四态）、[ABE-ADR-006](../adr/ABE-ADR-006-formal-tool-execution.md)（形式化工具运行方式） |
| 关联文档 | [版本兼容与迁移策略](versioning-and-migration-policy.md)、[依赖方向约束](dependency-direction.md) |
| 适用对象 | Validator / Verifier 实现者、Evidence 与 Conformance 实现者、Assurance Bundle 审阅人、接入方 Completion Authority |

---

## 1. 目的与适用范围

### 1.1 目的

本策略把 ABE-ENG-001 中分散的证据约束收敛为一套**可执行判据**，回答四个问题：

1. 一条证据最多能支撑多强的结论？（证据等级）
2. 证据是谁产生的，能信到什么程度？（来源分级）
3. 证据是否完整、可校验、可追溯？（完整性校验）
4. 在什么条件下才允许宣称「符合 / 成功 / 已验证」？（完成判定边界）

### 1.2 适用

- 任何进入 Conformance Check 的 `RuntimeEvent` 与 `EvidenceEnvelope`；
- 任何被写入 `Assurance Bundle`、验证报告或对外交付物的结论；
- 任何由 Agent、Runtime、工具、外部系统或人工提供的证据。

### 1.3 不适用

- **不**判定业务完成。业务完成判定由接入方 Completion Authority 负责（ENG-001 §2 边界表「Completion」行）。
- **不**替代接入方对证据真实性的背书。ABE 只校验结构、摘要、关联与来源分级的一致性。

## 2. 两条独立的轴

证据强度由两个**互相独立**的维度刻画，不得互相替代：

| 轴 | 回答的问题 | 取值来源 | 章节 |
| --- | --- | --- | --- |
| 证据等级（Evidence Grade） | 这条证据在链路中走到了哪一步 | 结构 / 摘要 / 关联 / 独立确认 | §3 |
| 来源分级（Source Grading） | 这条证据是谁产生的 | `producer_kind` → `TrustLevel` | §4 |

一条 `ExternallyConfirmed` 的证据如果摘要不可校验、无法关联到 IR 元素，仍然不能支撑「完整符合」的结论；反之，一条格式完美、关联齐全的 `SelfReported` 证据也不能替代外部确认。

## 3. 证据等级（Evidence Grade）

证据等级描述**单条证据在可核查链路上的完成度**，由低到高：

| 等级 | 名称 | 成立条件 | 可支撑的结论上限 |
| --- | --- | --- | --- |
| **EV-1** | 存在 | `EvidenceEnvelope` 可被读取，`evidence_id` 非空 | 「收到过一条证据声明」 |
| **EV-2** | 结构合法 | 通过 `schemas/evidence/v0.1/evidence.schema.json` 校验；枚举值合法 | 「证据信封结构有效」 |
| **EV-3** | 完整性可校验 | `integrity_digest` 可被重算并一致；重复 `evidence_id` 已按幂等处理 | 「证据内容未被篡改（在摘要算法强度内）」 |
| **EV-4** | 关联可追溯 | `execution_id` / `correlation_id` 命中同一执行；`behavior_element_refs` 可解析到 IR 元素；`tool_call_id` 可对上工具调用 | 「这条证据属于该执行、该行为元素」 |
| **EV-5** | 独立确认 | 满足 EV-4，且来源分级 ≥ `ExternallyConfirmed`，且 `verification_status = verified` | 「该行为已被外部来源独立确认」 |

规则：

- **E-G1** 证据等级只升不降：任何一条证据缺 EV-n 的前提，就不能用它支撑依赖 EV-n 的结论。
- **E-G2** 等级不得由生产者自行标注。`trust_level` 是**声明**，不是**判定**；判定须由 §4 的来源分级重算得出。
- **E-G3** EV-1 / EV-2 不得作为「行为正确」的依据，只能作为「收到 / 格式合法」的依据。

## 4. 来源分级（Source Grading）

来源分级与 `abe_evidence::TrustLevel` 一一对应，顺序即强弱：

| 级 | `TrustLevel` | 语义 | 典型 `producer_kind` |
| --- | --- | --- | --- |
| **S0** | `unverified` | 未受信，不得进入任何肯定结论 | 任意（`verification_status = failed` 时强制落到本级） |
| **S1** | `self_reported` | 自述级：仅代表产生者自己的说法 | `agent`；`tool` 且 `evidence_type ≠ external_confirmation` |
| **S2** | `runtime_observed` | Runtime 观测级：来自可信 Runtime 的执行观测 | `runtime` |
| **S3** | `externally_confirmed` | 外部确认级：来自外部系统或测试框架的独立确认 | `external_system`；`test_harness`；`tool` + `external_confirmation` |
| **S4** | `human_authorized` | 人工授权级：来自人工审批 | `human` |

策略映射（`abe_evidence::TrustPolicy::evaluate`，`crates/abe-evidence/src/trust.rs`）：

| `producer_kind` | `evidence_type` | `verification_status` | 结果 |
| --- | --- | --- | --- |
| 任意 | 任意 | `failed` | `S0 unverified` |
| `agent` | 任意 | 非 `failed` | `S1 self_reported`（**封顶**，即使 `verified` 也不升级） |
| `runtime` | 任意 | 非 `failed` | `S2 runtime_observed` |
| `tool` | `external_confirmation` | 非 `failed` | `S3 externally_confirmed` |
| `tool` | 其他 | 非 `failed` | `S1 self_reported` |
| `external_system` / `test_harness` | 任意 | 非 `failed` | `S3 externally_confirmed` |
| `human` | 任意 | 非 `failed` | `S4 human_authorized` |

规则：

- **S-G1（自述封顶）** Agent 自述永远不高于 `S1`。自述要被采信，必须由 §4 其他来源重新产生证据，而不是给自述加一个更高的 `trust_level`。
- **S-G2（不得自我提升）** 证据可信度不得由 Agent 自己声明提升（ENG-001 §11）。写入方**必须**按 `TrustPolicy` 重算等级，落库的 `trust_level` 只能是重算结果。
- **S-G3（失败降级）** `verification_status = failed` 一律落到 `S0`，不得保留原来源等级。
- **S-G4（trace 不是审计证据）** `tracing` / OpenTelemetry 轨迹用于诊断关联，不自动等同审计证据（ENG-001 §4「可观测性」行）。诊断日志只能作为 EV-1 级存在性线索。

## 5. 完整性校验（Integrity Verification）

完整性校验按以下五步执行，任何一步失败都不产生肯定结论：

### 5.1 结构校验

- 证据信封必须通过 `schemas/evidence/v0.1/evidence.schema.json`；`additionalProperties: false` 意味着**未声明字段不得通过**。
- 枚举字段（`evidence_type` / `producer_kind` / `trust_level` / `verification_status`）必须是已知取值；未知取值按结构错误处理，**不得**降级为默认值。

### 5.2 摘要校验

- `integrity_digest` 必须能用与产生时相同的算法重算并一致；算法与序列化口径必须记录在 `payload_media_type` 与 `source_ref` 可追溯的位置。
- 摘要不一致 ⇒ 证据不可用（EV-2 以下），并产生 `ABE-EVID-*` 级错误。
- `EvidenceEnvelope` 自身**不**证明 payload 真实（ENG-001 §7.3）；摘要只证明「内容与摘要一致」。

### 5.3 幂等与去重

- `evidence_id` 是幂等键。同一 `evidence_id` 重复提交只计一次，并产生 warning 级诊断（`ABE-CONF-*`）。
- 重复提交**不得**被当作「更多证据」抬高证据数量或改变结论（ENG-001 §12.4 POC-012）。

### 5.4 关联校验

| 关联项 | 要求 | 失败后果 |
| --- | --- | --- |
| `execution_id` | 必须命中被检查的执行；跨执行证据不得混入 | 证据不参与本执行判定 |
| `attempt_id` / `tool_call_id` | 声明了就必须能对上对应调用 | 该证据不能支撑工具调用相关结论 |
| `correlation_id` | 与事件流使用同一关联键 | 无法关联 ⇒ 视为不可追溯 |
| `behavior_element_refs` | 每个引用必须能解析到 IR / Contract 元素 | 无法解析 ⇒ 该事件「无法关联 IR 元素」，判定不得为完全符合（ENG-001 §12.4 POC-011） |

### 5.5 强制证据匹配

Contract 中 `evidence_requirements[].required_for_completion = true` 的条目是完成判定的强制项：

- 匹配条件是**证据类型相符** 且 **来源分级 ≥ 要求等级**；
- 任一强制项无匹配证据 ⇒ 判定为 `PARTIAL`，并产生阻塞级诊断「不得宣称完成」（ENG-001 §12.4 POC-010）；
- 强制项只认 EV-4 及以上的证据（见 §3 E-G3），EV-1/EV-2 证据不足以满足强制项。

### 5.6 当前实现状态与差距（实测）

本条是**现状声明**，不是目标声明。以 `9085900` / `f6b2089` 基线的代码实测为准：

| 校验项 | 实现状态 | 证据 |
| --- | --- | --- |
| 结构校验 | 已实现（JSON Schema 2020-12 子集） | `schemas/evidence/v0.1/evidence.schema.json` |
| 幂等去重 | 已实现 | `crates/abe-conformance/src/report.rs`（`seen_evidence`） |
| 强制证据匹配 | 已实现，但**读取信封自带的 `trust_level` 字段**，未按 `TrustPolicy` 重算 | 同上，`e.trust_level >= t` |
| 摘要重算校验 | **未实现**：`integrity_digest` 只被存储与序列化，从未重算比对 | `crates/abe-evidence/src/envelope.rs` |
| `behavior_element_refs` 可解析校验 | **未实现**：只统计是否为空，未解析到 IR 元素 | `crates/abe-conformance/src/report.rs`（`unlinked_events`） |
| `INCONCLUSIVE` 产生路径 | **未实现**：`ConformanceStatus::Inconclusive` 已定义但引擎不会返回 | 同上，判定分支只有三种 |

结论：**当前实现只能稳定达到 EV-3 的部分能力（结构 + 幂等），达不到 EV-4/EV-5。** 因此当前版本**不得**宣称「完整符合」以外的更强结论，且 `CONFORMANT` 的字面含义必须连同本差距一起阅读。差距修复属实现范围，另行开卡，不在本治理文档内处理。

## 6. 完成判定（Completion Determination Boundary）

### 6.1 判定表

| 观测到的事实 | 允许的结论 | 禁止的结论 |
| --- | --- | --- |
| 出现禁止行为 / 非法状态转换 / 非授权动作 | `NON_CONFORMANT` | 「基本符合」「只是个别偏差」 |
| 强制证据缺失、事件无法关联 IR、可观测性不足 | `PARTIAL` | 「完整符合」「成功」（ENG-001 §12.4 POC-010） |
| 事件全部在允许行为内且强制证据齐备 | `CONFORMANT` | 「业务完成」「外部系统正确」 |
| 信息不足以判断（当前引擎尚未产生） | `INCONCLUSIVE` | 任何肯定结论 |
| 未执行证据检查 | 不得给出符合性结论 | 默认通过 |

### 6.2 结论用语边界

- 允许：「在 Contract vX 与所提交事件/证据范围内，观测行为符合 / 不符合 / 部分符合」。
- 禁止：「系统正确」「Agent 完成任务」「行为已证明安全」。
- 每条结论必须能回答三个问题：依据哪份 Contract（含版本与摘要）、覆盖哪些事件与证据、哪些证据等级未达到。

### 6.3 形式化验证结果

外部形式化工具的结果按 `VerificationOutcome` 处理，且**只有 `VERIFIED` 是通过**：

| 结果 | 含义 | 是否可通过 |
| --- | --- | --- |
| `VERIFIED` | 在声明的模型边界与假设内性质成立 | 是 |
| `COUNTEREXAMPLE_FOUND` | 发现反例 | 否 |
| `UNKNOWN` | 结论未知 | **否**（不得映射为通过） |
| `TIMEOUT` | 超出资源限制 | **否** |
| `TOOL_ERROR` | 工具执行失败 | **否** |
| `UNSUPPORTED` | 该性质类型不被支持 | **否**（不得当作「无问题」） |

补充硬约束：

- 外部工具不可用时，结论必须是 `UNKNOWN`，并附「未做任何判断」的假设说明；工具缺失**不得**被解释为「没有发现问题」。
- **模型生成成功 ≠ 模型验证通过。** `abe model generate` 产出原生格式、`abe cross-check` 检出/未检出不一致，都属于结构层面的一致性检查，不构成形式化证明。
- 覆盖率、图形节点数、生成文件数**不得**作为验证结论（ABE-ADR-009；ADR-011 决策 9）。

### 6.4 Completion Authority 边界

- ABE 输出的是**符合性判定输入**，不是业务完成判定（ENG-001 §2）。
- 接入方若要在 ABE 结论之上宣称完成，必须自行补齐 §5.6 列出的未实现校验，并承担由此产生的证据责任。
- `Assurance Bundle` 必须包含：Contract 版本与摘要、Profile 版本、Rule Set 版本、Backend 版本、事件与证据摘要、判定结论与未达等级说明。

## 7. 证据缺口登记（Evidence Gap Register）

| ID | 缺口 | 影响 | 触发条件 | 处置 |
| --- | --- | --- | --- | --- |
| GAP-EV-01 | `integrity_digest` 未重算 | 无法发现 payload 与摘要不一致，EV-3 不可达 | 任何证据导入 | 需实现；在此之前结论不得声称「完整性已验证」 |
| GAP-EV-02 | 信任等级取自信封自述字段 | 生产者可自封 `human_authorized`，绕过 S-G2 | 任何 `evidence.json` 导入 | 需实现 `TrustPolicy` 重算；在此之前对「外部确认/人工授权」类结论标记为待验证 |
| GAP-EV-03 | 未解析 `behavior_element_refs` 到 IR | 关联性只到「非空」粒度，EV-4 不可达 | 任何事件流 | 需实现；在此之前 `CONFORMANT` 不蕴含「可追溯到 IR 元素」 |
| GAP-EV-04 | `INCONCLUSIVE` 无产生路径 | 信息不足时退化为 `PARTIAL`，语义偏强 | 空事件流 / 部分证据 | 需实现；在此之前把 `PARTIAL` 读作「最多部分符合」 |
| GAP-EV-05 | `TrustPolicy` 未在导入路径调用 | 策略与实现脱节 | 所有导入路径 | 与 GAP-EV-02 合并修复 |

缺口登记只记录事实，不替代缺陷跟踪；修复须另开实现卡并附负向测试。

## 8. 变更记录

| 版本 | 日期 | 变更 | 依据 |
| --- | --- | --- | --- |
| 1.0 | 2026-11-28 | 初版：证据等级 / 来源分级 / 完整性校验 / 完成判定边界；登记 5 项实现差距 | ENG-001 §7.3 / §8.3 / §11 / §12.4 / §12.5 / §17；ADR-008 / ADR-009 |
