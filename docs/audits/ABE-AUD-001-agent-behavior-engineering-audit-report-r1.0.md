# ABE-AUD-001 — Agent Behavior Engineering 全面工程审计报告 R1.0

> **状态：历史基线，已被取代。** 本报告是 2026-12-02 的时点记录（基线 `a82a74a`）。
> 当前整改基线为 **[ABE-AUD-002](ABE-AUD-002_全面工程审计与整改基线_R1.0.md)**
> （2026-12-06，基线 `a3c0b9f`，含审计后追记）。保留本文件用于追溯问题演进；
> 后续工作以 AUD-002 为准。

| 字段 | 值 |
|---|---|
| 文档编号 | ABE-AUD-001 |
| 版本 | R1.0 |
| 审计日期 | 2026-12-02 |
| 审计对象 | `BryanTianjx/agent-behavior-engineering` |
| 审计基线 | `main`，Git Tree `a82a74a7ef0387ecd1178ac72b9becd04d56cf03` |
| 方法 | 深度静态工程审查：仓库结构、Rust 源码、测试、CI、Schema、ADR 与工程文档 |
| 结论 | 架构方向通过；可信保证闭环未通过最终验收 |

## 1. 执行摘要

ABE 已形成 Agent 行为规范与可信保证基础设施的工程雏形：以 Canonical IR 为统一语义权威，通过 MSC、SDL、BPMN 等 Backend 提供多视图表达，并建设 Petri、TLA+、Alloy 分析、Runtime Contract、Evidence、Conformance、CLI/API 与 Visualization Workspace。

总体架构方向正确。当前主要风险不是缺少更多建模后端，而是从“模型与验证框架”走向“可复核的端到端保证证据”仍有关键缺口。

建议产品定位为 **Agent Behavior Specification & Assurance Infrastructure**。ABE 负责行为规范、模型验证、Contract 生成、Evidence 校验和 Conformance 评估；外部 Runtime 负责执行；独立 Completion Authority 判断业务完成。ABE 不应演变为通用 Agent Loop，也不应以 Agent 自述替代外部事实或人工授权。

### 1.1 主要优势

1. Canonical IR 作为统一语义权威，避免多个 Backend 成为平行事实源。
2. MSC、SDL、BPMN 的职责边界较清晰，语义损失可显式报告。
3. 已建立 Petri、TLA+、Alloy 等形式化分析方向。
4. 已定义 S0–S4 Evidence Trust 分层，认识到自述、运行时观测、外部确认和人工授权的区别。
5. Runtime Contract 与外部 Runtime 执行职责分离，Completion Authority 独立。
6. Rust Workspace、CI、依赖方向、Schema Fixture、可复现性与前端门禁具有较好工程基础。
7. Visualization Workspace 已超越静态绘图，覆盖模型比较、诊断和 Trace 浏览等方向。

### 1.2 关键风险

- Evidence Envelope 的摘要需要在消费端对实际载荷重新计算和校验。
- Conformance 消费路径与 TrustPolicy 评估存在脱节，可能直接读取 Producer 自报 Trust Level。
- TLA+ / Alloy 真实外部工具执行尚未形成完整、可复核的端到端证据闭环。
- `INCONCLUSIVE` 已定义但当前 Conformance Engine 尚不可达。
- Capability Scope、Runtime Contract 实际强制执行、Durable Execution 外部副作用恢复需要进一步验证。
- Runtime Adapter 不能仅凭自身声明证明事件采集完整性和来源真实性。
- GitHub License 元数据与 Cargo Workspace 许可证声明存在差异。

## 2. 审计范围与限制

### 2.1 审查范围

- Rust Workspace 与 Crate 边界；
- Canonical IR、Schema、Validator、Transform；
- MSC、SDL、BPMN Backend 与解析/生成测试；
- Petri、TLA+、Alloy 分析模块；
- Runtime Contract、Capability Requirement、Reference Runtime；
- Evidence Envelope、Trust Policy、Conformance；
- Runtime Adapter 与集成规范；
- CLI、API、前端 Visualization Workspace；
- GitHub Actions、依赖治理、Schema Fixture、兼容性与可复现性门禁；
- Architecture 文档、Specifications、ADR、Evidence Policy、Versioning/Migration Policy。

### 2.2 限制

本报告是深度静态审计，不是动态安全认证或发布验收。本次未完成：

- 独立本地环境的全量 `cargo test`、`cargo clippy` 和构建；
- TLC、Alloy Analyzer 的真实端到端运行；
- 动态模糊测试、Mutation Testing、完整 Property-based Testing；
- 全仓库逐行人工审查；
- Codex、Hermes、Claude 真实 Runtime 的端到端 Contract Enforcement；
- 崩溃注入、外部副作用不确定结果恢复与多 Runtime 对账；
- 全量 Branch Protection / Ruleset / 历史 Actions 运行核验。

