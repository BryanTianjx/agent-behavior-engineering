# ABE Development & Release Roadmap R1.0

> 文档类型：项目开发路线与发布治理基线  
> 项目：Agent Behavior Engineering & Assurance System  
> 版本：R1.0  
> 日期：2026-12-07  
> 适用基线：当前 main 工程状态、ABE-IMPL-001 R1.0、ABE-AUD-003 R1.0（GitHub PR #58 待合并）  
> 关系：本文件补充 ABE-IMPL-001 的阶段治理、依赖顺序和发布门禁；不替换 ABE-ARCH-001、ABE-ENG-001、ABE-IMPL-001，不覆盖 ABE-AUD-002 / ABE-AUD-003 的审计证据。  
>
> **基线状态（2026-12-29 更新）**：本文件正文中的审计基线是 **ABE-AUD-003 R1.0**（PR #58，2026-12-07），
> 属于**历史基线**，其中的代码行号、commit 引用与阶段状态均以该基线为准，不再随 main 前进。
> 当前审计基线已推进到 **ABE-AUD-007**（见 `docs/audits/ABE-AUD-007_Independent_Technical_Audit_R1.0.md`），
> 整改登记见 `docs/assurance/remediation/ABE-REMEDIATION-AUDIT-R2-RESPONSE.md`。
> 本文件保留原文不改写，以便对照历史决策。

---

## 0. 路线决策摘要

### 0.1 总体判断

ABE 已具备独立行为建模与 Assurance 工具链的主要骨架：Canonical Behavior IR、MSC / SDL / BPMN Backend、跨模型检查、Compiler、Reference Runtime、Evidence / Conformance、CLI 和可视化能力均已进入仓库。

但当前工程阶段完成度不能直接等同于产品发布成熟度。ABE-AUD-003 的结论为：

**Architecture Approved with Conditions；Not Production Ready。**

主要发布风险集中在：

1. CI Workflow 结构与 Required Checks 可信度；
2. Fuzz / Mutation / Deep Quality 失败处理不 fail-closed；
3. Evidence Trust 与 Verified Contract 的信任锚点；
4. Runtime Outcome、Clock 与副作用不确定性语义；
5. 跨平台 Storage 和安全竞态验证；
6. 真实 Runtime Adapter 与 Evidence Provenance 闭环。

### 0.2 路线调整

采用双轴路线：

- **能力轴 E0–E6**：继续追踪架构和工程能力，不重命名、不抹除历史状态。
- **发布轴 R0–R3**：独立定义可交付版本和退出条件，避免把 PoC、参考实现或静态检查误报为生产保证。

发布顺序：

1. R0 — Developer Preview
2. R1 — Assurance Preview
3. R2 — Production Candidate
4. R3 — Production Release

阶段退出依据是可复现的测试、CI run、artifact 和独立审查，不以代码合并、文档完成或 Issue 自报完成作为唯一依据。

### 0.3 产品边界

ABE 是 Runtime-independent 的行为建模、验证、契约编译和 Assurance 基础设施，不内嵌 Agent Loop，不负责模型推理、Agent 调度或直接执行外部 ToolCall。

因此：
- Reference Runtime 用于验证 ABE 契约和参考语义，不等价于真实第三方 Runtime 集成。
- Runtime Adapter 负责采集和映射外部执行事实，不应伪造或推断未观测到的事件。
- Evidence Digest 只能证明内容完整性，不能单独证明 Producer 身份真实性。
- Unknown / Inconclusive / Skipped / Not Run 不得转换成 Pass 或 Verified。
- MSC / SDL / BPMN 是 Canonical IR 的派生视图，不得成为第二事实来源。

---

## 1. 当前工程状态与差距

以下状态来自仓库 README 与 ABE-AUD-003 R1.0；代码审计行号以 ABE-AUD-003 所记录的基准 commit `25cc66ffcbfa7375c353e35b293dca4456687b94` 为准。代码发生变化后必须重新定位。

