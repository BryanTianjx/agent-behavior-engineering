# ABE Design Principles & Architectural Boundaries R1.0

| 属性 | 内容 |
|---|---|
| 文档编号 / 版本 | ABE-DES-001 / R1.0 |
| 文档类型 | 设计原则与架构边界汇总规范 |
| 日期 | 2026-12-07 |
| 状态 | Under Review；技术评审建议 Conditional Acceptance；待维护者签署及整改闭环 |
| 适用范围 | ABE 核心架构、模型 Backend、Validator / Verifier、Compiler、Runtime Contract、Evidence、Conformance、Runtime Integration |
| 上位依据 | ABE-ARCH-001 R1.0、ABE-ENG-001 R1.0、ABE-IMPL-001 R1.0 |
| 关联依据 | ABE-ADR-001、007、008、009、011；ABE-AUD-003 R1.0；ABE Development & Release Roadmap R1.0 |\n| 评审记录 | [ABE-DES-001 Architecture Review R1.0](../reviews/ABE-DES-001_Architecture-Review_R1.0.md) |

> **文档效力说明**：本文将既有架构规范和已签署 ADR 中分散的原则集中说明，便于设计评审、实现和审计使用。本文不替代、不修改 ABE-ARCH-001 / ABE-ENG-001 / ABE-IMPL-001 原始基线，不覆盖 ABE-AUD-002 / ABE-AUD-003 审计证据，也不自行改变任何已签署 ADR。若本文与上位规范或已签署 ADR 存在冲突，以既有正式基线为准，并通过 ADR 和规范修订流程处理。

---

## 1. 设计目标

ABE（Agent Behavior Engineering & Assurance System）是一套独立于具体 Agent 模型与 Runtime 的行为建模、分析、验证、契约编译和执行符合性保证基础设施。

ABE 的核心问题不是“如何让 Agent 完成任务”，而是：

1. 如何用机器可处理、可追溯的形式定义 Agent 被允许和被禁止的行为；
2. 如何检查行为规范自身的结构、语义和可形式化性质；
3. 如何把通过门禁的行为规范编译为 Runtime 可消费的契约；
4. 如何由 Runtime 在真实执行时强制执行契约；
5. 如何基于可信来源的执行事件和证据，独立判断观测到的行为是否符合契约；
6. 如何明确结论适用的模型、版本、事件范围、信任边界和未验证假设。

**核心定位：ABE 定义和验证行为规范，并对提交的执行事实作有边界的符合性判定；它不是 Agent Runtime，也不替代 Runtime 的安全强制执行。**

## 2. 核心设计原则

### P01 — Canonical Behavior IR 是唯一权威行为语义来源

- Canonical Behavior IR 是 ABE 内部唯一权威的行为语义事实源。
- MSC、SDL、BPMN、Petri 及可视化视图是从 IR 派生的投影、细化或分析表示，不得成为并列的权威事实源。
- 下游 Validator、Compiler、Contract 和 Conformance 必须能够追溯到 IR 及其版本 / digest。
- 新增建模范式必须声明 IR 映射、映射类型、支持特性、未支持特性和已知语义损失。
- 核心 IR 语义或 Schema 演进必须执行版本兼容评估并遵循 ADR 流程。

**依据**：ABE-ADR-001、ABE-ADR-004、ABE-ADR-005、ABE-ADR-011。

### P02 — 模型中立，Backend 专业化

- IR 不绑定任何单一外部建模工具的 AST、文件格式或运行环境。
- 每个 Backend 只负责其声明范围内的原生模型生成、解析或分析。
- 原生模型与派生可视化必须在类型和用途上区分。
- Backend 必须声明 feature coverage、unsupported features、mapping type 和 semantic losses。
- 转换无法保留的语义不得静默丢弃，也不得伪装为无损转换。

**依据**：ABE-ADR-004、ABE-ADR-005、ABE-ADR-011。

### P03 — 规范、编译、执行和保证分层

ABE 的主链路分为不同责任域：

1. Specification：Canonical IR 表达预期行为；
2. Validation / Verification：检查规范结构、语义、不变量和可形式化性质；
3. Compilation：将合格的 IR 编译为版本化 Runtime Contract 和 Mapping Manifest；
4. Enforcement / Execution：接入 Runtime 消费 Contract，并在动作派发前执行授权和行为约束；
5. Runtime / Adapter：在真实执行边界采集并输出执行事件与证据；\n6. Evidence / Assurance：ABE 接收、校验和关联提交的事件 / 证据，并独立检查其与 Contract 的符合性。