因此，报告将问题区分为已确认差距和待验证风险，不把静态证据不足直接等同于安全漏洞。

## 3. 架构与领域模型

### 3.1 总体架构

约 22 个 Rust Workspace Crate，采用 Modular Monolith。建议继续保持模块化单体，不因 Crate 数量或多 Runtime 目标过早拆分微服务。

依赖方向应保持：

- Domain / IR 不依赖具体 Runtime；
- Backend 依赖 IR 抽象，不反向污染 IR；
- Application 编排领域能力；
- Infrastructure 负责外部工具、持久化和系统集成；
- API / CLI 作为入口，不复制领域规则。

### 3.2 Canonical IR

Canonical IR 是 ABE 的核心资产。应持续验证以下语义覆盖：Goal、Task、State、Transition、Guard、Action、Control Flow、Concurrency、Exception、Retry、Compensation、Timing、Resource、Capability、Human Approval、Evidence Requirement、Completion。

IR 验收不能停留在 Schema 可序列化，应建立三项标准：

1. **Semantic Completeness**：目标行为语义可表达；不支持部分必须显式标识。
2. **Semantic Preservation**：转换前后语义保持程度可判定，语义丢失/弱化必须诊断。
3. **Semantic Traceability**：源模型、IR、Backend、Runtime Event、Evidence、Assurance 之间可追溯。

特别需要保证 Action、Transition、Capability Requirement、Runtime Contract 和 Evidence 之间存在稳定关联。

## 4. 多模型 Backend

| 模型 | 推荐职责 | 边界 |
|---|---|---|
| MSC | 参与者间消息交互和时序 | 不承担完整状态机、资源策略和全部执行约束 |
| SDL | 状态、过程、信号、并发、定时器和状态迁移 | 不代替所有业务流程/治理视图 |
| BPMN | 业务流程、任务编排、网关与参与者 | 不代替底层精确运行时状态 |
| Petri Net | 并发、可达性、死锁和资源竞争分析 | 不作为唯一用户建模语言 |
| TLA+ / Alloy | 系统性质、状态空间与约束的形式化分析 | 不作为所有业务建模的可视化编辑格式 |

MSC 子集当前主要表达 Actors、Messages、Interactions；States、Transitions、Actions、Timing、Concurrency、HTN 等并非完整支持范围。显式语义损失报告是正确设计。建议保持 MSC 为交互视图。

SDL 应重点验证 State / Process / Signal 映射、Guard、Timer/Timeout、并发 Process、异常和终止语义。

现有 CrossModelValidator 与 CV-001 至 CV-010 规则体现了跨模型检查方向。必须保留 Not Evaluated；缺少模型视图不能被当作 Passed。跨模型检查应能定位到源模型与 IR 元素，且不能掩盖语义损失。

## 5. Formal Verification

仓库已有 `abe-formal-tla`、`abe-formal-alloy`、`abe-analysis-petri`，包含投影、工具版本登记、执行器和反例报告基础。项目文档同时披露真实形式化工具尚未在当前环境完成完整执行，部分验证仍返回 `UNKNOWN`。

必须区分：

- Projection implemented；
- Toolchain registered；
- Tool executed；
- Result interpreted；
- Counterexample mapped；
- Evidence persisted。

TLA+ 与 Alloy 均需在受控 CI 环境真实执行正向模型和反例模型；区分 PASS、FAIL、UNKNOWN、TIMEOUT、TOOL_ERROR、NOT_EVALUATED；将反例回映射 IR；保存工具版本、输入摘要、参数、环境、退出码、原始输出和解析结果。

不得把工具未运行、超时或结果未知折算为通过。

## 6. Evidence、Trust 与 Conformance

### 6.1 Trust Model

当前五级 Trust Model 方向合理：

| 等级 | 名称 | 含义 |
|---|---|---|
| S0 | Unverified | 未验证 |
| S1 | SelfReported | 主体自述 |
| S2 | RuntimeObserved | 运行时观测 |
| S3 | ExternallyConfirmed | 外部独立来源确认 |
| S4 | HumanAuthorized | 授权的人类主体确认 |

Evidence Producer 不能通过自报字段自行提升信任等级。消费端必须依据 Producer Identity、Evidence Type、Integrity、Verification Status 和 Trust Policy 重新评估。

### 6.2 ABE-001 — P0：Evidence Digest 未重算

Envelope 存在 `integrity_digest`，但如果消费端只读取 Producer 提供的摘要而不对实际 payload 重新计算，就不能证明载荷完整性。