| 能力阶段 | README 当前状态 | 路线判断 | 发布要求 |
|---|---|---|---|
| E0 Repo Bootstrap | 完成 | 基础工程基线已建立 | 干净环境构建、CI、文档与发布流程可复现 |
| E1 IR Foundation | 完成 | 核心语义底座已具备 | Schema、语义不变量、兼容性与负向测试持续有效 |
| E2 Modeling PoC | 完成 | 三类 Backend 和跨模型检查已具备 | Golden fixtures、Round-trip / consistency 回归稳定 |
| E3 Assurance PoC | 进行中 | 不能宣称形式化验证已完成 | TLA+ / Alloy 真实执行；UNKNOWN 保持非通过状态 |
| E4 Contract & Runtime | 完成 | Reference Runtime 已具备，但审计发现信任与执行语义缺口 | 修复 trust anchor、Outcome、Clock 并通过负向测试 |
| E5 Evidence & Conformance | 完成 | 结构已具备，生产级可信度未成立 | 签名验证、身份认证、Evidence 来源和消费者独立验证 |
| E6 Integration Release | 进行中 | 当前是接入契约和样例，不是真实 Runtime Integration | 至少一个真实 Runtime Adapter + 完整 Provenance E2E |

### 1.1 当前不应作出的声明

在对应验收证据产生前，不得宣称：
- ABE 已达到 Production Ready；
- TLA+ / Alloy 已完成真实模型检查；
- Codex / Hermes / Claude 已实现真实 Runtime Adapter；
- Reference Runtime 的 E2E 等同于外部 Runtime E2E；
- Evidence Digest 等同于数字签名或 Producer 身份认证；
- 所有平台 Storage 行为均已完成验证；
- Fuzz / Mutation 门禁已有效执行。

### 1.2 核心差距分类

| 维度 | 当前差距 | 影响 |
|---|---|---|
| 工程可靠性 | Workflow 结构异常、吞错命令 | 无法信任 CI 通过状态 |
| 行为语义 | Runtime Outcome / Clock 不完整 | 无法可靠解释执行结果和副作用 |
| 可信证据 | 签名验证、密钥有效期、Trust Anchor 不完整 | 不能可靠建立 Verified 结论 |
| Assurance | Runtime 事件与 Evidence 尚未形成可信闭环 | 无法独立证明外部执行符合契约 |
| 验证深度 | Fuzz、Property、Mutation、Windows suite 不完整 | 边界行为缺少足够验证 |
| 产品化 | 安装、发布包、兼容性、示例与发布说明需形成版本门禁 | 无法稳定交付和支持用户 |

---

## 2. 双轴路线：E0–E6 与 R0–R3

### 2.1 能力轴（保留现有阶段）

E0–E6 继续作为架构与能力分解，不因发布版本变化而重新定义历史状态。

- E0–E2：核心建模能力。
- E3：形式化与 Assurance PoC。
- E4：Contract Compiler 与 Reference Runtime。
- E5：Evidence、Trust 与 Conformance。
- E6：外部 Runtime Integration。

其中 E3、E6 继续保持进行中；E4、E5 的阶段标记只表示对应基础能力已实现，不代表 ABE-AUD-003 的安全和生产验收已通过。

**E3 拆分（2026-12-29，依据 ABE-AUD-007 §4.2）**：E3 一度把「工具链可调用」与「行为性质已验证」
混为一谈。投影文件当前把 IR 中的性质与不变量保存为注释，**不生成**真实的 TLA+ Predicate 或
Alloy Assert（`properties_encoded: false`）。这是刻意的安全设计——生成恒真性质会制造虚假的
验证成功——但它意味着 CI 的 TLA+ / Alloy Job 通过**不代表**行为性质已被形式化验证。因此 E3 拆为：

| 阶段 | 目标 | 完成标志 |
|---|---|---|
| E3-A 形式化工具链与投影基础设施 | 工具链锁定、投影生成、受限执行、结果归一化、UNKNOWN / TIMEOUT 非通过语义 | 已具备（工具链与投影可复现，UNKNOWN 不计通过） |
| E3-B 实际性质编码与状态空间验证 | 把 IR 性质与不变量编码为真实 Predicate / Assert，穷尽或受界搜索状态空间，反例可回指 IR 元素 | 未开始（`properties_encoded` 仍为 false） |