任何层不得以自己的成功状态代替下一层的成功证据。模型生成成功不代表模型已验证；编译成功不代表 Runtime 已执行；Runtime 返回成功不代表业务目标已完成；Conformance 通过也不自动代表外部业务结果正确。执行事件的产生与采集由 Runtime / Adapter / Collector 负责，ABE 不应被描述为真实执行事实的原始采集者；ABE 负责消费、校验、关联和判定。

**依据**：ABE-ADR-007、ABE-ADR-009、ABE-ENG-001。

### P04 — ABE 与 Agent Runtime 保持独立

- ABE 不内嵌 Agent Loop，不负责模型推理、Agent 调度、ToolCall 执行或外部副作用。
- ABE 生成 Runtime Contract；Runtime 负责实际强制执行。
- ABE 可以提供 Reference Runtime，用于验证 Contract 语义和演示拒绝路径，但 Reference Runtime 不等同于真实第三方 Runtime 集成。
- Runtime 必须显式声明支持、实际强制和未强制的 Contract 特性；声明支持不得替代执行证据。
- Runtime Adapter 负责观测和映射 Runtime 事实，不得伪造、推断或补齐未观测到的事件。

**依据**：ABE-ADR-007；ABE-ARCH-001 / ABE-ENG-001 的职责边界。

### P05 — Verification 不等于 Enforcement

- Validator / Formal Verifier 判断行为规范是否满足声明的结构、语义或形式化性质。
- Runtime Enforcement 在实际动作派发路径上实施 Capability、状态、策略和副作用约束。
- 事前阻止违规动作与事后发现违规轨迹是不同控制层，二者不能互相替代。
- 只有 Runtime 能够在副作用发生前可靠拒绝动作，才能声称该约束被执行时强制；仅有 ABE 验证报告或事后 Conformance 检查，不构成 Enforcement。
- ABE 不签发或持有接入方的长期凭据，不替代 Runtime / Security Authority 的身份和 Capability 管理。

**工程判据**：对每个声明为 enforced 的 Contract feature，必须提供真实执行路径和拒绝行为的正向 / 负向证据；否则标记为 declared-but-unenforced 或 unsupported。

### P06 — Evidence Over Self-Report，证据强度必须可解释

- Agent 自述仅是 self-reported evidence，不能自我提升为 Runtime-observed、externally-confirmed 或 human-authorized。
- Evidence Envelope 的存在只证明某个 Producer 提交了该记录，不证明载荷描述的事实必然真实。
- Digest 用于完整性核验，不单独证明 Producer 身份或事件真实性。
- 信任等级必须由 Consumer 根据可信 Producer 身份、Evidence 类型、签名验证、完整性、关联关系和 Trust Policy 计算；不得直接采信 Producer 自报等级。
- Evidence 必须关联 execution、contract、IR、tool call / behavior element 等适用标识；缺少必要关联时降低结论强度或返回非通过状态。
- 签名验证证明特定密钥对数据进行了签署，不自动证明签名者观察到的事件真实、完整或未被绕过。

**依据**：ABE-ADR-008、ABE-ADR-009、architecture/evidence-policy.md。

### P07 — Provenance 必须贯穿完整保证链

目标链路：

`Requirement → Canonical IR → Runtime Contract → Runtime Binding → ToolCall → Runtime Event → Evidence Envelope → Consumer Verification → Conformance Result`

每一跳必须定义稳定标识、版本 / digest、Producer、关联关系和信任边界。Consumer 应能够独立验证关键关联，而不是仅相信 Adapter 或 Agent 的汇总声明。该链路在本文件中是目标架构与验收要求，不表示当前仓库已实现完整链路；在真实 Runtime Collector、Contract Trust Anchor、密码学 Producer Verification 和跨对象绑定完成前，不得宣称端到端 Provenance Verified。

至少应能检测或拒绝：
- IR / Contract digest 不匹配；
- Runtime identity 或 Producer 不可信；
- ToolCall 与 Runtime Event 无法关联；
- 强制事件缺失或被重复提交；
- 事件乱序、重放或跨 Execution 混用；
- 签名无效、密钥未知、撤销或过期；
- 关键证据链断裂或来源无法确认。