整改要求：定义 Canonical Serialization、Hash Algorithm 与版本；消费端重新计算并比较；对缺失、格式错误、算法不支持和摘要不匹配分别诊断；区分 Hash Integrity 与数字签名/来源认证；增加篡改负向测试。

### 6.3 ABE-002 — P0：TrustPolicy 与 Conformance 消费路径脱节

TrustPolicy 评估能力存在，但 Conformance 消费路径仍读取 Envelope 生产者自报的 `trust_level`。这会导致策略定义与实际信任决策脱节。

整改要求：消费端根据 Producer、Evidence Type、Verification Status、Integrity Result 与 Policy Version 重算有效等级；自报等级仅作为原始声明；增加伪造高信任、未知 Producer、未签名、过期证据等负向测试。

### 6.4 Conformance 四态

已定义：

- `CONFORMANT`
- `NON_CONFORMANT`
- `PARTIAL`
- `INCONCLUSIVE`

ADR-009 披露 `INCONCLUSIVE` 当前尚不可达，信息不足可能退化为 `PARTIAL`。

建议语义：

| 状态 | 语义 |
|---|---|
| CONFORMANT | 所有强制要求均有充分证据支持 |
| NON_CONFORMANT | 有效证据证明至少一项强制要求被违反 |
| PARTIAL | 部分要求已评估，但整体覆盖不完整 |
| INCONCLUSIVE | 已执行评估，但证据冲突、不充分或无法判定 |

规则级 Not Evaluated 必须保留，不能折叠成整体通过。

## 7. Runtime Contract、Capability 与安全边界

“ABE 定义 Contract，外部 Runtime 执行 Contract，Completion Authority 独立判断业务完成”的边界合理。

- Contract 是行为约束，不是凭据；
- Capability Requirement 是权限需求声明，不等于已授权；
- 授权签发、校验、撤销和审计应由外部 Security/Governance 层负责；
- Runtime 工具调用成功不等于业务目标完成。

### ABE-006 — P1：Capability Scope 映射待核实

审查发现部分 Scope 映射路径可能落为 `None`，需确认其他契约层是否补充了等价约束。重点验证 Resource/Tenant/Project/Object/Action Scope、Expiration、Revocation、Delegation、Least Privilege、Approval、Replay Protection、Idempotency、TOCTOU 和 Audit Trail。无法表达的 Scope 必须 fail closed。

### ABE-009 — P1：真实 Runtime 强制执行尚未验收

Reference Runtime 或静态 Contract 定义不等于真实 Runtime 已完整执行约束。需要真实验证 Contract Load/Digest、Capability/Scope、审批前置条件、状态迁移、非法动作拒绝、事件采集、失败/取消和 Assurance Export。

## 8. Durable Execution

### ABE-007 — P1：外部副作用恢复与对账需完整验证

外部副作用可能已经发生，但本地在收到确认前崩溃。建议采用明确状态机：

`Prepared → Dispatched → Acknowledged | OutcomeUnknown → Reconciled → Completed`

必须覆盖派发前崩溃、外部成功后本地超时、重复派发、幂等、无法对账、取消、补偿和并发恢复。

`OutcomeUnknown` 既不等于失败，也不得默认盲目重试。应通过外部查询、事件确认或人工介入完成对账。

## 9. Runtime Adapter 与 Evidence 来源

### ABE-008 — P1：事件完整性与来源可信性

Adapter 可以采集、规范化和关联事件，但不能仅凭自身声明证明事件未遗漏、未伪造或未篡改。

建议统一 Runtime Adapter Protocol：

1. Capability Declaration；
2. Contract Loader；
3. Contract Enforcement；
4. Event Collector；
5. Evidence Producer；
6. Execution Reconciliation；
7. Assurance Export。

统一关联字段：`execution_id`、`session_id`、`task_id`、`tool_call_id`、`behavior_element_ref`、`contract_digest`、`evidence_id`、`correlation_id`。

时间语义应区分事件发生、Runtime 观测和 Evidence 持久化时间，并记录时钟来源与可信度。建立跨 Runtime Adapter Compatibility Test Suite。

## 10. CLI、API 与可视化工作区

CLI/API 应复用同一 Application/Domain 逻辑，保持错误码、诊断、长时间验证状态、模型摘要、工具链版本和证据引用一致。

建议把 Visualization Workspace 组织为五个工作区：

1. Behavior Modeling；
2. Model Comparison；
3. Verification；
4. Runtime Trace；
5. Assurance。

核心能力是从任意节点反向追溯 Canonical IR、源模型、Runtime Event、Evidence 和 Assurance 结果。可视化不能成为独立于 IR 的第二事实源。

## 11. 工程质量与治理

### 11.1 已有基础