在 E3-B 完成之前，对外不得宣称「ABE 的行为性质已通过形式化验证」，只能宣称「形式化工具链与投影基础设施可用」。

### 2.2 发布轴（新增治理维度）

| 发布里程碑 | 产品定位 | 最低交付能力 | 不包含的承诺 |
|---|---|---|---|
| R0 Developer Preview | 可安装、可演示、可供开发者试用的行为建模与契约工具 | IR、MSC/SDL/BPMN、Validator、Compiler、Reference Runtime、基础 Conformance、稳定 CI | 不宣称外部 Runtime 已被可信验证；不宣称 Production Ready |
| R1 Assurance Preview | 可用于受控实验的行为 Assurance 工具链 | R0 + Evidence Trust、Trust Anchor、Outcome / Clock、Fuzz / Property / Mutation、Storage 验证 | 未完成真实 Runtime E2E 前，不宣称端到端外部执行保证 |
| R2 Production Candidate | 对至少一个真实 Runtime 提供可复核的契约执行与符合性证据 | R1 + 真实 Adapter、认证 Evidence、完整 Provenance、独立 Conformance E2E | 不自动扩展到未适配的 Runtime、版本或能力范围 |
| R3 Production Release | 可正式发布、维护和升级的生产版本 | R2 + 独立审计、发布供应链、兼容性策略、升级/回滚、安全响应和运维文档 | 不对未经声明的 Runtime / Profile / 场景作泛化保证 |

---

## 3. 发布里程碑与退出标准

### R0 — Developer Preview

**目标**：尽早交付可运行的 ABE 核心工具，验证开发者工作流和产品价值，同时明确限制。

范围：
- Canonical IR 读取、Schema / Semantic Validation；
- MSC / SDL / BPMN 生成和解析；
- Cross-model consistency checks；
- Behavior Compiler 与 Reference Runtime；
- 基础 Evidence / Conformance 报告；
- CLI Quickstart、可执行示例、安装与构建说明。

前置工作：
- #44 修复 Workflow YAML 结构并恢复可执行 jobs；
- #45 移除质量门禁吞错并建立 fail-closed；
- #46 修复 ADR 状态与证据检查；
- #53 建立 SBOM License fail-closed；
- 增加干净环境构建、CLI smoke tests、示例端到端测试；
- 形成版本号、CHANGELOG、发布说明、安装包 / 发布资产策略。

退出条件：
1. PR 和 main required checks 均真实执行并通过；
2. Workflow jobs 完整可见，无静默 skip 或吞错；
3. fmt / clippy / build / unit / integration / CLI smoke 全部通过；
4. 至少一个完整示例可从 IR 走到模型、Contract、Reference Runtime 和 Conformance Report；
5. 发布资产可在干净环境安装和运行；
6. 发布说明明确列出 E3、E6、Trust 与外部 Runtime 的限制；
7. 不存在已知会导致错误 Verified / Pass 的 P0 缺陷。

R0 不要求把 #47–#57 全部关闭，但不能绕过或弱化相关缺陷。凡涉及可信结论的能力必须明确标注为 preview / unverified / unsupported，并 fail-closed。

### R1 — Assurance Preview

**目标**：使 ABE 的 Assurance 结论具备可复核的安全语义和工程测试证据。

范围：
- #47 Evidence 签名验证、Producer 身份与密钥有效期；
- #48 Verified Contract 强制可信 Trust Anchor；
- #49 Runtime Execution Outcome 与副作用语义；
- #50 Clock 注入和 Evidence 时间语义；
- #51 Fuzz Workspace 与 IR Property Tests；
- #52 Mutation Report、阈值和豁免治理；
- #54 Windows Storage 完整回归；
- #55 Symlink Race / TOCTOU 负向验证；
- E3：真实 TLA+ / Alloy 工具执行与结果归档。

退出条件：
1. 签名真实性、digest 完整性、Producer 身份和 Trust Policy 明确分层；
2. 无效签名、未知/撤销/过期密钥不能获得 Trusted；
3. 缺少可信锚点不能输出 Verified；
4. Deny / NotStarted / FailedNoEffect / Indeterminate 等结果与副作用记录一致；
5. 生产 Evidence 时间来自明确 Clock Provider；
6. Fuzz、Property、Mutation 均实际执行，报告与 commit SHA 绑定；
7. Linux / Windows Storage 测试均实际运行；
8. TLA+ / Alloy 结果可复核；未执行的模型仍标记 UNKNOWN；
9. 所有相关负向测试和 Required Checks 通过。