**原则**：Evidence 完整性、Producer 身份真实性、事件观测真实性、事件完整性和行为符合性是不同属性，必须分别表达，不能用单一 `verified` 布尔值掩盖。

### P03 / P05 / P06 / P07 当前实现状态（评审校准）

以下状态以当前 main 分支实现、ABE-AUD-003 R1.0 及关联开放 Issue 为依据。**原则作为目标约束成立，不代表实现已达成。**

| 原则 | 架构 / ADR 一致性 | 当前实现证据 | 评审状态 |
|---|---|---|---|
| P03 分层保证链 | 与 ADR-007、ADR-009、ENG-001 分层责任一致 | Compiler 可生成 Contract；Reference Runtime 可执行局部约束；Conformance 可消费事件 / 证据。但真实 Runtime 采集与集成仍缺失（#56），Contract Trust Anchor 仍有缺口（#48） | 原则通过；实现部分 |
| P05 Verification ≠ Enforcement | 与 ADR-007 一致：ABE 生成，Runtime 派发前强制 | `ReferenceRuntime::dispatch` 存在动作 / 状态 / Capability 检查及拒绝测试；这不是第三方 Runtime 的真实 Hook。真实 Runtime Adapter Issue #56 仍开放 | 原则通过；仅参考实现得到证明 |
| P06 Evidence Trust | 与 ADR-008 的来源分级、自述封顶、策略计算和完整性要求一致 | `verify_integrity` / `check_with_payloads` 已提供载荷摘要重算；但 #47 仍指出 `signature_valid` 未被实际消费、过期判断仅按年份、缺少真实 Consumer 验签 / Key Resolution。ADR-008 的 GAP-EV-01/02 与 Evidence Policy §5.6/§7 需同步复核 | 原则通过；实现未通过 |
| P07 Provenance | 与 ADR-007 / ADR-008 / ADR-009 的 Contract、Evidence 和 Conformance 边界一致 | Event / Envelope 已有部分 execution、tool_call、element refs、sequence、timestamp、digest 字段；但真实 Runtime 到 Event / Evidence 的一对一绑定、Contract / IR / Runtime Binding 信任锚点及独立 Consumer 验证仍缺失。#48、#56、#57 开放 | 目标架构通过；端到端实现未通过 |

补充限制：

- P06 的 `TrustPolicy::effective_trust` 不得因存在签名字符串就视为验签成功；`signature_valid`、签名算法、Key ID / Version、撤销状态、完整过期时间及验证者来源必须形成实际验证链。
- Conformance 的 `check()` 不提供 payload bytes 时，摘要完整性属于 `NOT_EVALUATED`；这不能支持 EV-3 / EV-5 或任何已验证完整性的声明。
- P07 当前的字段存在不等于字段间关系已被验证。仅有 `execution_id` / `tool_call_id` / `behavior_element_refs` 字符串，不构成完整 Provenance。
- P03 的 Evidence / Assurance 责任应表述为 ABE 消费和验证 Runtime 提供的事实；原始执行事实由 Runtime / Adapter / Collector 产生。

### P08 — Fail-Closed 与结论强度边界

- 只有明确的 PASS / VERIFIED（且在对应判定域内）才可作为通过。
- UNKNOWN、INCONCLUSIVE、BLOCKED、NOT RUN、SKIPPED、TOOL_ERROR、TIMEOUT 均不得转换为通过。
- 缺失强制证据、未知 Runtime 能力、未验证信任锚点或无法解释的副作用状态，不得输出肯定的符合性结论。
- WAIVED 是经治理批准的风险例外，不等于 PASS；必须披露风险、批准者、责任人、补偿控制和到期时间。
- 任何结论必须标明适用 Contract / Profile / Rule Set 版本、事件和证据范围、验证假设以及未覆盖能力。

**依据**：ABE-ADR-009、ABE-AUD-003、ABE Development & Release Roadmap R1.0。

### P09 — Conformance 不等于业务完成

Conformance 只回答：在给定 Contract、Runtime 身份、事件和 Evidence 范围内，观测到的行为是否符合行为规范。

Conformance 不自动证明：
- Agent 达成了用户的真实业务目标；
- 外部系统状态正确；
- 未采集到的事件没有发生；
- 所有 Runtime 路径都已覆盖；
- 行为在未声明的环境、版本或假设下仍然安全。

