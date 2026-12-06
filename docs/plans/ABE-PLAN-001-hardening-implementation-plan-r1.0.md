# ABE-PLAN-001 — ABE-001 至 ABE-012 整改实施计划 R1.0

> **状态：历史计划，已被取代。** 本计划基于 [ABE-AUD-001](../audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md)
> （基线 `a82a74a`）。当前整改基线为
> **[ABE-AUD-002](../audits/ABE-AUD-002_全面工程审计与整改基线_R1.0.md)**（基线 `a3c0b9f`），
> 其 §7 路线图取代本计划的阶段划分。本文件保留用于追溯 Issue #4–#15 的原始拆分依据。

| 字段 | 值 |
|---|---|
| 文档编号 | ABE-PLAN-001 |
| 版本 | R1.0 |
| 日期 | 2026-12-02 |
| 适用仓库 | BryanTianjx/agent-behavior-engineering |
| 基线分支 | main |
| 关联审计 | ABE-AUD-001 |
| 目标 | 将审计问题转化为可并行实施、可独立验收的 GitHub 工程任务 |
| 执行原则 | 先证据与信任闭环，再形式化执行，再 Runtime 强制执行，最后治理增强 |

## 1. 执行摘要

本计划把 ABE-AUD-001 中 ABE-001 至 ABE-012 转换为 12 个独立 GitHub Issue。每个 Issue 均要求提供：

- 代码定位（初始定位，实施前必须复核当前分支）；
- 明确整改范围与非目标；
- 可执行的负向测试；
- 可复核的验收证据；
- 依赖关系、并行建议与完成定义。

Issue 是执行任务的唯一状态入口；本文件是跨任务的计划、依赖和验收总览。不得仅通过修改文档、增加字段或让测试通过来宣告完成，必须提交实现、测试和运行证据。

**重要边界：** 本计划不授权自动提交、推送、合并或发布。Hermes/Codex 可以在各自隔离 Worktree/分支中实施并提交本地变更；任何 GitHub Push、PR Merge、Release 均须由项目负责人另行批准。

## 2. 任务总览

| Task ID | 优先级 | Issue 标题 | 主工作流 | 依赖 |
|---|---|---|---|---|
| ABE-001 | P0 | Recompute and verify Evidence Envelope integrity digest | Evidence | 无 |
| ABE-002 | P0 | Enforce consumer-side TrustPolicy evaluation in Conformance | Evidence | ABE-001 |
| ABE-003 | P0 | Execute TLA+ verification end-to-end in controlled CI | Formal | 无 |
| ABE-004 | P0 | Execute Alloy verification end-to-end in controlled CI | Formal | 无 |
| ABE-005 | P1 | Implement reachable four-state Conformance semantics | Evidence | ABE-001, ABE-002 |
| ABE-006 | P1 | Preserve and enforce Capability Scope end-to-end | Runtime Security | 无 |
| ABE-007 | P1 | Verify Durable Execution recovery for uncertain external side effects | Runtime Reliability | ABE-006 |
| ABE-008 | P1 | Define Runtime Adapter evidence provenance and integrity contract | Runtime Evidence | ABE-001, ABE-002 |
| ABE-009 | P1 | Prove Runtime Contract enforcement in real adapters | Runtime Integration | ABE-006, ABE-008 |
| ABE-010 | P1 | Reconcile repository, Cargo and package license declarations | Governance | 无 |
| ABE-011 | P2 | Add mutation, fuzz and property-based quality gates | Quality | P0/P1 core fixes |
| ABE-012 | P2 | Trace ADR implementation status to code, tests and release evidence | Governance | ABE-001–010 |

优先级解释：P0 为可信保证核心链路阻断项；P1 为 Runtime、安全与产品化前必须关闭的风险；P2 为持续质量和治理增强项。

## 3. GitHub Issue 任务定义

以下代码定位为本次审计时的初始定位。执行者必须先检查目标分支最新代码，确认符号和调用链；若路径变化，应在 Issue 中更新定位，不得机械照搬。

### ABE-001 — P0：Evidence Envelope 完整性摘要消费端校验