### R2 — Production Candidate

**目标**：证明 ABE 可以对至少一个真实外部 Runtime 建立端到端、消费者可独立验证的行为符合性证据。

范围：
- #56：至少一个真实 Runtime Adapter / Event Collector；
- #57：IR → Contract → Runtime Binding → ToolCall → Runtime Event → Evidence → Consumer Verification → Conformance 完整链路；
- 选择首个 Runtime 作为受控集成对象，建议先评估 Codex 或 Hermes，按可观测性、事件完整性、版本稳定性和可重复测试能力作决策；
- 明确 Adapter 的 capability coverage、unsupported events、loss / sampling、clock source 和 trust boundary。

退出条件：
1. 至少一个真实 Runtime 被实际驱动，不以 mock 或 Reference Runtime 代替；
2. Runtime Event 可绑定 execution_id、tool_call_id、contract digest、IR digest 和 Runtime identity；
3. Producer 签名或可信采集边界可由 Consumer 独立验证；
4. 缺事件、篡改、重放、乱序、跨 execution 混用和身份不匹配均不能得到 Verified；
5. Conformance 结果能区分 Pass / Fail / Unknown / Inconclusive；
6. 输出可复核的原始事件、Evidence、Provenance Graph、测试日志和报告；
7. 独立审查确认没有把采集器自报字段当作可信证明。

### R3 — Production Release

**目标**：形成可安装、可升级、可维护、可审计的正式产品版本。

范围：
- 所有 P0 / P1 整改关闭，或经过正式风险接受流程批准的例外；
- 独立审计和 Closure Report；
- Release CI、SBOM、License、签名和制品校验；
- 版本兼容矩阵：IR Schema、Contract、Evidence、Adapter、CLI；
- 数据迁移、升级、回滚和兼容性策略；
- SECURITY.md、漏洞响应、支持策略、弃用策略；
- 用户指南、API 文档、集成指南、故障排查指南；
- 正式版本 Tag 和 Release Assets。

退出条件：
1. 独立审计确认 ABE-AUD-003 P0/P1 验收证据完整；
2. 干净 checkout 对最终 commit 重跑全部 required checks；
3. 发布制品、SBOM、签名、校验和与 commit / tag 对应；
4. 兼容性和升级/回滚测试通过；
5. 真实 Runtime 集成的支持范围、限制和版本矩阵明确；
6. Closure Report 经非实现者复核；
7. 维护者显式批准发布。

---

## 4. ABE-AUD-003 整改依赖与执行顺序

以下 Issue 是当前发布路线的工程主线。不得仅按 Issue 编号顺序机械执行，必须满足依赖关系。

| 顺序 | Issue | 工作包 | 进入条件 | 退出证据 |
|---|---|---|---|---|
| 0 | #44 | Workflow 结构恢复 | 基线确认 | YAML lint + GitHub jobs 完整 + PR/main run |
| 1 | #45 | Fail-closed 质量门禁 | #44 | 故障注入使 CI 失败；无吞错 |
| 1 | #46 | ADR Lifecycle / Evidence | #44 | 非法状态与缺证据负向测试 |
| 1 | #53 | SBOM License Gate | #44 | 缺失/非法 License 必须失败 |
| 2 | #47 | Evidence Trust | 可并行于 #44，但合入验收遵循统一 CI | 密码学签名、密钥过期/撤销负向向量 |
| 3 | #48 | Verified Contract Trust Anchor | #47 | 无锚点/错误锚点绝不 Verified |
| 2 | #49 | Runtime Outcome | 独立设计 | 副作用计数、故障注入和状态语义测试 |
| 3 | #50 | Runtime Clock | #49 | 注入时钟、时间戳负向测试 |
| 4 | #51 | Fuzz / Property | #44、#45 | Target 实际运行、Property 报告、crash regression |
| 4 | #52 | Mutation | #44、#45、#47、#48、#49 | Mutation 报告、阈值、critical mutant 规则 |
| 4 | #54 | Windows Storage | #44 | Windows 完整 Storage suite |
| 5 | #55 | Symlink Race | #54 | 并发替换负向测试与安全结论 |
| 6 | #56 | Real Runtime Adapter | #47、#48、#49 | 真实 Runtime 事件采集与认证 |
| 7 | #57 | Evidence Provenance | #47、#48、#49、#56 | 完整链路 E2E + 独立 Consumer Verification |