业务完成判定由接入方声明的 Completion Authority 负责，并应在 ABE 结论之外补充业务结果证据。

**依据**：ABE-ADR-007、ABE-ADR-009、architecture/evidence-policy.md。

### P10 — Runtime-independent 与能力显式声明

- ABE 核心建模、静态验证和 Contract 生成不得依赖某一个 Agent Runtime 在线可用。
- Runtime Integration 通过 Adapter / Integration Contract 接入，不把具体 Runtime 的内部对象泄漏为 Canonical IR 核心语义。
- 每个 Adapter 必须声明 Runtime / Adapter 版本、事件覆盖、强制能力、未支持事件、采样或丢失策略、Clock 来源和信任边界。
- 不同 Runtime 只在共同、明确声明的语义范围内比较；不能因接口统一而假设执行保证等价。
- 首个真实 Runtime 集成应优先验证端到端证据闭环，而不是追求同时支持多个平台的表面覆盖。

### P11 — 分层架构、单向依赖和最小核心

- Domain / IR 不依赖 API、Storage、具体 Backend 或第三方 CLI。
- 依赖只能指向同层或更低层；禁止循环依赖和通过基础层反向调用上层服务。
- 新增 Crate、Backend、外部工具或服务边界必须说明必要性、依赖方向、兼容策略和维护成本，并遵循 ADR 流程。
- 不为架构完整性而预先实现没有实际验证场景的抽象。
- IR 优先保持最小、稳定、可组合；通过 Profile / Extension / Backend 承载有边界的专业能力。

**依据**：ABE-ENG-001 §5.1、ABE-ADR-002、ABE-ADR-005、architecture/dependency-direction.md。

### P12 — 可追溯、可复现、可审计

- 规范、模型、Contract、Adapter、Evidence、验证报告和发布制品必须具有稳定版本或摘要标识。
- 关键结论必须能够追溯到输入、工具版本、运行环境、假设、测试和 CI 证据。
- 测试结果必须绑定源代码 commit；CI 证据必须可定位到 workflow run 和 artifact。
- 可视化和报告是读取侧派生结果，不得反向成为权威语义来源或保证证据。
- 设计决策、实现状态、测试状态、独立验证状态和发布状态必须分别记录，不能用一个“完成”标签代替。

**依据**：ABE-ADR-001、ABE-ADR-011、ADR 治理规范和 ABE-AUD-003。

---

## 3. 关键架构边界

| 边界 | ABE 负责 | 外部 Runtime / 接入方负责 | 禁止混淆 |
|---|---|---|---|
| 行为语义 | 定义 Canonical IR 与规则 | 消费并绑定执行环境 | Backend 视图不是第二事实源 |
| 规范验证 | Schema、语义、跨模型和形式化验证 | 提供所需模型 / 工具环境 | 生成成功不等于验证通过 |
| 契约 | 编译、版本化、摘要和映射信息 | 解析并执行 Contract | Contract 不是凭据，也不是执行器 |
| 安全强制 | 声明行为约束和所需 Capability | 身份认证、授权、派发前拒绝和副作用控制 | 验证不等于 Enforcement |
| 执行事件 | 定义事件语义、关联和证据要求 | 采集真实事件并声明采集边界 | Agent 自述不等于 Runtime Event |
| Evidence | 定义 Envelope、信任策略和校验规则 | 提供可验证来源及必要签名材料 | Digest 不等于身份真实性 |
| Conformance | 对提交的事件 / 证据作有边界判定 | 提供完整、可关联的事实 | Conformance 不等于业务完成 |
| 业务完成 | 不作最终业务裁决 | Completion Authority 作出决定 | 符合行为规范不保证业务目标达成 |

## 4. 设计原则如何落实为工程判据