**初始代码定位**
- `crates/abe-evidence/src/envelope.rs`
- `crates/abe-evidence/src/binding.rs`
- `crates/abe-evidence/src/lib.rs`
- `schemas/evidence/v0.1/evidence.schema.json`
- `fixtures/conformance/forged-digest/**`
- `crates/abe-conformance/src/payload.rs`
- `crates/abe-conformance/tests/negative_trajectories.rs`

**问题与整改任务**
1. 明确 Evidence Envelope 的规范化序列化规则、摘要算法标识、摘要覆盖字段和版本策略。
2. 在 Evidence 被 Conformance 消费前，对实际 payload 重新计算摘要并与 Envelope 声明值比较。
3. 将摘要缺失、格式非法、算法不支持、摘要不匹配定义为不同的诊断/错误类别。
4. 区分 Hash Integrity 与数字签名/来源认证，不得将摘要匹配解释为 Producer 身份可信。
5. 更新 Schema、Fixture、API 错误语义和文档。

**负向测试**
- payload 被修改但保留原 digest；
- digest 被替换为任意值；
- payload 字段顺序或空白变化但规范化后语义相同；
- 未知算法、非法摘要长度、缺失摘要；
- 嵌套 payload 修改；
- 空 payload 与边界大小 payload。

**验收证据**
- 单元与集成测试证明消费端执行重新计算；
- 上述篡改场景均失败且错误类型稳定；
- Canonical Serialization 与 Hash Algorithm 文档；
- CI 测试日志及一个完整的篡改负向 Fixture；
- Assurance 输出包含验证结果与使用的摘要算法/版本。

**完成定义**：任何 Evidence 消费路径都不能仅信任 Producer 提供的 digest 字段。

### ABE-002 — P0：Conformance 必须在消费端重新评估 TrustPolicy

**初始代码定位**
- `crates/abe-evidence/src/trust.rs`
- `crates/abe-evidence/src/envelope.rs`
- `crates/abe-conformance/src/analysis.rs`
- `crates/abe-conformance/src/security_view.rs`
- `crates/abe-conformance/src/report.rs`
- `fixtures/conformance/trust-escalation/**`
- `fixtures/expected-diagnostics/trust-escalation.json`

**问题与整改任务**
1. 找出 Conformance 读取 `EvidenceEnvelope.trust_level` 的全部消费点。
2. 将 TrustPolicy 评估设为消费端唯一等级决策入口。
3. 根据 Producer Identity、Evidence Type、Integrity Result、Verification Status、签名/来源认证和 Policy Version 计算有效 Trust Level。
4. Producer 自报等级仅作为原始声明保留，不参与授权或 Conformance 结论。
5. 报告中记录实际采用的 Trust Policy 版本、有效等级及降级/拒绝原因。

**负向测试**
- Producer 声明 S4，但无人工授权证据；
- 未知 Producer 声明 S3/S4；
- 自述证据伪装为 RuntimeObserved；
- Evidence 完整性失败但声明高 Trust Level；
- 过期/撤销的 Producer 凭证；
- TrustPolicy 缺失或版本不兼容。

**验收证据**
- Trust Escalation Fixture 由拒绝/降级结果覆盖；
- 测试证明修改 Producer 自报等级不会提升最终有效等级；
- TrustPolicy 评估单测、Conformance 集成测试；
- 报告中包含 policy version 和 evaluation rationale。

**完成定义**：不存在任何 Conformance 决策路径直接将 Producer 自报 Trust Level 当作可信等级。

### ABE-003 — P0：TLA+ 真实工具执行闭环

**初始代码定位**
- `crates/abe-formal-tla/src/projector.rs`
- `crates/abe-formal-tla/src/runner.rs`
- `crates/abe-formal-tla/src/toolchain.rs`
- `crates/abe-formal-tla/src/verifier.rs`
- `crates/abe-formal-tla/src/counterexample.rs`
- `tools/tla/README.md`
- `tools/tla/tool.lock.json`
- `crates/abe-formal-tla/tests/**`
- `crates/abe-cli/tests/verify_cli.rs`

**整改任务**
1. 在受控 CI 环境安装并校验锁定版本的 TLC。
2. 验证工具下载/安装来源、版本、文件摘要和运行参数。
3. 实际运行正向模型与预期失败模型。
4. 解析 TLC 结果，区分 PASS、FAIL、UNKNOWN、TIMEOUT、TOOL_ERROR、NOT_EVALUATED。
5. 将 counterexample state/trace 映射回 Canonical IR 元素。
6. 保存输入模型摘要、工具版本、命令参数、运行环境、退出码、原始输出与结构化结果。