注意：
- #47 与 #49 可在 CI 恢复期间并行设计，但必须使用同一组契约语义审查。
- #52 的 mutation 范围依赖 Trust、Contract 和 Runtime Outcome 语义稳定。
- #55 是待验证竞态风险；在测试证明前不得称为已确认漏洞或已修复。
- #56 先选定单一首发 Runtime；不得同时铺开 Codex / Hermes / Claude 多个不完整适配器。
- #57 必须依赖真实 Adapter，mock E2E 只能作为单元/集成测试，不能作为生产验收。
- #51 / #52 的工具执行、报告生成和失败处理必须 fail-closed。

---

## 5. 工作流与并行策略

### 5.1 主线 Gate

采用严格顺序：

`Baseline → CI Restore → Gate Integrity → Trust / Runtime Semantics → Validation & Storage → Real Runtime → Independent Acceptance`

任何前置 Gate 未通过，不得将依赖阶段标记为完成。

### 5.2 可并行工作

- #44 是首要阻塞项，应单独作为 Phase 0。
- #46、#47、#49、#53 可在不污染主分支的前提下开展设计、代码定位和测试方案准备。
- #45 必须在 #44 修复后进入有效 CI 验收。
- #48 依赖 #47 的可信验证接口。
- #50 依赖 #49 的 Runtime 事件语义。
- #51、#54 依赖稳定 CI。
- #52 依赖 #47、#48、#49 的核心语义稳定。
- #55 依赖 #54 的跨平台测试基础。
- #56 依赖 #47、#48、#49 的接口和语义。
- #57 依赖 #56 的真实事件链。

### 5.3 Hermes 执行治理

Hermes 可以承担任务分解、代码审查、测试执行、证据归档和 PR 准备，但必须遵守：

1. 每个任务开始前读取 main 最新 SHA、Issue、ADR 和相关代码；
2. 先复现，再修改；不允许仅凭审计描述盲改；
3. 一个 Issue 对应一个可审查变更单元，避免混合无关重构；
4. 必须提交正向测试、负向测试和 CI 证据；
5. Unknown / Skipped / Not Run 不得统计为 Pass；
6. Mock 不能被描述为真实 Runtime；
7. 代码合并不自动等于 Issue 关闭；
8. 不自动 commit、push、merge、release；由维护者显式批准；
9. 不跨越依赖 Gate；不擅自扩大范围；
10. 每次交付报告包含 commit SHA、文件/符号/行号、测试命令、退出码、CI URL、artifact、剩余风险。

---

## 6. 版本、范围与兼容性治理

### 6.1 版本发布原则

建议版本序列：

- `0.1.0-dev.N`：内部开发构建；
- `0.1.0-preview.1`：R0 Developer Preview；
- `0.2.0-preview.1`：R1 Assurance Preview；
- `0.9.0-rc.1`：R2 Production Candidate；
- `1.0.0`：R3 Production Release。

版本号只是建议的发布命名方案，最终由维护者依据实际变更和兼容性决策确定；不得为了使用版本号而提前宣称阶段通过。

### 6.2 兼容性维度

正式发布前建立兼容矩阵，至少覆盖：

- Canonical IR Schema version；
- Behavior Contract version；
- Evidence Envelope / Signature profile version；
- Runtime Adapter protocol version；
- CLI command / output compatibility；
- MSC / SDL / BPMN Backend format compatibility；
- Storage format and migration version。

### 6.3 首发范围控制

首发版本应优先保证：
- 一个稳定的 Canonical IR 核心；
- 三个建模 Backend 的可重复生成和检查；
- 一个 Reference Runtime；
- 一个真实 Runtime Adapter（在 R2 阶段）；
- 一条完整 Evidence Provenance 链。