仓库已有 Rust Workspace、`unsafe_code = "forbid"`、Rustfmt/Clippy、Workspace Build/Test、Cargo Audit、依赖方向检查、Schema Fixture、MSC/SDL/BPMN 可复现性检查、前端 Typecheck/Tests/Build 与依赖审计。针对多个 Git Worktree 共用 Cargo Target Directory 的编译产物串扰也已有隔离措施。

### 11.2 建议增强

- Property-based Testing；
- Mutation Testing；
- MSC/SDL/BPMN Parser Fuzzing；
- Differential Testing；
- Formal Tool CI；
- Runtime Contract Integration Tests；
- Durable Recovery Tests；
- SBOM / License Gate；
- Release Gate。

### 11.3 ABE-010 — P1：许可证声明不一致

本次读取的 GitHub Repository 元数据为 `NOASSERTION`，Cargo Workspace 声明为 `Apache-2.0`。需要核对 `LICENSE` 实际法律文本，并统一 LICENSE、Cargo Manifest、GitHub Metadata、SBOM 和依赖许可证报告。许可证选择必须由项目负责人确认，不能由自动化执行者擅自决定。

### 11.4 ABE-012 — P2：ADR 实施状态追溯

ADR 的 Accepted 不等于已实现。建议统一状态：

`Proposed → Accepted → Implemented → Tested → Verified → Released`

每次状态变更关联代码/Commit、测试、CI Run、验证报告、版本与迁移说明。

## 12. 问题清单

| ID | 优先级 | 问题 | 证据判断 |
|---|---|---|---|
| ABE-001 | P0 | Evidence Digest 未在消费端重算 | 已确认实现差距 |
| ABE-002 | P0 | Conformance 消费 Producer 自报 Trust Level | 已确认信任路径脱节 |
| ABE-003 | P0 | TLA+ 真实验证闭环未完成 | 项目文档已披露 |
| ABE-004 | P0 | Alloy 真实验证闭环未完成 | 项目文档已披露 |
| ABE-005 | P1 | INCONCLUSIVE 状态不可达 | ADR 已披露 |
| ABE-006 | P1 | Capability Scope 映射可能丢失 | 待端到端核实 |
| ABE-007 | P1 | Durable Execution 外部副作用恢复未完整验证 | 待动态验证 |
| ABE-008 | P1 | Runtime Adapter 事件完整性/来源可信性不足 | 设计风险待验证 |
| ABE-009 | P1 | Runtime Contract 真实强制执行未验收 | 待集成验证 |
| ABE-010 | P1 | GitHub License 与 Cargo 声明不一致 | 已确认元数据差异 |
| ABE-011 | P2 | Mutation/Fuzz/Property 测试体系不足 | 工程增强项 |
| ABE-012 | P2 | ADR 到代码/测试/发布证据追溯不足 | 治理增强项 |

数量：P0 4 项、P1 6 项、P2 2 项。该分类不是漏洞计数。

## 13. 整改路线

### Phase 1 — Evidence Trust Closure
完成 ABE-001、ABE-002：摘要重算、TrustPolicy 重算、自报等级隔离、负向测试、INCONCLUSIVE 路径和规则级 Not Evaluated。

### Phase 2 — Formal Verification Closure
完成 ABE-003、ABE-004：TLC/Alloy 受控执行、工具锁定、结果状态区分、反例回映射和 Evidence 持久化。

### Phase 3 — Runtime Enforcement & Durable Execution
完成 ABE-005 至 ABE-009：Capability Scope、Adapter Protocol、外部副作用恢复、真实 Runtime Contract Enforcement 和跨 Runtime 测试。

### Phase 4 — Assurance & Release Governance
完成 ABE-010 至 ABE-012：许可证一致性、ADR 追溯、Mutation/Fuzz/Property、SBOM 和 Release Gate。

当前不建议优先扩张大量 Backend、开发完整 Agent Runtime、过早拆微服务或大规模重写 Workspace。优先关闭保证链路。

## 14. 最终审计意见

ABE 的总体技术路线值得继续推进。项目已经具备统一行为语义、多模型 Backend、验证模块、Runtime Contract、Evidence 和工程治理基础。当前最重要的工作不是扩张功能面，而是关闭 Evidence Trust 与 Formal Verification 两条核心保证链路，并通过真实 Runtime 集成验证 Contract Enforcement 和 Durable Execution。

**审计结论：架构方向通过；可信保证闭环未通过最终验收。**

下一阶段应以可复现执行证据和端到端验收结果作为完成标准，而不是模块数量、接口数量或文档数量。对应整改任务已拆解为 ABE-001 至 ABE-012，详见 [ABE-PLAN-001 整改实施计划](../plans/ABE-PLAN-001-hardening-implementation-plan-r1.0.md)。
