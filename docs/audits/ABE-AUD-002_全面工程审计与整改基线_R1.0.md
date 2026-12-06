# ABE-AUD-002 全面工程审计与整改基线 R1.0

**项目：** Agent Behavior Engineering（ABE）  
**仓库：** `BryanTianjx/agent-behavior-engineering`  
**审计基线：** `main` @ `a3c0b9f0897889e4b4bd705176b02151947f1934`  
**审计日期：** 2026-12-06  
**文档状态：** Baseline for Engineering Remediation  
**审计类型：** 静态代码、架构、文档与 CI 配置审查  
**总体结论：** Architecture Approved with Conditions；不建议当前标记为 Production Ready。

---

## 1. 执行摘要

本报告将 2026-12-06 对 ABE 主分支的全面工程审计固化为可执行整改基线。审计重点不是增加产品功能，而是验证 ABE 是否能够对 Agent 行为模型、执行约束、运行时事件和证据链给出可复核、可追溯且不被 Agent 自述所左右的保证结论。

当前仓库已具备较完整的工程骨架：Canonical IR、Schema、Domain Model、MSC / SDL / BPMN 后端、Petri Net / TLA+ / Alloy 模块、Compiler、Runtime Contract、Evidence、Conformance、存储、REST API、CLI、React 可视化工作台及 Runtime 集成示例。主分支也已补充部分 Evidence Digest 校验、Conformance 四态路径、Runtime 终态约束、Secret Marker 检查和 Artifact 路径处理。

但“模块存在”不等于“保证能力已经成立”。当前主要风险集中在：

1. Evidence Digest 的消费端校验不是所有路径的强制前置条件。
2. Producer 身份及其声明的可信度尚未形成可独立验证的信任链。
3. TLA+ / Alloy 模块尚未由 CI 证明实际调用模型检查器并验证性质。
4. Capability 检查存在忽略 Scope 的代码缺口。
5. 真实 Runtime ToolCall 拦截与 Durable Execution 恢复能力尚未端到端证明。
6. Conformance、Evidence Integrity、Evidence Trust 等保证维度尚未充分解耦。
7. 文件存储路径边界和符号链接逃逸需要专项安全验证。
8. ADR、测试、CI 与发布证据之间的状态追踪需要统一。

因此，建议以本报告为唯一整改基线，启动 **ABE R1.1 Production Hardening**。整改期间冻结非必要功能扩张，按 P0 → P1 → P2 顺序完成证据与信任、形式化验证、运行时安全可靠性、保证模型和生产工程门禁。

## 2. 审计范围、方法与限制

### 2.1 审计范围

- Rust Workspace 与 22 个 Rust Crate。
- Canonical IR、Schema、Domain Model 与建模 Backend。
- Compiler、Runtime Contract、Capability 与 Runtime 约束。
- Evidence Envelope、Payload、Trust Policy、Conformance。
- 文件与 SQLite 存储、REST API、CLI。
- TLA+ / Alloy 集成结构。
- GitHub Actions、前端质量门禁、SBOM 与依赖审计。
- ADR、README、工程规范和整改 Issue。

### 2.2 基线事实

| 项目 | 审计记录 |
|---|---|
| 默认分支 | `main` |
| 基线 Commit | `a3c0b9f0897889e4b4bd705176b02151947f1934` |
| Commit 短 SHA | `a3c0b9f` |
| 仓库规模 | Git Tree 递归统计 598 个条目：442 个文件、156 个目录 |
| Rust Crate | 22 |
| GitHub 元数据 | 约 3.1 MB |
| Issue 计数 | `open_issues_count` 为 17；该字段可能包含 PR，不应解释为 17 个纯 Issue |
| 审计日期 | 2026-12-06 |

### 2.3 方法与限制

本报告依据仓库文件、代码结构、测试定义、Workflow 配置、ADR 和 GitHub Issue/PR 信息进行静态审查。**本次没有在独立环境重新执行完整 `cargo test`、`cargo clippy`、TLC、Alloy、Fuzz、Mutation 或 Runtime 故障注入。**

因此：
- 代码定位和静态发现可作为整改依据。
- 未运行的测试不得标记为 PASS。
- Workflow 中存在某个 Job 不代表本次审计已观察到该 Job 成功。
- 本报告不是渗透测试、形式化验证报告或第三方安全认证。
- 所有安全风险均需通过负向测试和可复现证据确认，不能把待验证风险直接描述为已证实漏洞。

## 3. 总体架构判断

### 3.1 应保留的架构决策

1. Canonical IR 是唯一语义权威；各 Backend 不应各自定义冲突语义。
2. Backend 与 IR 解耦；MSC / SDL / BPMN 等视图应由 IR 投影生成。
3. 原生建模格式保留语义，Mermaid 等可视化格式作为派生视图，不作为权威语义源。
4. 采用 Modular Monolith，当前不因模块数量而提前微服务化。
5. ABE 不内嵌 Agent Loop；外部 Runtime 负责执行。
6. Completion Authority 独立于 Agent 自述。
7. Evidence 负责证据载体与来源，Conformance 负责规则符合性判断，两者分离。
8. Visualization 不参与权威语义判定。

### 3.2 必须加强的架构边界

- **Application Services：** CLI、REST、MCP 等入口统一调用 Application 层，不得重复实现业务规则。
- **Runtime Adapter Protocol：** 将 Contract Loading、Digest Verification、Capability Enforcement、Approval Gate、ToolCall Interception、Event Collection、Evidence Production、Reconciliation 和 Assurance Export 形成稳定协议。
- **Assurance Model：** Schema Validation、Semantic Validation、Cross-Model Validation、Formal Verification、Contract Enforcement、Evidence Integrity、Evidence Trust、Runtime Conformance 分维度表达。
- **Canonical IR 语义覆盖：** 每项语义均需有 Schema、Validator、Backend Mapping、正向测试和负向测试。

## 4. 审计发现与整改任务