暂不把多 Runtime 全覆盖、复杂 Agent 编排、内嵌 Agent Loop、云端控制平面或多租户服务列入首发阻断范围，除非产品需求和架构 ADR 正式批准。

---

## 7. 产品化补充工作包

以下事项不是 ABE-AUD-003 的 14 项审计 Issue 替代品；应在对应发布阶段纳入正式计划。

| 工作包 | 主要交付物 | 最迟阶段 |
|---|---|---|
| CLI Product UX | 稳定参数、退出码、错误提示、机器可读输出 | R0 |
| Quickstart & Examples | 干净环境从 IR 到 Conformance 的可执行教程 | R0 |
| Release Packaging | 平台构建、校验和、安装与卸载说明 | R0 |
| Formal Verification Evidence | TLA+ / Alloy 实际运行记录、模型版本、结果摘要 | R1 |
| API / Schema Compatibility | IR / Contract / Evidence / Adapter 版本策略 | R1 |
| Runtime Adapter SDK | Adapter interface、event mapping、capability declaration、test harness | R2 |
| Provenance Viewer / Report | 可追溯链路、缺失事件、信任状态、Conformance 结果 | R2 |
| Security Operations | 漏洞报告流程、密钥轮换/撤销说明、响应策略 | R3 |
| Upgrade & Migration | 数据格式迁移、回滚、兼容性测试 | R3 |
| Independent Closure Audit | 审计报告、证据索引、风险接受记录 | R3 |

---

## 8. 发布状态定义

每个能力和每个发布 Gate 统一使用以下状态：

| 状态 | 含义 | 是否通过 |
|---|---|---|
| PASS | 验收条件全部满足，证据可复核 | 是 |
| FAIL | 明确违反验收条件 | 否 |
| BLOCKED | 被前置依赖或环境阻断 | 否 |
| UNKNOWN | 缺少足够证据，无法判断 | 否 |
| INCONCLUSIVE | 测试已执行但结果不能形成确定结论 | 否 |
| NOT RUN | 未执行 | 否 |
| WAIVED | 经正式风险接受批准的例外 | 不等同 PASS，需单独披露 |

Release Gate 不允许把多个状态折算为简单平均分。任一强制 P0 / P1 Gate 为 FAIL、BLOCKED、UNKNOWN、INCONCLUSIVE 或 NOT RUN 时，发布状态不得为 Production Ready。WAIVED 必须记录风险、理由、补偿控制、责任人、批准人和到期日。

---

## 9. 路线管理与定期复核

每个里程碑必须维护：

- Milestone owner；
- 关联 Issues；
- 依赖与阻塞关系；
- 验收条件；
- 测试与 CI run；
- Artifact / report；
- 支持范围和已知限制；
- 独立审查结论。

每次发布评议前更新：
1. README 的 E0–E6 能力状态；
2. 本路线图 R0–R3 发布状态；
3. ABE-AUD-003 Issue 状态与证据链接；
4. ADR 与兼容性矩阵；
5. CHANGELOG / Release Notes；
6. 未关闭风险与正式例外。

不得只依据 Issue closed 数量或 PR merged 数量计算完成度。

---

## 10. 当前执行建议

### 立即执行

1. 审查并合并 ABE-AUD-003 文档 PR #58，使审计基线进入 main；
2. 将 #44 作为唯一代码整改 Phase 0 入口；
3. #44 通过后执行 #45，建立真正有效的质量门禁；
4. 并行准备 #46、#47、#49、#53 的方案与测试设计；
5. 在 R0 发布前完成 CLI smoke、clean checkout、示例 E2E、安装和发布资产检查。

### 暂缓执行

- 不启动多个真实 Runtime Adapter；
- 不先做复杂 Dashboard / UI；
- 不增加新的 Backend 范式；
- 不扩大 Agent Loop / Orchestration 范围；
- 不以 mock 或示例事件宣布 E6 完成；
- 不以功能数量或代码量作为发布进度指标。

### 当前路线判定