**负向测试**
- TLC 不存在；
- 工具摘要不匹配；
- 模型语法错误；
- 已知 invariant violation；
- 执行超时；
- 输出无法解析；
- 反例引用不存在的 IR 元素。

**验收证据**
- CI 中真实 TLC 执行记录；
- 正向模型 PASS、负向模型 FAIL；
- 工具版本和摘要校验记录；
- 反例回映射测试；
- 可复现的 Formal Verification Evidence Bundle。

**完成定义**：不再以投影成功或模拟结果代表 TLA+ 已验证；必须有真实工具执行结果。

### ABE-004 — P0：Alloy 真实工具执行闭环

**初始代码定位**
- `crates/abe-formal-alloy/src/projector.rs`
- `crates/abe-formal-alloy/src/runner.rs`
- `crates/abe-formal-alloy/src/toolchain.rs`
- `crates/abe-formal-alloy/src/verifier.rs`
- `crates/abe-formal-alloy/src/counterexample.rs`
- `tools/alloy/README.md`
- `tools/alloy/tool.lock.json`
- `crates/abe-formal-alloy/tests/**`

**整改任务**
1. 在受控 CI 中安装并校验锁定版本的 Alloy Analyzer。
2. 真实执行 satisfiable 与 unsatisfiable/反例模型。
3. 明确 Scope、命令参数和求解器配置。
4. 区分 PASS、FAIL、UNKNOWN、TIMEOUT、TOOL_ERROR、NOT_EVALUATED。
5. 解析实例/反例并映射到 IR 元素。
6. 形成可复现执行证据。

**负向测试**
- 工具缺失或摘要错误；
- Alloy 模型语法错误；
- 预期可满足模型却无实例；
- 预期违反断言的模型未报告反例；
- 超时、非零退出码、输出格式变化；
- 反例映射目标缺失。

**验收证据**
- CI 真实 Alloy 执行记录；
- 正反向模型测试；
- 工具版本、摘要、Scope 与求解器参数；
- 实例/反例回映射测试；
- 结构化执行报告与原始输出。

**完成定义**：Alloy 结果来自实际锁定工具执行，并能被结构化解释和追溯。

### ABE-005 — P1：实现可达的四态 Conformance 语义

**初始代码定位**
- `crates/abe-conformance/src/analysis.rs`
- `crates/abe-conformance/src/report.rs`
- `crates/abe-conformance/src/assurance_view.rs`
- `crates/abe-conformance/tests/**`
- `docs/adr/ABE-ADR-009-conformance-four-state.md`
- `fixtures/conformance/missing-events/**`
- `fixtures/conformance/clock-skew/**`

**整改任务**
1. 明确 CONFORMANT、NON_CONFORMANT、PARTIAL、INCONCLUSIVE 的判定规则。
2. 将证据不足、冲突、不可判定与覆盖不完整分开。
3. 保留 Rule-level Not Evaluated，禁止将未执行检查折算为 Passed。
4. 定义多规则聚合优先级与冲突处理。
5. 同步 CLI/API/Report/Schema 的状态语义。

**负向测试**
- 强制证据缺失；
- 不同来源证据冲突；
- 关键证据过期；
- 某些规则未评估；
- 仅可证明部分要求；
- 明确违规证据与未知证据同时存在。

**验收证据**
- 四态决策表与状态机测试；
- 每个状态至少一个正向 Fixture；
- Not Evaluated 不会产生虚假通过的回归测试；
- API/CLI 输出一致性测试；
- ADR-009 更新及迁移说明。

**完成定义**：四态均可通过真实输入条件触发，且聚合语义稳定、可解释。

### ABE-006 — P1：Capability Scope 端到端保留与执行

**初始代码定位**
- `crates/abe-ir/**`（Capability / Action 领域类型）
- `crates/abe-validator/**`
- `crates/abe-transform/**`
- `crates/abe-application/**`（Contract 生成调用链）
- `schemas/runtime-contract/v0.1/runtime-contract.schema.json`
- `integrations/runtime-contract/capability-declaration.md`
- `crates/abe-conformance/tests/reference_runtime_poc.rs`
- `fixtures/expected-diagnostics/high-risk-without-capability.json`