优先级定义：
- **P0：** 可能导致保证结论不可信，或核心安全/验证链路未成立；进入 Production Ready 前必须关闭。
- **P1：** 运行时安全、可靠性或保证语义的重要缺口；Production Hardening 阶段必须关闭或经正式风险接受。
- **P2：** 生产工程、治理、可维护性和持续验证能力改进。

### ABE-AUD-002-F01 — Evidence Digest 消费端强制校验

**优先级：P0**  
**关联 Issue：** [#4 Evidence Integrity](https://github.com/BryanTianjx/agent-behavior-engineering/issues/4)

**代码定位**
- `crates/abe-evidence/src/envelope.rs`
- `crates/abe-evidence/src/binding.rs`
- `crates/abe-conformance/src/payload.rs`
- `crates/abe-conformance/src/report.rs`
- `crates/abe-api/src/routes.rs`

**现状与风险**

主分支已存在 `EvidenceEnvelope::verify_integrity()`、`PayloadRepository`、`DirectoryPayloadRepository`、`InlinePayloadRepository`、`ConformanceEngine::check_with_payloads()` 和 `ABE-CONF-016` 摘要不匹配诊断。因此不能将此项描述为“完全没有摘要校验”。

当前问题在于校验并非所有入口的强制步骤：`check()` 不验证 Payload Digest，`check_with_payloads()` 才执行载荷校验；REST API 允许不提交 `payloads`，并通过 `assurance_note` 声明摘要未重新验证。现有测试 `absent_payloads_disclose_unverified_digest` 验证了披露行为，但没有证明此时状态绝不会被消费者误读为完整可信通过。

**整改任务**
1. 定义 Evidence Integrity 的强制校验策略及必需载荷集合。
2. 将载荷解析、Digest 重算和 Envelope 绑定校验纳入统一消费路径。
3. 将 `conformance_status`、`evidence_integrity_status`、`assurance_level` 分离。
4. 缺失必需载荷时显式返回 `NOT_EVALUATED` / `UNKNOWN` / 降级保证等级，不得伪装成完整证据验证通过。
5. CLI、REST、Library API 使用同一 Application Service 和相同策略。
6. 对外输出可机器读取的校验明细、缺失载荷清单和校验策略版本。

**必须增加的负向测试**
- Payload 内容被修改但 Digest 不变。
- Digest 被修改但 Payload 不变。
- Envelope 与 Payload 引用错配。
- 必需 Payload 缺失。
- 非必需 Payload 缺失。
- 重复 Payload ID 或重复绑定。
- API 不传 `payloads` 时不得产生“完整 Evidence Integrity 已验证”的结论。
- CLI 与 REST 对相同输入产生一致结果。

**验收标准**
- 所有声称完整 Evidence Integrity 的路径均实际重算 Digest。
- 任何必需载荷缺失或校验失败均可被机器识别，且不会被折叠成完整可信通过。
- 负向测试全部通过。
- 输出包含 Envelope、Payload、Digest、校验策略版本和诊断之间的可追溯关系。

**CI 证据**
- 新增 `evidence-integrity` 测试 Job 或纳入 Rust CI。
- 保存篡改/缺失 Payload 的测试报告。
- 对 API、CLI 共用服务增加一致性测试。
- CI Artifact 保存 Assurance Report 样例。

### ABE-AUD-002-F02 — Producer Identity 与 TrustPolicy 消费端重算

**优先级：P0**  
**关联 Issue：** [#5 Trust Policy](https://github.com/BryanTianjx/agent-behavior-engineering/issues/5)

**代码定位**
- `crates/abe-evidence/src/trust.rs`
- `crates/abe-evidence/src/binding.rs`
- `crates/abe-conformance/src/report.rs`

**现状与风险**

`TrustPolicy::evaluate()` 已基于 `producer_kind`、`evidence_type`、`verification_status` 等字段计算等级；`EvidenceRequirementBinding::gap()` 比较 `envelope.trust_level`；`TrustPolicy::is_trust_escalation()` 可拒绝超过策略上限的声明。

但如果 Producer 自行声明 `producer_kind`、`verification_status` 和 `trust_level`，而消费者没有验证 Producer Identity、签名和验证状态来源，那么对声明字段重新计算并不等于建立可信身份链。攻击者可能通过伪造来源声明获得不应有的信任等级。

**整改任务**
1. 引入明确的 Producer Identity 数据模型。
2. 定义认证方式、密钥标识、签名算法、密钥轮换、撤销和身份有效期。
3. 将 Producer Claim 与消费者验证结果分离。
4. TrustPolicy 只基于已认证身份、已验证来源和独立验证状态计算 Effective Trust。
5. 将 Producer 自报的 `trust_level` 降为非权威声明字段。
6. 将身份无法验证、签名缺失、密钥撤销、来源不明等情况映射为 `UNKNOWN` / `UNTRUSTED`，不得静默升级。

**必须增加的负向测试**
- Producer 伪造 `producer_kind`。
- Producer 伪造 `verification_status`。
- Producer 自报高于策略上限的 `trust_level`。
- 签名无效、签名者未知、密钥过期或已撤销。
- Evidence 被合法 Producer 签名后发生内容篡改。
- 同一 Producer Identity 的不同 Key Version。
- 未认证 Producer 不得获得高信任等级。
- Trust Policy 配置变化后，历史 Evidence 的有效等级按明确策略重新评估。

**验收标准**
- Effective Trust 由消费者根据认证和验证结果计算。
- Producer 声明不能单独提高信任等级。
- 每个信任结论可追溯到 Identity、Key、Signature、Provenance、Policy Version。
- 撤销、过期和未知状态均有确定的降级语义。

**CI 证据**
- `trust-policy-negative-tests`。
- 身份签名与撤销测试报告。
- Trust Policy 测试向量及策略版本作为 CI Artifact。

### ABE-AUD-002-F03 — TLA+ / Alloy 真实模型检查 CI 门禁

**优先级：P0**  
**关联 Issue：** [#6 TLA+](https://github.com/BryanTianjx/agent-behavior-engineering/issues/6)；[#7 Alloy](https://github.com/BryanTianjx/agent-behavior-engineering/issues/7)

**代码定位**
- `abe-formal-tla` Crate
- `abe-formal-alloy` Crate
- `.github/workflows/ci.yml`

**现状与风险**

仓库已有 Projection、Runner、Verifier、Tool Lock Manifest 等模块结构，但当前 CI 配置尚未证明真实调用 TLC / Alloy Analyzer 并执行模型检查。必须严格区分模型投影、工具调用和性质验证三个层次。

**整改任务**
1. 为 TLA+ 定义模型输入、配置、Invariant、Temporal Property 和 TLC 执行协议。
2. 为 Alloy 定义模型输入、Scope、命令和 Analyzer 执行协议。
3. 固定工具版本、运行参数和工具 Digest。
4. 标准化 Runner 的退出码、超时、缺失工具、异常输出和反例解析。
5. 将 Counterexample 映射回 Canonical IR 元素或稳定 Source Reference。
6. 生成 Formal Verification Evidence Bundle。
7. 在 CI 中执行正向模型与预期失败的负向模型。

**必须增加的负向测试**
- 正向模型应通过。
- 违反 Invariant 的模型必须失败并输出反例。
- 工具不存在时不得返回 PASS。
- 工具超时不得返回 PASS。
- 非零退出码不得被误判为通过。
- 输出为空、格式损坏或版本不匹配不得被误判为通过。
- Tool Lock Manifest 与实际工具版本不一致时失败。
- 反例无法映射源模型时必须明确标记解析/映射失败。

**验收标准**
- CI 实际执行 TLC 与 Alloy Analyzer。
- PASS 必须由工具执行结果和目标性质共同支持。
- 负向模型能产生可追溯反例。
- 工具版本、模型 Digest、配置、性质、结果和反例均纳入 Evidence Bundle。

**CI 证据**
- 独立 `formal-tla` 与 `formal-alloy` Job。
- 上传模型、配置、工具版本、日志、反例和 Evidence Bundle。
- 保护分支要求两个 Job 成功。

### ABE-AUD-002-F04 — Conformance 四态与规则级结果聚合

**优先级：P1**  
**关联 Issue：** [#8 Conformance Semantics](https://github.com/BryanTianjx/agent-behavior-engineering/issues/8)

**代码定位**
- `crates/abe-conformance/src/report.rs`
- `crates/abe-api/src/routes.rs`
- ADR-009 及相关测试

**现状与风险**

旧 ADR 对 `INCONCLUSIVE` 不可达的描述已过时：主分支已经为无事件输入提供 `INCONCLUSIVE` 路径，并有 API 测试覆盖。因此本项不是“完全不可达”，而是语义覆盖和聚合规则仍不完整。

**整改任务**
1. 定义规则级状态：`PASS`、`FAIL`、`INCONCLUSIVE`、`NOT_EVALUATED`，必要时增加 `UNKNOWN`。
2. 为证据冲突、身份无法确认、证据过期/撤销、部分规则未知、事件顺序不确定、验证工具未执行等场景定义状态。
3. 明确规则级结果到整体结果的确定性聚合算法。
4. 禁止把未执行、未知或证据不足映射成 PASS。
5. 在 CLI、REST 和 Runtime Adapter 中复用同一 Conformance Engine。
6. 更新 ADR-009，保留历史决策并记录实现、测试和验证状态。

**必须增加的负向测试**
- 空事件、空 Evidence。
- Evidence 冲突。
- Producer 身份未知。
- Evidence 过期或撤销。
- 部分规则无法评估。
- 事件顺序不确定。
- Formal Verification 未执行。
- 同一规则重复或冲突结果。
- 不同输入排列顺序不得改变确定性聚合结果。

**验收标准**
- 每条规则均有独立结果和诊断。
- 未评估状态不会被隐式折叠为 PASS。
- 整体状态由公开、确定、测试覆盖的聚合规则产生。
- ADR、代码、测试和 API Schema 一致。

**CI 证据**
- `conformance-state-matrix` 测试矩阵。
- 聚合确定性测试。
- CLI / REST 一致性测试。
- 生成并归档完整 Assurance Report。

### ABE-AUD-002-F05 — Capability Scope 完整匹配

**优先级：P1（建议按安全阻断项处理）**  
**关联 Issue：** [#9 Capability Scope](https://github.com/BryanTianjx/agent-behavior-engineering/issues/9)

**代码定位**
- `crates/abe-conformance/src/runtime.rs`

**现状与风险**

当前授权存储为 `granted_capabilities: Vec<(String, Option<String>)>`，但 `has_capability()` 仅按 Capability 名称匹配，忽略保存的 Scope。这样可能导致不同资源 Scope 下同名 Capability 被误认为已授权。

**整改任务**
1. 将 Capability 与 Scope 建模为明确类型，不使用含义不清的字符串元组。
2. 定义 Tenant、Project、Resource、Object、Action 等 Scope 维度。
3. 增加有效期、撤销、委派链和主体绑定。
4. 授权判断必须执行完整 Scope Matching。
5. 对 Unknown、缺失 Scope、无效 Scope 和不匹配 Scope 默认拒绝。
6. 将 Capability Decision 记录为可审计 Runtime Event / Evidence。

**必须增加的负向测试**
- Capability 名称相同但 Resource 不同。
- Tenant 不同。
- Project 不同。
- Object 不同。
- Action 不同。
- Scope 缺失或格式非法。
- Capability 已过期或撤销。
- 委派链超出授权范围。
- 通配符或父级 Scope 不得意外扩大授权范围。
- 并发撤销与授权检查之间的竞态。

**验收标准**
- 授权判断由完整 Scope 和有效性条件共同决定。
- 任何不匹配、未知或过期情况均拒绝。
- 每次 Allow / Deny 决策都能追溯到主体、Capability、Scope、Policy Version 和时间。
- 负向测试证明不存在仅按名称放行的路径。

**CI 证据**
- `capability-scope-matrix`。
- 过期、撤销、委派和并发测试。
- 将 Capability 安全测试设为必需 CI Job。

### ABE-AUD-002-F06 — Durable Execution Contract 与恢复语义

**优先级：P1**  
**关联 Issue：** [#10 Durable Execution](https://github.com/BryanTianjx/agent-behavior-engineering/issues/10)

**代码定位**
- Runtime Event / Evidence 相关模块
- Durable ToolCall 示例及 Runtime Contract 相关实现

**现状与风险**

当前已有 Durable ToolCall 示例、Runtime Event、Evidence 和 Conformance Trace，但尚不足以证明具备完整持久执行引擎能力：崩溃恢复、外部副作用对账、幂等派发、多 Worker 恢复竞争控制等仍需验证。

**架构边界**

不建议将 ABE 直接扩展为通用 Temporal 替代品。建议 ABE 定义 Durable Execution Contract，由外部执行平台承担实际调度和持久执行；ABE 验证执行事件、状态迁移和证据是否满足契约。

**整改任务**
1. 定义 Execution Instance、Checkpoint、Attempt、Idempotency Key、External Effect 和 Reconciliation Result。
2. 定义崩溃恢复、重试、超时、补偿和取消语义。
3. 定义 `OutcomeUnknown`，处理外部副作用已发生但本地未确认的情况。
4. 定义多 Worker Lease / Fencing / Ownership 规则。
5. 明确 Exactly-once 不作为默认承诺；采用可验证的 at-least-once + 幂等或明确的业务对账语义。
6. 将恢复与对账结果纳入 Evidence。

**必须增加的负向测试**
- ToolCall 执行前崩溃。
- 外部副作用完成后、本地持久化前崩溃。
- 持久化完成后、响应发送前崩溃。
- 重复派发同一 Idempotency Key。
- 两个 Worker 同时恢复同一任务。
- Lease 过期后旧 Worker 继续提交。
- 对账结果未知或外部系统不可用。
- 重试达到上限。
- 补偿失败。

**验收标准**
- 每个执行状态转换均有持久化和可恢复语义。
- 不确定的外部副作用进入 `OutcomeUnknown`，不得伪报成功或失败。
- 幂等、租约和对账行为可通过故障注入测试。
- ABE 只验证契约，不虚构底层 Runtime 已具备的保证。

**CI 证据**
- `durable-recovery` 故障注入测试。
- 多 Worker 竞争测试。
- Reconciliation Evidence 样例及恢复报告。

### ABE-AUD-002-F07 — Runtime Adapter Protocol 与真实执行拦截

**优先级：P1**  
**关联 Issue：** [#11 Adapter Evidence](https://github.com/BryanTianjx/agent-behavior-engineering/issues/11)；[#12 Runtime Enforcement](https://github.com/BryanTianjx/agent-behavior-engineering/issues/12)

**代码定位**
- `crates/abe-conformance/src/runtime.rs`
- `ReferenceRuntime`、`ReferenceRuntime::new_verified()` 及相关 Runtime Contract 实现

**现状与风险**

`ReferenceRuntime` 已具备初始状态、迁移限制、Action 白名单、状态约束、Capability 名称检查、Terminal State、ToolExecutor、Runtime Event 和 Evidence 等初始能力。主分支还新增 `new_verified()`、Contract Digest / Source IR Digest 检查、Secret Marker 检查和 Terminal Action 拦截。

但参考 Runtime 或 `NoopToolExecutor` 不等于已拦截 Hermes、Codex、Claude 等真实工具调用。生产 Runtime Enforcement 必须证明执行入口无法绕过 ABE 的策略门禁。

**整改任务**
1. 定义版本化 Runtime Adapter Protocol。
2. 定义 Contract Loader 与 Digest Verification。
3. 定义 Capability Enforcement 和 Approval Gate。
4. 定义 ToolCall Interception 的强制接入点。
5. 定义 Event Collector、Evidence Producer 和 Execution Reconciliation。
6. 定义 Adapter Health、Policy Version 和 Fail-closed 行为。
7. 至少选择一个真实 Runtime 完成端到端 PoC，再扩展其他 Runtime。

**必须增加的负向测试**
- 未加载 Contract 时调用工具。
- Contract Digest 或 Source IR Digest 不匹配。
- 未授权 Capability。
- Scope 不匹配。
- Approval 未通过或已撤销。
- Terminal State 后继续执行 Action。
- Adapter 断连、超时或异常。
- Agent 绕过 Adapter 直接调用底层工具。
- Runtime 事件丢失、重复、乱序或伪造。
- Secret Marker 泄漏至日志或 Evidence。

**验收标准**
- 真实 Runtime 的工具调用经过 Adapter 强制拦截。
- 策略服务不可用时按定义 fail-closed，或明确进入受限状态。
- 每次 Allow / Deny / Approval / Execution 均有可验证事件。
- 从 IR、Contract、Runtime Event 到 Evidence、Conformance 结果形成端到端 Trace。

**CI 证据**
- Adapter Contract Tests。
- 至少一个真实 Runtime 的集成测试。
- Bypass / Tampering / Fail-closed 测试报告。
- 运行时兼容矩阵与版本记录。

### ABE-AUD-002-F08 — File Store 路径边界与符号链接安全

**优先级：P1**  
**关联 Issue：** 本项纳入本报告整改；如仓库尚无专属 Issue，应创建独立 Issue 并回填编号。

**代码定位**
- `crates/abe-storage/src/file_store.rs`

**现状与风险**

现有实现对 `..` 和绝对路径有检查，并使用临时文件、`sync_all`、原子 Rename、Unix 目录同步、SQLite Index 和 Artifact Digest。仍需确认最终解析路径始终位于项目根目录内。符号链接可能造成路径逃逸；写入路径也需要统一边界校验。该项是待验证的安全风险，不应在完成复现前直接定性为可利用漏洞。

**整改任务**
1. 建立统一 Project-Root-confined Path Resolver。
2. 对最终解析路径进行根目录约束验证。
3. 明确 symlink、hardlink、Windows 路径前缀和 UNC 路径策略。
4. 评估 TOCTOU 风险，必要时采用目录句柄相对操作或等价安全机制。
5. 读写、删除、重命名和索引路径全部复用同一安全解析层。
6. 对错误路径拒绝操作并记录安全诊断。

**必须增加的负向测试**
- `../` 路径穿越。
- 绝对路径。
- 指向根目录外部的 symlink。
- 多级 symlink。
- 写入时 symlink 替换竞态。
- Windows 驱动器前缀、UNC 和设备路径。
- 非法或边界 Unicode 路径。
- 并发读写、写入中断和临时文件残留。

**验收标准**
- 所有成功读写的最终目标均在允许根目录内。
- 外部 symlink 不得绕过根目录约束。
- 失败操作不产生根目录外副作用。
- 跨平台路径测试有明确预期。

**CI 证据**
- Linux / Windows 路径安全测试矩阵。
- Symlink Escape 和 TOCTOU 专项测试报告。
- 文件系统故障注入测试。

### ABE-AUD-002-F09 — Property / Fuzz / Mutation Testing

**优先级：P2**  
**关联 Issue：** [#14 Fuzz / Mutation / Property](https://github.com/BryanTianjx/agent-behavior-engineering/issues/14)

**代码定位**
- Canonical IR Parser / Validator
- MSC / SDL / BPMN Parser 与 Backend
- Evidence / Conformance / Storage 核心模块
- `.github/workflows/ci.yml`

**整改任务**
1. 为 Parser、Schema、IR、Evidence Envelope 和 Scope Matcher 增加 Property-based Tests。
2. 为外部输入解析器建立 Fuzz Target。
3. 对关键安全分支运行 Mutation Testing。
4. 将发现的崩溃输入沉淀为 Regression Corpus。
5. 定义覆盖率、Mutation Score 和 Fuzz 时间预算，避免只追求指标。

**必须增加的负向测试**
- 随机/畸形 IR 输入。
- 深层嵌套、超大输入和资源耗尽输入。
- 非法枚举、重复字段和未知字段。
- Parser Round-trip 不一致。
- Evidence 结构随机变异。
- Scope 边界值和 Unicode 输入。

**验收标准**
- 核心解析器具备持续 Fuzz。
- 已知崩溃输入全部进入回归集。
- 关键安全逻辑 Mutation Test 能检出预期变异。
- CI 有明确预算和失败策略。

**CI 证据**
- 定期 Fuzz Workflow。
- PR 级快速 Property Tests。
- Mutation 报告作为阶段性门禁或定期报告。

### ABE-AUD-002-F10 — ADR、许可证元数据与保证证据追踪

**优先级：P2**  
**关联 Issue：** [#13 License Metadata](https://github.com/BryanTianjx/agent-behavior-engineering/issues/13)；[#15 ADR Traceability](https://github.com/BryanTianjx/agent-behavior-engineering/issues/15)

**代码定位**
- `docs/adr/` 及相关架构决策文档
- `Cargo.toml` / Workspace License Metadata
- `.github/workflows/ci.yml`
- Release / SBOM 配置

**现状与风险**

ADR-008 对摘要消费端重算的描述落后于当前主分支的部分实现；ADR-009 关于 `INCONCLUSIVE` 不可达的描述也已过时。应更新决策状态，但不能仅将其改为 Implemented，必须根据测试和 CI 证据确定状态。

许可证法律文本为 Apache License 2.0，Cargo Workspace 声明 Apache-2.0，而 GitHub API 元数据返回 NOASSERTION。应将其作为元数据识别/一致性问题处理，不应直接称为法律授权冲突。

**整改任务**
1. 建立 ADR 生命周期：`Proposed → Accepted → Implemented → Tested → Verified → Released`。
2. 每个 ADR 关联代码定位、Issue、测试、CI Job、Evidence 和 Release。
3. 更新 ADR-008 / ADR-009 的事实状态与未完成条件。
4. 统一 LICENSE、Cargo Workspace、GitHub License Metadata 和 SBOM 表达。
5. 增加 License / Notice / SBOM 一致性检查。
6. 禁止仅凭代码存在就把 ADR 标记为 Verified。

**必须增加的负向测试**
- ADR 标记 Verified 但缺少测试证据。
- ADR 关联的代码或测试路径失效。
- Workspace License 与 LICENSE 文件不一致。
- SBOM License 表达缺失或冲突。
- PR 引入新依赖但没有 License 信息。
- 旧 ADR 事实与当前代码状态冲突。

**验收标准**
- 每个 Accepted ADR 有明确实现状态和验证证据。
- Verified 状态必须具备可定位的测试/CI 证据。
- 许可证元数据在仓库、Cargo 和 SBOM 中一致或有明确例外说明。
- ADR 历史决策保留，不通过覆盖历史消除审计轨迹。

**CI 证据**
- ADR Traceability Check。
- License / SBOM Consistency Job。
- 发布前验证清单和报告。

## 5. 现有 GitHub Issue 对照表

| 整改编号 | 主题 | 现有 GitHub Issue | 优先级 |
|---|---|---|---|
| F01 | Evidence Integrity | [#4](https://github.com/BryanTianjx/agent-behavior-engineering/issues/4) | P0 |
| F02 | Trust Policy / Producer Identity | [#5](https://github.com/BryanTianjx/agent-behavior-engineering/issues/5) | P0 |
| F03 | TLA+ / Alloy 真实验证 | [#6](https://github.com/BryanTianjx/agent-behavior-engineering/issues/6)、[#7](https://github.com/BryanTianjx/agent-behavior-engineering/issues/7) | P0 |
| F04 | Conformance 语义 | [#8](https://github.com/BryanTianjx/agent-behavior-engineering/issues/8) | P1 |
| F05 | Capability Scope | [#9](https://github.com/BryanTianjx/agent-behavior-engineering/issues/9) | P1 |
| F06 | Durable Execution | [#10](https://github.com/BryanTianjx/agent-behavior-engineering/issues/10) | P1 |
| F07 | Adapter Evidence / Runtime Enforcement | [#11](https://github.com/BryanTianjx/agent-behavior-engineering/issues/11)、[#12](https://github.com/BryanTianjx/agent-behavior-engineering/issues/12) | P1 |
| F08 | File Store Path Security | 待确认/建议创建专属 Issue | P1 |
| F09 | Property / Fuzz / Mutation | [#14](https://github.com/BryanTianjx/agent-behavior-engineering/issues/14) | P2 |
| F10 | License / ADR Traceability | [#13](https://github.com/BryanTianjx/agent-behavior-engineering/issues/13)、[#15](https://github.com/BryanTianjx/agent-behavior-engineering/issues/15) | P2 |

PR #16：<https://github.com/BryanTianjx/agent-behavior-engineering/pull/16>，包含旧基线下的 ABE-AUD-001 审计报告和 ABE-PLAN-001 整改计划。它不是业务代码修复；本报告以 `a3c0b9f` 为新基线，旧报告中的结论必须逐项重新核对，不得直接沿用旧状态。

## 6. CI 现状与目标门禁

### 6.1 当前 Workflow 覆盖

当前 `.github/workflows/ci.yml` 静态配置包含：
- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo build --workspace --locked`
- `cargo test --workspace --locked`
- `cargo audit`
- Schema Fixture
- Schema Compatibility（基于 PR Base Commit）
- MSC / SDL / BPMN Backend Reproducibility
- SBOM CycloneDX 1.5
- Binary SHA-256

Frontend Workflow 包含：
- TypeScript Typecheck
- Bundle Contract Tests
- Read-only Assertion
- Vite Build
- npm Dependency Audit

### 6.2 本次审计观察到的运行状态

- 最新主分支 Rust CI：审计时仍在进行中。
- Frontend Workflow：审计时已成功。
- 因此不得将主分支描述为“所有 CI 全绿”。
- **审计后复核（2026-12-06）**：该次 Rust CI 最终结果为 **failure**——四个 Job
  （`Format / Lint / Build / Test`、`IR Schema Compatibility`、`Schema Fixtures`、
  `Release Artifacts`）全部失败，基线 `a3c0b9f` **无法编译**。详见附录 C。
- 以上是审计时观察到的状态，后续应以 GitHub Actions 页面实时结果为准：<https://github.com/BryanTianjx/agent-behavior-engineering/actions>。

### 6.3 必须新增或明确的门禁

| CI Job / Gate | 关联整改 | 必须证明的内容 |
|---|---|---|
| Evidence Integrity | F01 | Digest 重算、篡改检测、缺失载荷降级 |
| Producer Trust | F02 | 身份认证、签名、撤销、Trust 重算 |
| TLA+ Model Check | F03 | TLC 真实执行、性质验证、反例 |
| Alloy Model Check | F03 | Analyzer 真实执行、性质验证、反例 |
| Conformance Matrix | F04 | 四态/规则级结果/确定性聚合 |
| Capability Scope | F05 | 完整 Scope Matching、默认拒绝 |
| Durable Recovery | F06 | 崩溃恢复、幂等、多 Worker、对账 |
| Runtime Adapter | F07 | 真实 ToolCall 拦截、绕过阻断、Fail-closed |
| Storage Path Security | F08 | Symlink、路径穿越、TOCTOU、跨平台 |
| Property / Fuzz | F09 | 随机输入、回归语料、资源边界 |
| Mutation Testing | F09 | 关键逻辑变异检出 |
| ADR Traceability | F10 | ADR 与代码、测试、CI、Evidence 关联 |
| License / SBOM Consistency | F10 | License 元数据与 SBOM 一致 |

## 7. R1.1 Production Hardening 实施路线

### Phase 0 — 基线冻结与任务拆分

**目标：** 使所有整改都以同一 Commit 和可复核任务为起点。

任务：
1. 记录 `a3c0b9f0897889e4b4bd705176b02151947f1934` 为本报告审计基线。
2. 逐项核对现有 Issue #4–#15，避免重复开单。
3. 为 F08 创建专属 Issue（若尚不存在）。
4. 将每项整改拆为可独立验收的 PR/工作单元。
5. 为每个任务登记代码范围、测试范围、风险、验收证据和依赖关系。

**Exit Gate：** 所有任务均有唯一编号、负责人/执行 Agent、验收条件和基线引用；没有未审批的范围扩张。

### Phase 1 — P0 Evidence & Trust

范围：F01、F02。

**Exit Gate：**
- Evidence Integrity 与 Evidence Trust 独立表达。
- Digest 校验在完整保证路径中强制执行。
- Producer Identity 和 Provenance 可独立验证。
- 伪造、篡改、缺失、撤销等负向测试通过。
- API / CLI 结果一致。

### Phase 2 — P0 Formal Verification

范围：F03。

**Exit Gate：**
- TLC 和 Alloy Analyzer 在 CI 中真实运行。
- 正向模型通过，负向模型产生反例。
- 工具缺失、超时、异常输出不能得到 PASS。
- Formal Verification Evidence Bundle 可追溯至 IR。

### Phase 3 — P1 Runtime Security & Reliability

范围：F05、F06、F07、F08。

**Exit Gate：**
- Capability Scope 完整匹配且默认拒绝。
- Durable Execution Contract 定义恢复与对账语义。
- 至少一个真实 Runtime Adapter 完成端到端拦截验证。
- File Store 路径安全负向测试通过。

### Phase 4 — P1 Assurance Engineering

范围：F04，并整合 F01–F07 输出。

**Exit Gate：**
- 规则级结果和整体聚合算法稳定。
- `NOT_EVALUATED` / `UNKNOWN` 等状态不被误判为 PASS。
- Evidence Integrity、Evidence Trust、Formal Verification、Runtime Conformance 独立呈现。
- CLI / REST / Adapter 输出一致的 Assurance 结论。

### Phase 5 — P2 Production Engineering

范围：F09、F10。

**Exit Gate：**
- Property / Fuzz / Mutation 测试进入持续验证流程。
- ADR 生命周期与证据追踪落地。
- License / SBOM 门禁可执行。
- 发布流程具备完整验证清单和可归档证据。

## 8. Canonical IR 语义覆盖矩阵

以下语义域应成为后续 IR 完整性审查的基线。每一行都必须有 Schema、语义 Validator、Backend Mapping、正向测试和负向测试；未实现或未验证的语义不得被标记为完整支持。

| 语义域 | 最低覆盖要求 | 必需验证 |
|---|---|---|
| Agent / Actor | 主体、身份、角色、责任边界 | 身份缺失、重复 ID、角色冲突 |
| Goal / Task | 目标、任务分解、完成条件 | 目标不可满足、任务依赖缺失 |
| Action | 动作类型、输入输出、副作用 | 非法动作、未声明副作用 |
| State / Transition | 状态、迁移、守卫条件 | 非法迁移、不可达状态 |
| Sequence / Branch / Loop | 顺序、分支、循环与终止条件 | 死循环、分支遗漏 |
| Parallel / Synchronization | 并发、同步、Join 语义 | 竞争、同步缺失 |
| Exception / Failure | 异常、失败传播与处理 | 未处理异常、错误吞噬 |
| Retry / Timeout / Compensation | 重试、超时、补偿 | 无限重试、补偿失败 |
| Capability / Scope / Approval | 权限、范围、审批 | 越权、Scope 逃逸、审批绕过 |
| Evidence / Provenance | 来源、完整性、身份和信任 | 伪造、篡改、缺失 |
| Runtime Contract / Completion | 执行约束、完成权威 | Agent 自报完成、终态绕过 |

## 9. 工程执行与治理约束

所有 Hermes / Codex / Cursor 或其他执行 Agent 的整改任务必须遵守：

1. 以本报告记录的 Commit 为审计基线；执行前先确认当前分支和 HEAD，若已变化，先识别差异，不得静默覆盖。
2. 每个整改任务限定文件范围和目标，不得借机重构无关模块。
3. 先补充负向测试，再实施最小修复；如需调整顺序，必须在任务记录中说明理由。
4. 统一通过现有 Application Services 和领域接口，避免 CLI、REST、Runtime Adapter 形成重复规则。
5. 不得通过删除测试、降低断言、跳过 CI、放宽 lint 或隐藏诊断来获得绿色结果。
6. 不得把未执行、工具缺失、证据缺失或 UNKNOWN 转换为 PASS。
7. 不得擅自改变 Canonical IR 权威语义、Schema 兼容策略或 Backend 语义。
8. 不得自动 commit、push、merge、release 或发布 Tag。
9. 需要跨模块或架构边界变更时，先提交设计说明并等待人工审批。
10. 每个任务交付：代码差异摘要、测试命令与真实输出、负向测试结果、CI 链接/Run ID、未解决风险、回滚说明。
11. 不允许将模拟 Runtime、Noop Executor 或 Mock ToolCall 的测试结果描述为真实 Runtime 集成通过。
12. 完成代码修改不等于整改关闭；只有验收证据齐全并经人工确认后，才能将 Issue 标记完成。

## 10. Definition of Done

一项整改只有同时满足以下条件才可关闭：

- [ ] 代码定位与整改范围明确。
- [ ] 关联 GitHub Issue 已更新。
- [ ] 正向测试覆盖预期行为。
- [ ] 负向测试覆盖绕过、篡改、缺失、未知和边界输入。
- [ ] 关键状态和失败语义有明确文档。
- [ ] CLI / REST / Runtime Adapter（适用时）行为一致。
- [ ] CI Job 实际执行并成功；不得仅凭 Workflow 文件存在判定通过。
- [ ] 测试和 CI 证据可追溯到基线、Commit 和任务编号。
- [ ] ADR / Schema / API 文档同步更新。
- [ ] 未解决风险已登记并经授权接受。
- [ ] 没有未经批准的自动提交、推送、合并或发布。

## 11. 最终审计结论

**结论：Architecture Approved with Conditions。**

ABE 的总体技术方向值得保留：以 Canonical IR 为语义核心，以多 Backend 提供建模表达，以外部 Runtime 承担执行，以 Evidence 和 Conformance 建立可验证的保证链路。当前主要问题不是架构方向错误，而是若干关键保证能力尚未完成端到端闭环。

当前不建议标记为 Production Ready。应先完成 P0 Evidence & Trust、P0 Formal Verification，再完成 P1 Runtime Security & Reliability 与 Assurance Engineering。P2 工程门禁和治理证据随后纳入生产发布条件。

**本报告是整改基线，不是整改完成证明。** 后续每次审计应记录新的 Commit SHA、测试执行环境、CI Run、负向测试结果和剩余风险，并以证据更新状态。

---

## 附录 A — 关键链接

- Repository: <https://github.com/BryanTianjx/agent-behavior-engineering>
- Actions: <https://github.com/BryanTianjx/agent-behavior-engineering/actions>
- PR #16（旧基线审计材料）: <https://github.com/BryanTianjx/agent-behavior-engineering/pull/16>
- Issue #4–#15：见第 5 节逐项链接。

## 附录 B — 本报告状态用语

| 状态 | 含义 |
|---|---|
| Observed | 静态审查中观察到代码/配置存在 |
| Partially Implemented | 已有部分实现，但未满足完整验收条件 |
| Not Demonstrated | 本次没有足够证据证明能力成立 |
| Needs Verification | 存在风险线索，需通过测试确认 |
| Verified | 已由可复现测试和 CI 证据证明 |
| Accepted Risk | 经授权责任人书面接受的剩余风险 |

**不得将 Observed、Partially Implemented 或 Not Demonstrated 自动转换为 Verified。**

---

## 附录 C — 审计后追记（2026-12-06）

本附录记录审计完成后、由整改工作反查出来的事实。它**不修改** §1–§7 的静态审查结论，
只补充「报告写成后又实测到什么」，避免后续读者把「审计时未验证」误读成「已验证通过」。

### C.1 基线不可编译（审计未捕获）

- 事实：基线 `a3c0b9f` 的 Rust CI run
  [`47618877225`](https://github.com/BryanTianjx/agent-behavior-engineering/actions/runs/47618877225)
  四个 Job 全部 `failure`，`main` **无法编译**。仅改文档的 PR #21 亦同等失败
  （run `47620619012`）。
- 未捕获原因：§2.3 已声明本次审计没有在独立环境重新执行 `cargo test` / `cargo clippy`；
  静态审查下无法发现编译错误。
- 具体 5 处编译错误：`as_deref` 用在 `Option<StableId>`（`StableId` 未实现 `Deref`）、
  `ArtifactGraph::nodes()` 已不存在、非 unix 目标的未使用变量、
  集成测试缺 `use axum::http::StatusCode;`、runtime 测试用了未导入的
  `ContractState` / `ContractTransition`。

### C.2 修复与验证

- 修复 PR #23（已合并，合并后 `main` = `8fdfca1`），CI run
  `47626706567` 全绿：`Format / Lint / Build / Test`、`IR Schema Compatibility`、
  `Schema Fixtures` 均 pass。
- 本地门禁（独占 `CARGO_TARGET_DIR`）：`cargo fmt --all --check` 与
  `cargo clippy --workspace --all-targets -- -D warnings` 无输出；
  `cargo test --workspace --locked` **609 passed / 0 failed**（84 个 test binary）。

### C.3 顺带修正的两处既有漂移

1. **`allowed_in_states` 推导口径**：`a3c0b9f` 首次真正执行该约束（`ABE-CONF-021`）
   却未同步示例轨迹，5 个 `example_packs` 用例失败。实测证明 Canonical IR 未规定动作
   发生在迁移之前还是之后（已提交示例两种读法都存在），故改为关联迁移的
   `source ∪ target`。决策记录为 **ABE-ADR-013**（已签署 `Accepted`，2026-12-06）。
2. **生成产物与源 IR 脱节**：`examples/tool-agent/generated/` 下的 contract、manifest、
   MSC、SDL 均携带过期的 `source_ir_digest`（`0a742c99…`，实际 `9cf553f4…`）。
   已重新生成，三个 backend 现在与入库产物逐字节一致。

### C.4 与本报告 §5 对照表的差异

- §5 的 `ABE-AUD-002-F08`（File Store 路径边界）在本报告写就时**尚无专属 Issue**，
  已补建 **[#22](https://github.com/BryanTianjx/agent-behavior-engineering/issues/22)**。

### C.5 F08 整改落地后的实测（2026-12-06）

**本节只补充 §1–§7 的静态审查结论，不改写它们。** F08 在审计时被记为
「待验证的安全风险」；下述是整改落地后的实测事实，用于把状态从
`Not Demonstrated` 更新为 `Verified`，并明确其边界。

- **统一约束解析层**：新增 `crates/abe-storage/src/confined.rs`。所有触及项目包的
  文件系统操作（读、写、删、改名、索引）改为**相对于已打开的目录句柄**解析目标。
  Linux 上约束判定与打开由内核 `openat2(RESOLVE_BENEATH)` 在**单次**系统调用内
  完成，因此不存在「检查后再打开」的窗口；这正面回答了 §F08 整改任务 4 的
  TOCTOU 问题。工作区 `unsafe_code = "forbid"`，实现全程安全 Rust。
- **符号链接不穿越**：任一路径分段为符号链接即拒绝（根内根外皆然）。根外的链接
  由内核拒绝；根内的链接由本层显式拒绝，使「记录的相对路径」与「实际写入的字节」
  始终一致。删除符号链接只删链接本身，不触碰其目标。
- **项目目录本身受约束**：项目目录经根句柄解析，被替换成符号链接的项目目录无法
  把读写重定向到存储根之外。
- **跨平台预期显式化**：Windows 驱动器前缀、UNC 与设备路径在所有平台上一律按
  词法拒绝，不依赖宿主 OS。
- **负向测试**：`crates/abe-storage/tests/path_security.rs` 19 条，覆盖 §F08
  「必须增加的负向测试」全部条目（`../` 穿越、绝对路径、根外符号链接、多级符号
  链接、写入时符号链接替换竞态、Windows 驱动器/UNC/设备路径、Unicode 与边界路径、
  并发读写、写入中断与临时文件残留）。
- **回归测试可证伪**：逐条撤除实现中的守卫后重跑，对应负向测试确实失败
  （符号链接拒绝、绝对路径与根路径拒绝、`..` 拒绝、驱动器前缀拒绝、UNC/设备路径
  拒绝、项目目录约束打开），修复后恢复全绿——即测试不是「恒过」断言。
- **门禁实测**：`cargo fmt --all --check` 通过；`cargo clippy --workspace
  --all-targets -- -D warnings` 通过；`cargo test --workspace --locked`
  **688 passed / 0 failed**（整改前基线 669）。`cargo audit` 无新增告警。
- **CI 证据**：新增 `path-safety` Job，矩阵 Linux + Windows。

**本节的边界**：F08 的结论仅限于 **File Store 的项目包路径**。仓库内其它文件访问
路径（例如 CLI 的输出目录、形式化验证工具的工作目录）不在本项范围内，其路径安全
仍属各自模块的责任。

### C.6 本附录的证据边界

- 以上结论均来自可复现的 CI run 与本地命令输出，未使用推测。
- `TLA+` / `Alloy` / `Fuzz` / `Mutation` / Runtime 故障注入 **仍未执行**，
  §4 中相应条目的状态不受本附录影响。