| 目标 | 判定 |
|---|---|
| E0–E2 核心建模能力 | 已具备，持续回归 |
| R0 Developer Preview | 可作为最近发布目标；先完成发布门禁和交付检查 |
| R1 Assurance Preview | 被 Trust / Runtime / 验证体系整改阻断 |
| R2 Production Candidate | 被真实 Runtime Adapter 与 Provenance 阻断 |
| R3 Production Release | 尚未达到独立验收条件 |

**路线结论：先交付可明确界定能力边界的 Developer Preview，再逐步建立 Assurance 可信度，最后以一个真实 Runtime 的完整 Provenance E2E 作为 Production Candidate 的核心准入条件。**

---

## 附录 A — ABE-AUD-003 Issue 对照

- #44 CI Workflow 结构修复
- #45 Fail-closed 质量门禁
- #46 ADR 生命周期与证据检查
- #47 Evidence 签名与密钥验证
- #48 Verified Contract Trust Anchor
- #49 Runtime Execution Outcome
- #50 Runtime Clock
- #51 Fuzz / Property Testing
- #52 Mutation Testing
- #53 SBOM License Gate
- #54 Windows Storage 回归
- #55 Symlink Race 验证
- #56 真实 Runtime Adapter
- #57 Evidence Provenance 闭环

## 附录 B — 依据文档

- ABE-ARCH-001：总体架构设计与最终方案 R1.0
- ABE-ENG-001：独立项目总体架构、技术选型与工程实施规范 R1.0
- ABE-IMPL-001：实施路线图、工程分解与验收方案 R1.0
- ABE-AUD-002：历史工程审计基线（保留原始证据）
- ABE-AUD-003：全面工程审计与整改基线 R1.0（PR #58，待合并）
- Repository README：当前 E0–E6 状态与产品边界

---

文档结束 — ABE Development & Release Roadmap R1.0


## 11. Visualization Delivery Scope — TUI-only (2026-12-26)

The current interactive Visualization scope is **TUI-only**, in accordance with [ABE-ADR-014](../adr/ABE-ADR-014-web-tui-visualization-architecture.md).

| Item | Current-phase scope | Status / boundary |
|---|---|---|
| TUI | In scope; sole interactive visualization interface | Planned implementation; do not mark complete without code, tests, and CI evidence |
| Web Visualization | Out of current-phase scope | Existing frontend assets are retained as historical/experimental assets; no current delivery or maintenance commitment |
| Desktop GUI | Out of product scope | No Tauri, Electron, or native desktop client |
| CLI static visualization | Retained | Mermaid / SVG / PNG / PDF generation remains a CLI capability |

TUI implementation must remain a presentation layer over Application Services. Core domain and assurance capabilities remain UI-agnostic. The TUI must display authoritative backend results and must not independently calculate Conformance, Evidence Trust, Provenance, coverage, or formal-verification verdicts.

This scope decision does not change the E0–E6 capability states or R0–R3 release gates, and it does not close or downgrade any Assurance finding. Future Web UI work requires a separate scope decision.


## 12. Development and Local Deployment Environment — WSL2 (2026-12-26)

The maintainer has selected **Windows Host + WSL2 Ubuntu** as the normative local development, validation, integration, and local deployment environment.

- Source checkouts, Git, Rustup / Cargo, build artifacts, tests, quality gates, external formal tools, and local ABE services run inside WSL2 Ubuntu.
- Keep repositories and Cargo build directories in the WSL2 Linux filesystem; do not use Windows-mounted paths such as `/mnt/c` as the normal checkout or build root.
- Windows remains the host for editor / terminal integration. Windows-native builds are compatibility checks, not the primary local build path.
- GitHub Actions Linux runners remain the primary automated Linux validation baseline. WSL2 is not a substitute for native Linux CI.
- Existing Windows CI and Windows-specific Storage / process / filesystem checks remain required; WSL2 results cannot replace native Windows evidence.
- This decision defines local development and local deployment only. R3 production topology, service management, containerization, network exposure, secrets, persistence, backup, monitoring, upgrade, and rollback require separate design and acceptance.

Normative details: [ABE-ADR-016](../adr/ABE-ADR-016-wsl2-development-and-deployment.md) and [WSL2 Development and Deployment Guide](../guides/wsl2-development-and-deployment.md).