**整改任务**
1. 绘制 Capability Requirement 从 IR → Validator → Transform → Runtime Contract → Adapter 的字段映射。
2. 查明 Scope 映射为 None 的实际路径，区分“无 Scope”与“未提供/丢失”。
3. 为 Resource、Tenant、Project、Object、Action Scope 定义规范语义。
4. 增加 Expiration、Revocation、Delegation、Least Privilege 与 Approval Requirement 的契约表达。
5. 对不支持或无法表达的 Scope 生成阻断性诊断，不允许静默放宽权限。

**负向测试**
- Scope 在任一转换阶段丢失；
- 资源 A 的 Capability 被用于资源 B；
- Tenant 越权；
- 过期或撤销的 Capability；
- Action 不匹配；
- 缺少强制人工审批；
- 空 Scope 被误解释为无限 Scope。

**验收证据**
- 字段级映射矩阵；
- IR 到 Runtime Contract 往返/快照测试；
- 越权与 Scope 丢失负向测试；
- Reference Runtime 拒绝记录；
- Schema 兼容性报告。

**完成定义**：权限范围从 IR 到 Runtime 执行边界不丢失、不扩大，无法表达时 fail closed。

### ABE-007 — P1：Durable Execution 外部副作用恢复验证

**初始代码定位**
- `examples/durable-toolcall/README.md`
- `examples/durable-toolcall/fixtures/success/**`
- `examples/durable-toolcall/fixtures/unknown-outcome/**`
- `crates/abe-conformance/src/runtime.rs`
- `crates/abe-conformance/src/events.rs`
- `crates/abe-conformance/tests/runtime_trace.rs`
- 具体 Durable Execution 状态机/持久化实现（执行者需通过符号检索确认）

**整改任务**
1. 定义 Prepared、Dispatched、Acknowledged、OutcomeUnknown、Reconciled、Completed 等状态及合法迁移。
2. 明确持久化边界、外部请求 ID、幂等键和恢复策略。
3. 对 OutcomeUnknown 禁止无条件自动重试。
4. 定义查询对账、外部事件确认、人工介入与补偿路径。
5. 增加进程崩溃注入和恢复测试。

**负向测试**
- Dispatch 前崩溃；
- 外部成功后本地确认前崩溃；
- 响应超时但外部实际成功；
- 恢复后重复派发；
- 幂等键冲突；
- 外部系统无法查询结果；
- 取消与补偿竞争；
- 多 Worker 同时恢复同一动作。

**验收证据**
- 状态机与故障矩阵；
- 故障注入测试日志；
- 外部副作用不会被错误重复执行的证明；
- OutcomeUnknown 对账记录；
- 恢复后 Evidence 与原 execution_id 关联。

**完成定义**：对外部副作用结果不确定的场景有明确、可测试且安全的恢复路径。

### ABE-008 — P1：Runtime Adapter Evidence 来源与完整性契约

**初始代码定位**
- `integrations/runtime-contract/README.md`
- `integrations/runtime-contract/events.example.json`
- `integrations/runtime-contract/evidence.example.json`
- `integrations/{codex,hermes,claude,generic}/**`
- `crates/abe-evidence/src/**`
- `crates/abe-conformance/src/events.rs`
- `docs/architecture/evidence-policy.md`

**整改任务**
1. 统一 Adapter Protocol：Capability Declaration、Contract Loader、Enforcement、Event Collector、Evidence Producer、Reconciliation、Assurance Export。
2. 统一 execution/session/task/tool-call/behavior-element/contract/evidence/correlation 标识。
3. 区分 event_time、observed_at、persisted_at 与 clock source。
4. 定义 Adapter 身份、Runtime 身份、事件来源和采集完整性声明。
5. 明确 Adapter 自报完整性不能自动提升 Evidence Trust。
6. 定义丢事件、重复事件、乱序事件和时钟偏差的处理策略。

**负向测试**
- 缺少 correlation ID；
- 伪造 Runtime identity；
- 事件序号缺口；
- 重复/乱序事件；
- 时钟偏差超限；
- Adapter 自报 S3/S4；
- Evidence 与 Contract Digest 不匹配。