| 原则 | 必须存在的工程机制 | 典型负向验证 |
|---|---|---|
| P01 IR 唯一权威 | IR digest、Schema / behavior version、派生映射 | 修改派生模型不得静默改变 IR 语义 |
| P02 Backend 专业化 | Descriptor、feature coverage、semantic loss | 不支持的 IR feature 不得静默丢弃 |
| P03 分层保证链 | 独立 Validator / Compiler / Runtime / Assurance | 上游成功不得自动使下游状态 PASS |
| P04 Runtime 独立 | Adapter Contract、Runtime identity | 无真实 Adapter 时不得声称外部 Runtime 已验证 |
| P05 Verification / Enforcement 分离 | Runtime dispatch guard、Capability check | 违规动作必须在副作用前被拒绝；仅事后发现不算强制 |
| P06 Evidence 信任 | Digest 重算、签名验证、Trust Policy 重算 | 自报 trust level、无效签名、未知 Producer 不得 Trusted |
| P07 Provenance | 稳定关联 ID、版本锚点、Consumer verification | 断链、错绑、重放、跨 Execution 混用不得 Verified |
| P08 Fail-Closed | 明确状态机和 CI Required Checks | UNKNOWN / SKIPPED / NOT RUN 不得计为通过 |
| P09 完成边界 | Conformance 与 Completion Authority 分离 | CONFORMANT 不得自动映射为业务 SUCCESS |
| P10 Runtime 中立 | Adapter capability matrix | 未声明或未采集能力不得推断为已支持 |
| P11 分层和最小核心 | Architecture tests、ADR、依赖门禁 | 循环依赖、非法向上依赖必须失败 |
| P12 可审计 | commit / run / artifact / digest 关联 | 无法定位输入和证据的结论不得作为验收依据 |

## 5. 关键术语和结论边界

| 术语 | 本项目中的含义 | 不代表 |
|---|---|---|
| Validated | 通过指定范围的结构 / 语义校验 | 形式化正确或运行时合规 |
| Formally Verified | 在声明模型、性质和假设下由验证工具得到通过结果 | 现实 Runtime 必然正确 |
| Compiled | 成功生成可解析的 Contract / Mapping Manifest | Runtime 已消费或强制执行 |
| Enforced | Runtime 在真实派发路径实施约束，并有拒绝证据 | 所有其他约束也已强制 |
| Evidence Integrity Verified | 证据载荷与其完整性机制一致 | Producer 身份或事件事实真实 |
| Producer Authenticated | Producer 身份通过指定信任机制验证 | Producer 的所有陈述都真实 |
| Runtime Observed | 指定采集边界实际观测到事件 | 未观测事件不存在 |
| Conformant | 指定 Contract 与证据范围内，观测行为符合规范 | 业务任务成功或系统整体安全 |
| Production Ready | 满足发布路线规定的全部门禁和独立审查 | 对未声明 Runtime / 场景作无限泛化保证 |

上述术语必须结合适用范围、版本和证据使用，不得脱离上下文单独展示为全局保证标签。

## 6. 主要收益、代价与风险

### 6.1 预期收益

- **语义一致性**：单一 IR 减少多模型并行维护造成的语义漂移。
- **可验证性**：行为规范可进入结构、语义、形式化和跨模型检查。
- **执行约束可落地**：Runtime Contract 将规范传递到真实动作派发边界。
- **证据可审计**：Evidence / Provenance 使结论可追溯、可复核。
- **跨 Runtime 复用**：统一行为语义与集成契约降低平台绑定。
- **治理可量化**：明确状态、门禁和证据要求，减少“已实现”被误解为“已验证”。

### 6.2 固有代价

- Canonical IR 和语义映射需要长期版本治理；
- 多 Backend 和形式化工具提高学习、转换和维护成本；
- Runtime Adapter 需要适配各平台事件模型和真实可观测性；
- Evidence Trust 依赖身份、密钥、采集器和消费者验证基础设施；
- Fail-Closed 会在证据缺失或工具不可用时阻塞流程；
- 端到端 Assurance 的测试成本高于单纯的 Prompt / Workflow 测试。

### 6.3 主要风险及控制

| 风险 | 可能后果 | 控制措施 |
|---|---|---|
| IR 过度设计 | 复杂度过高、首期无法交付 | 以真实场景反推最小语义核心；扩展走 Profile / ADR |
| 模型转换语义损失 | 验证对象与真实行为不一致 | 声明映射类型、unsupported features 和 semantic losses |
| 形式化结果过度解读 | 对未建模环境产生虚假安全感 | 绑定模型边界、假设、工具版本和结果状态 |
| Runtime Adapter 观测不完整 | 漏掉关键 ToolCall 或副作用 | 声明 coverage / gaps；缺事件时 fail-closed |
| Evidence 自证 | 伪造或错误证据获得高信任 | Consumer 独立校验身份、签名、摘要和来源 |
| 把 Conformance 当业务成功 | 错误触发完成或结算 | 保留 Completion Authority 边界 |
| 平台抽象过早 | 统一接口掩盖不同 Runtime 能力 | 先完成一个真实 Runtime 闭环，再扩展适配面 |
| 架构范围膨胀 | 同时建设 Runtime、Orchestrator、UI、Formal Tool 等导致主线失焦 | 坚持 ABE 非 Runtime 定位；新增职责必须有 ADR 和场景依据 |