**验收证据**
- Adapter Protocol 规范与 Schema；
- Codex/Hermes/Claude/Generic 示例迁移；
- 事件乱序、丢失、伪造测试；
- 来源信任与完整性策略测试；
- 版本兼容矩阵。

**完成定义**：各 Runtime Adapter 输出统一且可审计的事件/证据契约，来源可信度由消费端策略判定。

### ABE-009 — P1：真实 Runtime 的 Contract Enforcement 集成验证

**初始代码定位**
- `integrations/codex/**`
- `integrations/hermes/**`
- `integrations/claude/**`
- `integrations/runtime-contract/**`
- `crates/abe-conformance/src/runtime.rs`
- `crates/abe-conformance/tests/reference_runtime_poc.rs`
- `docs/adr/ABE-ADR-007-runtime-contract-responsibility.md`

**整改任务**
1. 选择至少一个真实 Runtime 作为首个端到端适配器验收目标。
2. 验证 Contract Load、Digest、状态约束、Capability、Scope、Approval Gate。
3. 对不合规 ToolCall 实施真实阻断，而非仅记录警告。
4. 采集 Runtime Event 并生成 Evidence。
5. 运行 Conformance 并导出可复核 Assurance Bundle。
6. 明确 Runtime 不支持的约束并 fail closed 或报告明确的 Enforcement Gap。

**负向测试**
- Contract 缺失/摘要错误；
- 非法状态迁移；
- 未授权 ToolCall；
- Scope 不匹配；
- 人工审批未完成；
- Runtime Hook 被绕过或未触发；
- ToolCall 成功但无有效 Evidence；
- Adapter 断连/事件缺失。

**验收证据**
- 真实 Runtime 版本与配置；
- 不合规动作被阻断的录屏/日志/测试报告；
- 合规动作执行和 Evidence；
- Conformance 结果；
- Enforcement Coverage Matrix；
- 端到端可复现脚本。

**完成定义**：至少一个真实 Runtime 证明 Contract 不只是描述性文档，而是实际执行边界。

### ABE-010 — P1：统一许可证声明与供应链元数据

**初始代码定位**
- `LICENSE`
- `Cargo.toml`
- 各 `crates/*/Cargo.toml`
- GitHub Repository License Metadata
- CI 依赖审计 Workflow：`.github/workflows/ci.yml`

**整改任务**
1. 由项目负责人确认实际希望采用的许可证及适用范围。
2. 核对 LICENSE 正文与 SPDX 标识是否一致。
3. 统一 Workspace、Crate、README、GitHub Metadata 与 SBOM 声明。
4. 增加 CI 检查，发现声明冲突时失败。
5. 检查依赖许可证兼容性与 NOTICE 要求。

**负向测试**
- LICENSE 正文与 Cargo SPDX 字段不一致；
- 某 Crate 覆盖成不同许可证；
- 未声明许可证；
- 依赖许可证不兼容或缺少 NOTICE。

**验收证据**
- 项目负责人确认的许可证决策；
- LICENSE 正文；
- 各 Cargo Manifest 与 GitHub Metadata；
- SBOM / License Report；
- CI 冲突检测测试。

**完成定义**：仓库法律文本、包元数据和发布材料一致。不得由执行 Agent 擅自替项目负责人作许可证选择。

### ABE-011 — P2：Property、Mutation 与 Fuzz Testing

**初始代码定位**
- `crates/abe-ir/**`
- `crates/abe-validator/**`
- `crates/abe-transform/**`
- `crates/abe-backend-msc/**`
- `crates/abe-backend-sdl/**`
- `crates/abe-backend-bpmn/**`
- `.github/workflows/ci.yml`

**整改任务**
1. 为 IR 序列化/反序列化、Validator、Transform、Parser 定义 Property。
2. 对 MSC/SDL/BPMN Parser 建立 fuzz target 与 corpus 管理。
3. 对关键语义分支引入 Mutation Testing，优先覆盖 Evidence、Trust、Conformance、Capability。
4. 建立可重复的 CI 执行策略，区分 PR 快速门禁与定期深度测试。
5. 保存崩溃样本、回归 Fixture 和覆盖率基线。

**负向测试**
- Parser 畸形输入、深度嵌套、超大输入；
- IR round-trip 破坏字段；
- Transform 非幂等/语义漂移；
- Mutation 注入后测试仍全部通过；
- Fuzz 发现的历史 crash 未进入回归 corpus。

**验收证据**
- Property Test 规格与运行报告；
- Fuzz target、Corpus 和运行时长；
- Mutation Score 与未杀死 Mutant 的解释；
- CI Workflow 与回归样本；
- 安全资源上限测试。

**完成定义**：核心语义模块具备可持续运行的属性、变异与模糊测试体系，而非一次性运行截图。

### ABE-012 — P2：ADR 决策到代码、测试和发布证据追溯

**初始代码定位**
- `docs/adr/README.md`
- `docs/adr/ABE-ADR-001-canonical-ir-authority.md` 至 `ABE-ADR-012-frontend-visualization-workspace.md`
- `docs/guides/adr-process.md`
- `docs/architecture/versioning-and-migration-policy.md`
- `CHANGELOG.md`
- `.github/workflows/**`

**整改任务**
1. 定义 Proposed、Accepted、Implemented、Tested、Verified、Released 状态。
2. 为 ADR 增加实施证据字段：代码路径/Commit、测试、CI Run、验证报告、Release。
3. 定义状态迁移规则与过期/撤销决策的处理方式。
4. 增加自动检查，避免 ADR 标记 Verified 却没有测试/验证证据。
5. 将 ADR 与 ABE Issue、Milestone、Release Notes 关联。

**负向测试**
- ADR 标记 Implemented 但无代码引用；
- ADR 标记 Tested 但无测试引用；
- ADR 标记 Verified 但无验证证据；
- ADR 引用不存在的路径/测试；
- 决策已被新 ADR 取代但仍标为当前有效。

**验收证据**
- ADR 模板与流程更新；
- 现有 ADR 迁移清单；
- CI 自动检查；
- 一份从 ADR 到代码、测试、CI、Release 的完整追溯样例。

**完成定义**：关键架构决策的生命周期和实施状态可审计，不再仅依赖人工口头判断。

## 4. Hermes / Codex 并行实施编排

### 4.1 并行工作流

| Workstream | 任务 | 建议执行单元 | 并行策略 |
|---|---|---|---|
| W1 Evidence Integrity | ABE-001 | 独立 Agent | 单独分支；优先完成 |
| W2 Trust & Conformance | ABE-002、ABE-005 | 独立 Agent | ABE-001 接口稳定后开始集成；可先做设计/测试 |
| W3 Formal TLA+ | ABE-003 | 独立 Agent | 与 W1/W2 完全并行 |
| W4 Formal Alloy | ABE-004 | 独立 Agent | 与 W1/W2/W3 完全并行 |
| W5 Capability & Recovery | ABE-006、ABE-007 | 独立 Agent | 先 Scope 契约，再 Durable Recovery |
| W6 Adapter & Runtime | ABE-008、ABE-009 | 独立 Agent | 先 Adapter 协议，再真实 Runtime 验收 |
| W7 Governance | ABE-010、ABE-012 | 独立 Agent | ABE-010 需人类确认许可证；ABE-012 可并行 |
| W8 Test Engineering | ABE-011 | 独立 Agent | 在核心 API/语义稳定后完善质量门禁 |

### 4.2 Worktree 与分支规则

- 每个 Workstream 使用独立 Git Worktree 和独立分支。
- 禁止多个 Agent 同时写同一文件；共享文件变更必须先声明并协调。
- 优先采用单任务单分支；ABE-001/002/005 等有依赖任务不得在接口未稳定时强行合并。
- 每个 Agent 开始前先读取本计划、对应 Issue、ADR 和目标代码。
- 共享 Cargo Target Directory 时必须遵守仓库现有 Worktree 隔离脚本/配置，避免编译产物串扰。
- Agent 只提交本地变更和测试证据；不自动 Push、Merge、Release。
- 不得修改与任务无关的文件，不得通过放宽测试或删除 Fixture 让门禁通过。

### 4.3 Agent 交付格式

每个 Agent 完成后必须提交：