## 7. 对当前研发路线的约束

本文件与 E0–E6 能力轴、R0–R3 发布轴配合使用，不重定义它们。

- **E0–E2 / R0**：优先建立可复现的 IR、模型 Backend、Validator、Compiler、Reference Runtime 和开发者工作流。
- **E3 / R1**：真实执行 TLA+ / Alloy，并确保 UNKNOWN 不被误判；补齐 Evidence Trust、Contract Trust Anchor、Outcome / Clock、Fuzz / Property / Mutation 和跨平台 Storage 保证。
- **E6 / R2**：至少一个真实 Runtime Adapter 完成事件采集、派发约束证据和 Consumer 可独立验证的 Provenance / Conformance 闭环。
- **R3**：在 R2 证据基础上完成独立审查、供应链、兼容、升级、回滚和安全响应要求。

研发优先级应围绕“一个真实 Runtime、一个受约束任务、一份 IR、一份 Contract、一条完整 Evidence 链”验证架构核心，不以增加 Backend 或 Adapter 数量代替闭环成熟度。

## 8. 设计评审检查清单

任何新增架构能力、Crate、Backend、Runtime Adapter 或 Evidence 类型，在评审中至少回答：

1. 是否改变 Canonical IR 的权威语义？若是，是否有 Schema / behavior version 和 ADR？
2. 是否引入第二事实源或绕过 IR 的行为定义？
3. 是否声明映射类型、能力范围和语义损失？
4. 该能力属于规范、验证、编译、执行、证据还是业务完成责任域？
5. 若声称 Runtime enforcement，是否有真实动作派发路径和拒绝负向测试？
6. 若声称 Evidence trusted，是否验证 Producer 身份、签名、完整性、关联和来源？
7. 若声称 Conformant，是否明确 Contract、事件范围、缺失事件和未验证假设？
8. UNKNOWN、INCONCLUSIVE、NOT RUN、SKIPPED 是否保持非通过？
9. 是否保持依赖方向、最小核心和 Runtime-independent 边界？
10. 是否有可复现测试、CI run、artifact 和 commit 级证据？
11. 是否把业务完成、外部系统正确或整体安全错误地归因于 ABE？
12. 是否更新 ADR、规范、README、路线图和相关审计映射？

若上述问题无法回答，新增能力不得以“架构已支持”或“保证已完成”对外声明。

## 9. 规范关系与维护

| 文档 | 职责 | 本文件关系 |
|---|---|---|
| ABE-ARCH-001 R1.0 | 总体架构设计 | 上位架构依据 |
| ABE-ENG-001 R1.0 | 技术选型、Crate 边界、工程约束 | 上位工程规范 |
| ABE-IMPL-001 R1.0 | 实施路线与验收 | 实施基线 |
| ABE-ADR-001 / 007 / 008 / 009 / 011 | 具体架构决策 | 本文件原则的决策依据 |
| ABE-AUD-002 / ABE-AUD-003 | 审计事实与整改基线 | 本文件不得覆盖审计证据 |
| ABE Development & Release Roadmap R1.0 | 能力与发布路线 | 本文件原则的阶段化落实 |
| architecture/evidence-policy.md | Evidence 细则 | P06–P09 的执行规范 |
| architecture/dependency-direction.md | 依赖方向 | P11 的执行规范 |

本文作为补充性设计基线，后续如需改变原则，应提出明确的设计变更，分析与上位规范及现有 ADR 的冲突，完成 ADR 评审后再更新版本。不得通过静默修改本文来绕过架构决策流程。

---

## 变更记录

| 版本 | 日期 | 变更 |
|---|---|---|
| R1.0 | 2026-12-07 | 首版：汇总 Canonical IR、模型中立、分层保证、Runtime 边界、Enforcement、Evidence Trust、Provenance、Fail-Closed、Conformance、跨 Runtime 和治理原则 |