1. **Change Summary**：改动文件和行为变化；
2. **Code Traceability**：Issue 条目到具体模块/符号；
3. **Tests**：新增/修改测试及命令；
4. **Negative Test Results**：逐项列出攻击/异常输入与预期结果；
5. **Evidence**：CI 日志、真实工具输出、Fixture、报告或复现脚本；
6. **Known Limitations**：尚未支持的情况；
7. **Compatibility**：Schema/IR/Contract 迁移影响；
8. **Local Commit**：本地提交 SHA（如项目负责人允许 Agent 本地提交）。

禁止只回复“已完成”或只提供测试通过截图。

## 5. 全局验收门禁

### Gate G0 — Evidence Trust

- ABE-001 与 ABE-002 完成；
- 篡改 Evidence、伪造 Trust Level、未知来源均不能通过；
- Conformance 结果包含 Policy Version 与 Integrity Result。

### Gate G1 — Formal Verification

- ABE-003 与 ABE-004 完成；
- 真实工具在 CI 执行；
- 正向/反向模型测试通过；
- UNKNOWN、TIMEOUT、TOOL_ERROR 不得转换为 PASS；
- 反例可追溯到 IR。

### Gate G2 — Runtime Safety

- ABE-005 至 ABE-009 完成；
- 四态 Conformance 可达；
- Capability Scope fail closed；
- Durable Execution 不会对 OutcomeUnknown 盲目重试；
- 至少一个真实 Runtime 端到端阻断不合规动作。

### Gate G3 — Governance & Release

- ABE-010 至 ABE-012 完成；
- 许可证元数据一致；
- ADR 追溯检查可自动执行；
- 质量门禁有可重复执行记录；
- Release Assurance Bundle 完整。

## 6. 推荐执行顺序

1. 第一批并行启动：ABE-001、ABE-003、ABE-004、ABE-010（许可证选择需人类决策）。
2. 第二批：ABE-002、ABE-006、ABE-008、ABE-012。
3. 第三批：ABE-005、ABE-007、ABE-009。
4. 第四批：ABE-011，并完成全局 Gate 回归。

注意：任务可以并行调查和编写测试，但依赖任务在接口/语义契约未稳定前不得各自定义冲突的语义。

## 7. Issue 创建与执行状态

创建 GitHub Issue 后，将编号和 URL 回填下表。状态由 Issue 状态为准，本表只作导航。

| Task ID | GitHub Issue | 状态 | 负责人 |
|---|---|---|---|
| ABE-001 | [#4](https://github.com/BryanTianjx/agent-behavior-engineering/issues/4) | Open | 待分配 |
| ABE-002 | [#5](https://github.com/BryanTianjx/agent-behavior-engineering/issues/5) | Open | 待分配 |
| ABE-003 | [#6](https://github.com/BryanTianjx/agent-behavior-engineering/issues/6) | Open | 待分配 |
| ABE-004 | [#7](https://github.com/BryanTianjx/agent-behavior-engineering/issues/7) | Open | 待分配 |
| ABE-005 | [#8](https://github.com/BryanTianjx/agent-behavior-engineering/issues/8) | Open | 待分配 |
| ABE-006 | [#9](https://github.com/BryanTianjx/agent-behavior-engineering/issues/9) | Open | 待分配 |
| ABE-007 | [#10](https://github.com/BryanTianjx/agent-behavior-engineering/issues/10) | Open | 待分配 |
| ABE-008 | [#11](https://github.com/BryanTianjx/agent-behavior-engineering/issues/11) | Open | 待分配 |
| ABE-009 | [#12](https://github.com/BryanTianjx/agent-behavior-engineering/issues/12) | Open | 待分配 |
| ABE-010 | [#13](https://github.com/BryanTianjx/agent-behavior-engineering/issues/13) | Open | 待分配 |
| ABE-011 | [#14](https://github.com/BryanTianjx/agent-behavior-engineering/issues/14) | Open | 待分配 |
| ABE-012 | [#15](https://github.com/BryanTianjx/agent-behavior-engineering/issues/15) | Open | 待分配 |

## 8. 完成标准

本计划只有在以下条件全部满足时才算完成：

- 12 个 GitHub Issue 均已建立并与本计划关联；
- 每个 Issue 有可复核代码定位、整改任务、负向测试和验收证据；
- 每个任务均有明确负责人或执行 Agent；
- 依赖关系和并行边界得到遵守；
- P0/P1 任务通过对应 Gate；
- 所有未解决项保留为明确风险，不得通过关闭 Issue 或修改标签掩盖。

