# ABE-AUD-003 全面工程审计与整改基线 R1.0

> 文档类型：正式工程审计基线与整改控制文件  
> 仓库：BryanTianjx/agent-behavior-engineering  
> 审计基准分支：main  
> 审计基准提交：25cc66ffcbfa7375c353e35b293dca4456687b94  
> 审计日期：2026-12-07  
> 继承关系：继承 ABE-AUD-002，不替换、不覆盖 ABE-AUD-002 的历史审计结论与原始证据。  
> 执行状态：整改任务基线；不代表整改已完成或项目已达到 Production Ready。

---

## 0. 执行摘要

### 0.1 总体结论

**Architecture Approved with Conditions；Not Production Ready。**

ABE 的总体架构方向继续认可：Canonical Behavior IR 是权威行为语义；MSC / SDL / BPMN 是派生建模视图；Validator / Verifier 提供分层保证；Compiler 生成 Runtime Contract；Assurance 负责执行符合性证据闭环。本轮没有发现需要推倒重来的架构性理由。

生产验收仍被以下问题阻断：

1. 最新审计提交的 CI workflow 存在结构异常；对应 workflow run 失败且 jobs 列表为空。
2. Fuzz、Mutation、Deep Quality 命令通过 || true 吞掉失败，不能构成有效门禁。
3. ADR 状态检查器存在恒真状态判断，证据字段与负向测试不足。
4. Evidence Trust 没有正确消费 signature_valid；密钥过期判断仅比较年份。
5. new_verified() / load_and_verify() 在缺少 expected digest 时仍可产生已验证结论。
6. Adapter Deny 的确定未执行结果被记录为 Unknown；Executor 返回类型不能充分表达不确定副作用。
7. Runtime 多处使用固定 Unix Epoch 时间作为默认时间。
8. Fuzz harness、Property Test、Mutation Test 缺少完整可复核的执行证据。
9. SBOM license 异常仅输出 WARNING；Windows 未执行完整 Storage suite。
10. File Store 检查与打开之间存在待验证的 TOCTOU 竞态窗口。
11. Hermes / Codex / Claude 真实 Runtime 采集器、适配器和 Evidence provenance 闭环尚未证明。

### 0.2 审计范围与限制

本次依据 GitHub 主分支代码、工作流定义、提交差异、PR 描述和可读取的 Actions 元数据进行静态复核。审计基准提交为 25cc66ffcbfa7375c353e35b293dca4456687b94；仓库包含 22 个 Rust crates。

本轮没有在本地执行 cargo test、Fuzz、Mutation、YAML parser 或 Windows 测试。代码缺陷属于静态审查发现；workflow 结论引用 GitHub 已返回的 run 元数据。TOCTOU 是待验证风险，不应在测试前描述为已确认可利用漏洞。

### 0.3 严重级别

| 级别 | 定义 | 处置 |
|---|---|---|
| P0 | CI / 可信保证门禁失效，可能产生错误安全或验证结论 | 立即修复，阻断生产验收 |
| P1 | 关键安全语义、运行时语义或跨平台保证不完整 | 近期整改，关闭前不得宣称生产就绪 |
| P2 | 验证体系、治理或证据完整性不足 | 按依赖顺序整改 |
| P3 | 非阻断增强 | 后续版本 |

---

## 1. 审计历史继承与证据保留

ABE-AUD-002 继续作为历史审计基线。本文件只追加复核状态、残余问题、新发现和后续验收要求，不修改或覆盖旧报告。

分类规则：

- **历史问题**：ABE-AUD-002 已识别，本轮确认已完成或已关闭；保留原始证据。
- **整改不完整**：已有代码或 PR，但验收条件未满足，或门禁不能证明通过。
- **新发现问题**：本轮首次发现，或由本轮提交引入。
- **待验证风险**：静态审查提示风险，尚待负向测试确认。

### 1.1 已完成整改与原始证据登记

| 历史整改主题 | 原始证据 | 本轮复核 |
|---|---|---|
| File Store 路径隔离 | PR #34 | 路径约束已实现；符号链接并发替换仍需负向验证 |
| Evidence Envelope digest 消费端校验 | PR #35 | 保留已完成记录；digest 不等于 producer 身份认证 |
| Generic Runtime Adapter / E2E | PR #36 | 参考集成存在；不等于真实第三方 Runtime 采集 |
| Durable Execution 语义 | PR #38 | 契约/参考模型增强；生产级持久化执行未证明 |
| Capability Scope | PR #39；原 Issue #9 已关闭 | scope 结构化要求已补强，本轮未发现回归 |
| Conformance 四态 | PR #40 | 四态模型已补强；真实证据输入链仍需复核 |
| ADR 实施证据追踪 | PR #41 | 检查器已接入，但当前实现存在状态校验缺陷 |
| Fuzz / Mutation / CI 分层 | PR #43 | 整改不完整；当前 workflow 不能证明命令成功 |

PR 合并仅证明代码进入主分支，不自动证明生产验收完成。上述 PR、Issue、commit 和 workflow 证据必须继续保留，不得因新基线而删除。

---

## 2. 整改 Issue 总览

以下 AUD3-Fxx 是本文件内部稳定编号。GitHub Issue 创建后，Issue URL 应回填本节及对应详情。负责人先定义为角色，不擅自分配个人账号。

| ID | 分类 | 级别 | GitHub Issue 标题 | 负责人角色 | 依赖 |
|---|---|---:|---|---|---|
| AUD3-F01 | 新发现 | P0 | fix(ci): repair workflow YAML structure and restore required jobs | CI / Build Owner | 无 |
| AUD3-F02 | 整改不完整 | P0 | fix(quality): make fuzz mutation and deep tests fail closed | Test Infrastructure Owner | F01 |
| AUD3-F03 | 整改不完整 | P1 | fix(governance): enforce ADR lifecycle and evidence invariants | Architecture Governance Owner | F01 |
| AUD3-F04 | 整改不完整 | P0 | fix(evidence): enforce cryptographic signature validity and key expiry | Evidence Security Owner | 无 |
| AUD3-F05 | 整改不完整 | P0 | fix(conformance): require explicit trust anchors for verified loading | Runtime Assurance Owner | F04 |
| AUD3-F06 | 整改不完整 | P1 | fix(runtime): distinguish rejected not-started and indeterminate outcomes | Runtime Semantics Owner | 无 |
| AUD3-F07 | 整改不完整 | P1 | fix(runtime): inject trusted clock and validate evidence timestamps | Runtime Assurance Owner | F06 |
| AUD3-F08 | 整改不完整 | P1 | test(fuzz): add executable fuzz workspace and IR properties | Test Infrastructure Owner | F01, F02 |
| AUD3-F09 | 整改不完整 | P1 | test(mutation): enforce mutation score and preserve reports | Test Infrastructure Owner | F01, F02 |
| AUD3-F10 | 整改不完整 | P1 | fix(supply-chain): fail on invalid or missing SBOM license metadata | Supply Chain Owner | F01 |
| AUD3-F11 | 整改不完整 | P1 | test(storage): restore cross-platform storage regression coverage | Storage Owner | F01 |
| AUD3-F12 | 待验证风险 | P1 | test(storage): prove symlink race resistance for confined operations | Storage Security Owner | F11 |
| AUD3-F13 | 历史问题 / 整改不完整 | P1 | feat(integrations): implement verifiable runtime event collectors | Integrations Owner | F04, F05, F06 |
| AUD3-F14 | 历史问题 / 整改不完整 | P1 | feat(assurance): bind runtime actions to authenticated execution evidence | Assurance Owner | F04, F05, F06, F13 |

---

## 3. 逐项审计发现与验收定义

### AUD3-F01 — CI Workflow YAML 结构异常

- 分类：新发现；级别：P0。
- 位置：.github/workflows/ci.yml:459–463；独立根级 | 位于 license-sbom-consistency job 的 Python heredoc 之后、adr-consistency job 之前。
- 证据：[基准 workflow](https://github.com/BryanTianjx/agent-behavior-engineering/blob/25cc66ffcbfa7375c353e35b293dca4456687b94/.github/workflows/ci.yml)，[基准提交](https://github.com/BryanTianjx/agent-behavior-engineering/commit/25cc66ffcbfa7375c353e35b293dca4456687b94)，workflow run 47682255378（failure；Jobs API 返回空列表）。
- 判断：孤立根级 | 是 workflow 结构异常的静态证据；run 失败与空 jobs 相符。本轮未运行本地 YAML parser，不声称已完成本地复现。
- 整改：删除无效标量；增加 YAML 与 GitHub Actions workflow lint；确认 license、ADR、Fuzz、Mutation、Deep Quality jobs 均被正确识别。
- 负向测试：在临时 workflow fixture 插入孤立 | 或错误缩进，lint 必须失败；正常 fixture 必须通过。
- CI 证据：YAML lint log；PR run 与 main push run 中预期 jobs 完整可见。
- 关闭条件：修复合并后 PR 与 main workflow run 均成功，jobs 完整，结果绑定 commit SHA。

### AUD3-F02 — Fuzz / Mutation / Deep Quality 失败被吞

- 分类：整改不完整；级别：P0；关联 ABE-AUD-002 Issue #14 / PR #43。
- 位置：.github/workflows/ci.yml:498–509、535–538、565。
- 代码问题：cargo install cargo-fuzz、cargo fuzz build/run、cargo install cargo-mutants、cargo mutants、cargo test --workspace --locked --all-features 等命令使用 || true。
- 整改：删除吞错；工具安装失败、目标不存在、构建失败、测试失败、报告缺失均必须失败；报告上传可使用 if: always()，但不得改变测试退出状态。
- 负向测试：安装命令失败、fuzz target 不存在、property assertion 失败、mutation 命令非零退出、mutation report 缺失，均必须使 job 失败。
- CI 证据：工具版本、命令、退出码、报告 artifact、commit SHA。
- 关闭条件：所有故障注入均 fail-closed；PR fast 和 main deep 门禁均有真实执行证据。

### AUD3-F03 — ADR Consistency 状态与证据检查不完整

- 分类：整改不完整；级别：P1；关联 ABE-AUD-002 Issue #15 / PR #41。
- 位置：scripts/check_adr_consistency.py:31–43、137–148、163–176、198、228；scripts/test_adr_consistency_negative.py:1–16、90–220。
- 代码问题：VALID_STATUSES 已定义但 status_is_valid = True 恒真；Implemented 未强制 code_path；Tested 未强制 test_path；负向测试没有真正验证非法状态；路径测试仍引用模块级 REPO_ROOT，隔离不彻底。
- 整改：严格枚举生命周期状态；Implemented 绑定真实代码路径与 commit；Tested 绑定真实测试路径与 CI run；Verified 绑定报告；Released 绑定 release/tag；路径解析统一使用注入 repo root；索引状态由明确等级计算。
- 负向测试：BogusStatus；Implemented 缺 code_path / commit；Tested 缺 test_path / ci_run；路径不存在；Verified 缺报告；Released 缺 release；索引与正文状态不一致；临时仓库不得访问真实仓库路径。
- CI 证据：逐规则负向测试输出、checker log、commit 绑定。
- 关闭条件：所有负向 fixture 均按预期失败，真实 ADR 全量通过，证据字段可追溯。

### AUD3-F04 — Evidence Trust 未强制消费签名验证结果

- 分类：整改不完整；级别：P0。
- 位置：crates/abe-evidence/src/trust.rs:117–140、148–176、194–202。
- 代码问题：TrustPolicy::effective_trust() 检查 signature 是否存在，却未检查 signature_valid；is_expired_rfc3339() 仅比较年份，同年内过期时间无法正确识别。签名字符串存在或 payload digest 正确，都不能单独证明 producer 身份真实。
- 整改：通过独立 SignatureVerifier / KeyResolver 验证签名、身份、key id/version、撤销和到期；严格解析 RFC3339 并注入时钟；明确签名覆盖 payload 与需认证的 envelope metadata；区分 digest integrity、signature authenticity、identity authentication 和 policy trust。
- 负向测试：签名存在但无效；签名篡改；不支持算法；同年过期 key；非法时间戳；revoked/unknown key；错误 key version；篡改签名覆盖范围内 metadata；producer 自报 authenticated / signature_valid 不得绕过 consumer verifier。
- CI 证据：密码学测试向量、错误签名向量、过期/撤销 key 测试；证明真实 verifier 被调用。
- 关闭条件：只有 consumer 独立验证成功才可提升信任；所有负向测试通过。

### AUD3-F05 — Verified Contract 缺少强制 Trust Anchor

- 分类：整改不完整；级别：P0。
- 位置：crates/abe-conformance/src/runtime.rs:226–265、1096–1122。
- 代码问题：ReferenceRuntime::new_verified() 的 expected_contract_digest / expected_ir_digest 均为 Option；二者均 None 时仍可能生成 verification_passed=true。ContractLoader::load_and_verify() 也允许缺少两个 expected digest。
- 整改：拆分加载、schema 校验、digest integrity、IR binding、Runtime authorization 状态；verified API 必须要求可信 expected digest 或可信 manifest/signature anchor；缺少锚点返回 Unverified / InsufficientTrustAnchor。
- 负向测试：两个 digest 均 None；只有 contract digest；只有 IR digest；digest mismatch；锚点来自被验证文件自身。任何不足不得输出 Verified。
- CI 证据：无锚点、部分锚点、错误锚点、正确锚点四组测试和状态断言。
- 关闭条件：无可信锚点绝不产生 verification_passed=true。

### AUD3-F06 — Runtime Execution Outcome 语义不一致

- 分类：整改不完整；级别：P1。
- 位置：crates/abe-conformance/src/runtime.rs:118–120、478–479、836–843、1061–1063。
- 代码问题：Adapter Deny 分支注释明确无副作用，却记录为 Unknown；Unknown 表示外部副作用可能发生但本地无法确认。ToolExecutor::execute 仅返回 Result<String,String>，不能充分表达执行后响应丢失等不确定结果。
- 整改：统一区分 RejectedBeforeStart / NotStarted、Started、Succeeded、FailedNoEffect、Indeterminate 等语义；定义 idempotency key、结果查询和恢复策略。
- 负向测试：Deny 时 executor 调用次数为 0；Capability Deny 副作用计数为 0；执行前失败为 FailedNoEffect；副作用后丢响应为 Indeterminate；恢复后不得重复执行非幂等动作。
- CI 证据：fake executor 故障注入、调用计数、副作用计数、状态迁移 trace。
- 关闭条件：Outcome、事件、Evidence、Durable Recovery 对同一执行结果解释一致。

### AUD3-F07 — Runtime 默认时间戳使用固定 Epoch

- 分类：整改不完整；级别：P1。
- 位置：crates/abe-conformance/src/runtime.rs:218、263、924、984、1231、1236。
- 代码问题：固定 1970-01-01T00:00:00Z 可作为测试占位，但不能作为真实运行时发生时间或可信验证时间。
- 整改：注入 Clock trait；测试使用 deterministic clock；生产使用明确时钟源；区分 observed_at / persisted_at 并记录 clock_source；时间不可用时显式标记 unavailable，不伪造 Epoch。
- 负向测试：生产配置 Epoch sentinel；时钟回拨；时区/无效时间；时钟不可用；事件时间与持久化时间分离断言。
- CI 证据：Clock fake 测试、生产路径 Epoch 扫描、时间语义文档。
- 关闭条件：生产 Evidence 时间均来自显式 clock provider，缺失语义明确。

### AUD3-F08 — Fuzz Harness 与 Property Test 未达到验收标准

- 分类：整改不完整；级别：P1；关联 ABE-AUD-002 Issue #14 / PR #43。
- 位置：.github/workflows/ci.yml:492–509；预期 fuzz/Cargo.toml 本轮读取返回 404；tests/fuzz/crashes/CRASHES.md。
- 证据：PR #43 描述明确把 abe-ir serialization round-trip / digest determinism property tests 标为 planned。
- 整改：提交可构建 fuzz workspace、targets、corpus、锁定工具版本；targets 必须调用生产 parser / IR deserialize / validator；增加 IR round-trip、digest determinism、canonicalization property tests；crash fixture 必须回归。
- 负向测试：target 不存在；target 注入 panic；digest 不稳定；crash fixture 回放。
- CI 证据：target build log、运行时长、执行次数、corpus、crash artifact、property case/seed。
- 关闭条件：声明的 target 均真实构建运行；Property Test 不再是 planned；失败不被吞。

### AUD3-F09 — Mutation Testing 缺少可信报告与阈值

- 分类：整改不完整；级别：P1；关联 ABE-AUD-002 Issue #14 / PR #43。
- 位置：.github/workflows/ci.yml:519–544。
- 代码问题：mutation 命令失败被吞；报告存在性和解析未形成强制门禁；未定义 critical mutation 阈值与豁免策略。
- 整改：对 Evidence / Trust / Conformance / Capability Scope 指定 mutation 范围；生成机器可读报告；定义 score 或 critical mutant 全 kill 规则；豁免必须有理由、owner、期限。
- 负向测试：critical mutant 存活；报告缺失；工具安装失败；豁免缺 owner / expiry / justification。
- CI 证据：mutation report、score、survivor 清单、豁免记录、工具版本。
- 关闭条件：缺报告和 critical surviving mutant 必须失败；豁免可审计。

### AUD3-F10 — SBOM License 检查只输出 WARNING

- 分类：整改不完整；级别：P1。
- 位置：.github/workflows/ci.yml:435–460。
- 代码问题：缺失或不允许 license expression 仅打印 WARNING，脚本仍可能返回 0；SBOM 缺失不得被误报为通过。
- 整改：未知/缺失 license 默认失败；例外登记理由、范围、owner、到期时间；SBOM 与本次构建 SHA 绑定。
- 负向测试：缺失 expression；不允许 license；SBOM 缺失；例外过期。
- CI 证据：SBOM artifact、allowlist 版本、例外清单、退出码。
- 关闭条件：未知/缺失许可不能静默通过；SBOM 与构建提交绑定。

### AUD3-F11 — Windows Storage 完整回归未执行

- 分类：整改不完整；级别：P1。
- 位置：.github/workflows/ci.yml:51–86。
- 代码问题：完整 Storage suite 仅 Linux 执行；Windows 因 project:<id> 中冒号不符合 NTFS 命名规则而跳过完整 suite，只执行路径安全专项测试。
- 整改：将逻辑 project ID 与平台安全物理目录名映射分离；Windows / Linux 均运行完整 Storage suite。
- 负向测试：Windows 路径映射冲突；跨平台同一逻辑项目映射；两个平台完整测试集合语义一致。
- CI 证据：Windows + Linux 完整 Storage job；跳过测试数为 0，或例外逐项批准。
- 关闭条件：两平台完整回归通过，平台差异封装在路径映射层。

### AUD3-F12 — File Store Symlink TOCTOU 待验证风险

- 分类：待验证风险；级别：P1；关联 PR #34。
- 位置：crates/abe-storage/src/confined.rs:252–287、290–294、297–304、318–322。
- 代码问题：refuse_symlink_components() 先执行 symlink_metadata()，之后 read_to_string()/read() 再经 Dir handle 打开；检查与使用分离，需要验证并发替换竞态。cap-std handle-relative confinement 有价值，但不能据此直接断言内部 symlink 竞态已消除。
- 整改：审查 cap-std / OS open semantics；优先采用原子、handle-relative、no-follow 打开；对 read/write/rename/remove 建立竞态测试。
- 负向测试：在 metadata 检查与打开之间并发替换最终文件或目录组件为指向 root 外部的 symlink；Linux 与适用的 Windows reparse point 场景执行。
- CI 证据：可重复竞态测试、OS/文件系统信息、底层 API 语义审查。
- 关闭条件：负向竞态测试不能越界；若平台保证不同，记录限制和安全假设。测试前不得称为已确认漏洞。

### AUD3-F13 — 真实第三方 Runtime Adapter 尚未落地

- 分类：历史问题 / 整改不完整；级别：P1。
- 位置：README.md:134（E6 Integration Release）；integrations/codex/、integrations/hermes/、integrations/claude/、integrations/generic/。
- 证据：README 说明集成目录当前主要是契约与样例，尚无真实采集器/适配器，enforced_features 为空。
- 整改：定义 Runtime Integration Conformance Contract；先实现至少一个真实 Runtime 的事件采集、ToolCall 请求/响应关联、Capability / Policy 结果采集、异常和重试语义；不支持能力显式标记 unsupported。
- 负向测试：adapter 未启用不得 Verified；event 缺失/重复/乱序/伪造 tool_call_id；绕过 hook；工具成功但无对应 runtime event。
- CI 证据：真实 Runtime integration tests、版本矩阵、原始 event fixture、映射报告、enforced_features。
- 关闭条件：至少一个真实 Runtime 完成端到端 conformance；其他集成准确标记未实现/未验证。

### AUD3-F14 — Runtime 执行与 Evidence Provenance 未形成完整闭环

- 分类：历史问题 / 整改不完整；级别：P1。
- 位置：crates/abe-evidence/、crates/abe-conformance/、integrations/*；依赖 F04/F05/F06/F13。
- 问题：digest 只能证明被摘要覆盖的数据一致，不能自动证明 producer 身份真实；Reference Runtime E2E 不能证明真实第三方 ToolCall 与 Evidence 一一对应。
- 整改：建立 IR → Contract → Runtime Binding → ToolCall → Runtime Event → Evidence Envelope → Consumer Verification → Conformance Result provenance chain；每个节点有稳定关联 ID 和信任边界；无法证明时不得在 provenance 层报告 Verified（链不完整以诊断/备注报告，状态结论按 ADR-009：仅 Contradiction 降至至多 PARTIAL）。
- 负向测试：替换链路 ID、contract digest、IR digest、tool_call_id；缺 runtime event；伪造 producer；过期 key；事件重放、跨 execution 混用和乱序。
- CI 证据：真实 Runtime 端到端正向/负向 fixture、provenance graph、消费者独立验证报告。
- 关闭条件：至少一个真实 Runtime 的完整 provenance chain 可复核；provenance 任何断链都不能产生 Verified（状态结论另按 ADR-009 判定）。

---

## 4. 整改依赖与执行顺序

| Phase | 任务 | 目标 / 退出条件 |
|---|---|---|
| 0 | F01 | 恢复 workflow 可解析、jobs 可执行；PR 与 main run 成功 |
| 1 | F02、F03、F10 | CI fail-closed、ADR 和 SBOM 门禁有效；故障注入可使 CI 失败 |
| 2 | F04、F05、F06、F07 | Trust、digest、outcome、clock 语义及负向测试通过 |
| 3 | F08、F09、F11、F12 | Fuzz、Property、Mutation、Windows Storage、竞态证据完整 |
| 4 | F13、F14 | 至少一个真实 Runtime 通过完整 conformance 和 provenance |
| 5 | 独立验收 | 所有 P0/P1 关闭，证据可复核，无未批准例外 |

依赖关系：

- F01 → F02、F03、F08、F09、F10、F11。
- F11 → F12。
- F04 → F05。
- F06 → F07。
- F04、F05、F06 → F13。
- F04、F05、F06、F13 → F14。
- F08/F09 不得先于 F02 的 fail-closed 修复宣布完成。
- F13 不得先于 F04/F05/F06 定义真实 Runtime Verified 语义。

---

## 5. 统一负向测试规范

每个负向测试必须登记 Test ID、被测 crate/module/function、故障注入、预期退出码/状态、side-effect assertion、证据路径、CI job、commit SHA。

必须覆盖：

1. Fail-closed：工具缺失、解析失败、digest 缺失、签名无效、未知状态不得通过。
2. Tampering：payload、metadata、contract、IR digest、producer identity 篡改。
3. Replay / Duplication：重复事件、重复 ToolCall、跨 execution 复用 Evidence。
4. Ordering：事件乱序、时间回拨、恢复状态乱序。
5. Concurrency：symlink 替换竞态、并发执行与持久化竞争。
6. Cross-platform：Linux / Windows 路径与文件语义。
7. Fault injection：Executor 超时、执行后丢失响应、Runtime 中断、工具安装失败。
8. Governance：非法 ADR 状态、缺少证据、失效豁免、过期例外。

测试真实性：

- 测试必须调用生产代码路径；mock 必须说明边界和真实集成补足方式。
- Unknown、Skipped、Not Run 不得统计为 Pass。
- Warning 不得作为安全/合规门禁成功证据。
- 测试结果必须绑定 commit SHA、workflow run URL 和 artifact。

---

## 6. CI 验收与 Issue 关闭条件

### 6.1 必须建立的门禁

| Gate | 触发 | 失败条件 | 证据 |
|---|---|---|---|
| Workflow YAML Lint | 每个 PR | YAML / workflow schema 无效 | lint log |
| Format / Clippy / Build / Unit | 每个 PR | 任一命令非零 | job log |
| ADR Consistency | ADR/docs/CI 变更及主门禁 | 状态、路径、证据、索引不一致 | checker output |
| Evidence Trust Negative | Evidence / Trust 变更 | 无效签名或过期 key 未拒绝 | test report |
| Contract Verification | Contract / Conformance 变更 | 无 trust anchor 仍标记 verified | test report |
| Runtime Outcome | Runtime / Adapter 变更 | 状态与副作用不一致 | event trace |
| Fuzz Fast / Deep | PR / main schedule | target 构建失败、crash、运行失败 | fuzz artifacts |
| Mutation Deep | main / schedule | critical mutant surviving 或 report 缺失 | mutation report |
| SBOM / License | main / release candidate | 未批准 license 或 SBOM 缺失 | SBOM + policy report |
| Storage Linux + Windows | 每个 PR | 任一平台完整回归失败 | test matrix |
| Runtime Integration | adapter 变更 / release | 事件采集或 provenance 断链 | raw events + conformance report |

### 6.2 Required Check 原则

- P0 / P1 门禁配置为 required status checks。
- 不允许 || true、continue-on-error 或静默 skip 掩盖失败。
- if: always() 只用于报告和 artifact 上传，不能把失败 job 转为成功。
- Skipped 只能用于明确不适用的任务，必须说明原因，不得当作验收通过。
- CI 失败、job 缺失、artifact 缺失、测试未执行都不得视为通过。

### 6.3 Issue 最终关闭条件

每项 Issue 关闭前必须满足：

1. 修复已合并到 main，PR 链接明确。
2. 代码文件、函数、行号与审计定位完成映射。
3. 正向和全部要求的负向测试通过。
4. CI run 成功且绑定合并 commit。
5. 测试 artifact / 日志可访问并保留。
6. 文档、README、ADR、接口契约同步更新。
7. 无吞错命令、静默跳过、虚假默认值或无证据 PASS。
8. 例外登记理由、风险、owner、到期时间和补偿控制。
9. 独立审计者确认关闭，而非实现者自报完成。

**P0/P1 不允许仅凭代码已合并关闭。**

---

## 7. Hermes 统一执行输入

### 7.1 全局任务指令

项目：BryanTianjx/agent-behavior-engineering  
基线：ABE-AUD-003 R1.0  
审计基准提交：25cc66ffcbfa7375c353e35b293dca4456687b94

你是 ABE 工程整改执行代理。按本文件 Phase 和依赖 DAG 执行，不得自行改变验收口径。

强制约束：

1. 先读取 ABE-AUD-002、ABE-AUD-003、相关 ADR、Issues 和 PR。
2. 不覆盖 ABE-AUD-002 历史与原始证据。
3. 每项任务开始前重新读取 main 最新 SHA。
4. 先复现问题，再修改；不得仅凭审计描述盲改。
5. Phase 0 未通过，不得开始依赖 CI 的后续验收。
6. 每项任务必须增加可重复负向测试。
7. 不允许 || true、continue-on-error、静默 skip 或默认成功值掩盖失败。
8. Unknown / Skipped / Not Run 不得统计为 Pass。
9. 不得把 mock E2E 描述为真实 Runtime integration。
10. 输出代码定位、测试命令、结果、CI run、artifact 和剩余风险。
11. 不自动 commit、push、merge、release；等待维护者明确批准。
12. 不扩大任务范围；额外发现先登记，不顺手重构无关模块。

每个 Issue 的交付物：

- Root cause and reproduction
- Changed files + symbols + line ranges
- Positive tests
- Negative tests with stable Test IDs
- CI evidence (run URL + commit SHA + artifact)
- Documentation / ADR updates
- Residual risks
- Close recommendation: PASS / BLOCKED / NEEDS REVIEW

### 7.2 分阶段任务

**PHASE 0 — CI RESTORATION：AUD3-F01**
检查 ci.yml 459–463；先复现 YAML 解析问题；修复结构；执行 workflow lint；确认 GitHub Actions jobs 完整。PR 与 main workflow run 有效之前不得进入后续验收。

**PHASE 1 — GATE INTEGRITY：AUD3-F02 / F03 / F10**
移除吞错；补充故障注入；修复 ADR 状态和证据校验；补齐非法状态与路径隔离负向测试；SBOM license fail-closed；保留原 Issue/PR 证据。

**PHASE 2 — TRUST AND RUNTIME SEMANTICS：AUD3-F04 / F05 / F06 / F07**
强制独立签名验证与完整 key expiry；区分 digest integrity 和 producer authenticity；Verified contract 强制可信锚点；修正执行结果语义和副作用不确定性；用注入时钟替代生产 Epoch sentinel。

**PHASE 3 — VALIDATION AND STORAGE ASSURANCE：AUD3-F08 / F09 / F11 / F12**
建立真实 fuzz workspace 和 targets；增加 IR property tests；Mutation 报告与阈值强制；恢复 Windows 完整 Storage suite；增加 symlink 并发替换测试。没有证据不得宣称 TOCTOU 已利用或已修复。

**PHASE 4 — REAL RUNTIME ASSURANCE：AUD3-F13 / F14**
先接入一个真实 Runtime；将 runtime event 绑定 tool_call_id、execution_id、contract digest、IR digest；独立验证 producer identity 和 signature；缺失或矛盾事件返回 Unknown/Inconclusive，绝不 Verified；输出完整 provenance chain。

**PHASE 5 — INDEPENDENT ACCEPTANCE**
干净 checkout 重跑 required checks；复核 P0/P1；确认每个 run 对应最终测试 commit；生成 ABE-AUD-003 Closure Report；没有完整证据不得标记 Production Ready。

### 7.3 Hermes 单任务模板

TASK_ID：AUD3-Fxx  
BASELINE：ABE-AUD-003 R1.0  
ISSUE：对应 GitHub Issue URL  
DEPENDENCIES：已完成的 AUD3-Fxx  
OWNER：负责人角色 / GitHub assignee

Preconditions：读取代码与测试；确认 main SHA；复现问题。  
Implementation：最小完整修复；除非 Issue 明确授权破坏性变更，否则保持公共 API 兼容；增加稳定正向和负向测试；更新文档与 ADR。  
Acceptance：负向测试全部通过；相关 CI 实际执行而非 skipped；无吞错；证据绑定 SHA 和 workflow run；无无关改动。  
Report：根因、文件/符号/行号、变更、测试命令和结果、CI URL/SHA/artifacts、剩余风险、关闭建议。

---

## 8. 生产就绪判定

本文件完成的是审计归档和整改基线定义，不代表整改已完成。

生产就绪必须满足：

- 所有 P0 关闭。
- 所有 P1 关闭，或经正式风险接受流程批准例外。
- Trust / Evidence 的身份认证、签名验证、digest integrity 和 provenance 边界明确。
- Runtime Outcome 与副作用、恢复、Evidence 状态一致。
- 至少一个真实第三方 Runtime 完成端到端集成与 conformance。
- Fuzz / Property / Mutation / Cross-platform CI 真实执行并有可复核报告。
- Required Checks fail-closed，无被吞掉的失败。
- ABE-AUD-003 Closure Report 经独立审计者复核。

**最终结论：ABE 架构方向继续批准，但生产就绪评议暂不通过。**

---

## 附录 A — 代码证据索引

| 文件 | 行号 | 审计用途 |
|---|---:|---|
| .github/workflows/ci.yml | 459–463 | YAML 结构异常 |
| .github/workflows/ci.yml | 498–509 | Fuzz 失败被吞 |
| .github/workflows/ci.yml | 519–544 | Mutation 失败被吞 / 报告门禁不足 |
| .github/workflows/ci.yml | 565 | Deep Quality 失败被吞 |
| .github/workflows/ci.yml | 435–460 | SBOM license 只输出 WARNING |
| .github/workflows/ci.yml | 51–86 | Windows Storage 完整测试被跳过 |
| scripts/check_adr_consistency.py | 31–43 | 状态与证据字段 |
| scripts/check_adr_consistency.py | 137–148 | 非法状态判断恒真 |
| scripts/check_adr_consistency.py | 163–176 | 证据字段要求 |
| scripts/check_adr_consistency.py | 198、228 | repo root 路径隔离 |
| scripts/test_adr_consistency_negative.py | 1–16、90–220 | 负向测试覆盖不足 |
| crates/abe-evidence/src/trust.rs | 117–140 | TrustPolicy 未检查 signature_valid |
| crates/abe-evidence/src/trust.rs | 148–176 | ProducerIdentity 验证字段 |
| crates/abe-evidence/src/trust.rs | 194–202 | 年份级 expiry |
| crates/abe-conformance/src/runtime.rs | 218、226–265 | Epoch 默认值与 optional digest |
| crates/abe-conformance/src/runtime.rs | 118–120、478–479、836–843、1061–1063 | Executor / Deny / Unknown 语义 |
| crates/abe-conformance/src/runtime.rs | 1096–1122 | optional digest loader |
| crates/abe-storage/src/confined.rs | 252–294 | symlink 检查与 read 分离 |
| README.md | 134 | E6 Integration Release 状态 |

行号以审计基准提交 25cc66ffcbfa7375c353e35b293dca4456687b94 为准。后续代码变更后，Issue / PR 必须更新定位，不得沿用过期行号。

## 附录 B — 原始证据链接

- [基准提交 25cc66f](https://github.com/BryanTianjx/agent-behavior-engineering/commit/25cc66ffcbfa7375c353e35b293dca4456687b94)
- [CI Workflow](https://github.com/BryanTianjx/agent-behavior-engineering/blob/25cc66ffcbfa7375c353e35b293dca4456687b94/.github/workflows/ci.yml)
- [ADR Checker](https://github.com/BryanTianjx/agent-behavior-engineering/blob/25cc66ffcbfa7375c353e35b293dca4456687b94/scripts/check_adr_consistency.py)
- [ADR Negative Tests](https://github.com/BryanTianjx/agent-behavior-engineering/blob/25cc66ffcbfa7375c353e35b293dca4456687b94/scripts/test_adr_consistency_negative.py)
- [Evidence Trust](https://github.com/BryanTianjx/agent-behavior-engineering/blob/25cc66ffcbfa7375c353e35b293dca4456687b94/crates/abe-evidence/src/trust.rs)
- [Conformance Runtime](https://github.com/BryanTianjx/agent-behavior-engineering/blob/25cc66ffcbfa7375c353e35b293dca4456687b94/crates/abe-conformance/src/runtime.rs)
- [Confined Storage](https://github.com/BryanTianjx/agent-behavior-engineering/blob/25cc66ffcbfa7375c353e35b293dca4456687b94/crates/abe-storage/src/confined.rs)
- [README](https://github.com/BryanTianjx/agent-behavior-engineering/blob/25cc66ffcbfa7375c353e35b293dca4456687b94/README.md)
- [PR #43 Fuzz / Mutation / CI](https://github.com/BryanTianjx/agent-behavior-engineering/pull/43)
- [PR #41 ADR Evidence](https://github.com/BryanTianjx/agent-behavior-engineering/pull/41)
- [PR #40 Conformance 四态](https://github.com/BryanTianjx/agent-behavior-engineering/pull/40)
- [PR #39 Capability Scope](https://github.com/BryanTianjx/agent-behavior-engineering/pull/39)
- [PR #38 Durable Execution](https://github.com/BryanTianjx/agent-behavior-engineering/pull/38)
- [PR #36 Generic Runtime Adapter](https://github.com/BryanTianjx/agent-behavior-engineering/pull/36)
- [PR #35 Evidence Digest](https://github.com/BryanTianjx/agent-behavior-engineering/pull/35)
- [PR #34 File Store Confinement](https://github.com/BryanTianjx/agent-behavior-engineering/pull/34)

---

文档结束 — ABE-AUD-003 R1.0


## 附录 C — GitHub Issue 映射（已创建）

| 审计 ID | GitHub Issue | 依赖 |
|---|---|---|
| AUD3-F01 | [#44 修复 CI Workflow 结构](https://github.com/BryanTianjx/agent-behavior-engineering/issues/44) | 无 |
| AUD3-F02 | [#45 恢复 fail-closed 质量门禁](https://github.com/BryanTianjx/agent-behavior-engineering/issues/45) | #44 |
| AUD3-F03 | [#46 修复 ADR 生命周期与证据校验](https://github.com/BryanTianjx/agent-behavior-engineering/issues/46) | #44 |
| AUD3-F04 | [#47 强制 Evidence 签名验证与密钥到期检查](https://github.com/BryanTianjx/agent-behavior-engineering/issues/47) | 无 |
| AUD3-F05 | [#48 Verified Contract 强制可信锚点](https://github.com/BryanTianjx/agent-behavior-engineering/issues/48) | #47 |
| AUD3-F06 | [#49 修正 Runtime Execution Outcome 语义](https://github.com/BryanTianjx/agent-behavior-engineering/issues/49) | 无 |
| AUD3-F07 | [#50 注入可信时钟并校验 Evidence 时间](https://github.com/BryanTianjx/agent-behavior-engineering/issues/50) | #49 |
| AUD3-F08 | [#51 建立可执行 Fuzz Workspace 与 IR Property Tests](https://github.com/BryanTianjx/agent-behavior-engineering/issues/51) | #44、#45 |
| AUD3-F09 | [#52 强制 Mutation Score 与报告](https://github.com/BryanTianjx/agent-behavior-engineering/issues/52) | #44、#45、#47、#48、#49 |
| AUD3-F10 | [#53 SBOM License 检查 fail-closed](https://github.com/BryanTianjx/agent-behavior-engineering/issues/53) | #44 |
| AUD3-F11 | [#54 恢复 Windows 完整 Storage 回归](https://github.com/BryanTianjx/agent-behavior-engineering/issues/54) | #44 |
| AUD3-F12 | [#55 验证 File Store 符号链接竞态防护](https://github.com/BryanTianjx/agent-behavior-engineering/issues/55) | #54 |
| AUD3-F13 | [#56 实现可验证的真实 Runtime Event Collector](https://github.com/BryanTianjx/agent-behavior-engineering/issues/56) | #47、#48、#49 |
| AUD3-F14 | [#57 建立 Runtime Action 与认证 Evidence 的 Provenance 链](https://github.com/BryanTianjx/agent-behavior-engineering/issues/57) | #47、#48、#49、#56 |

> Issue 负责人当前登记为角色责任人，未绑定个人 GitHub 账号。审计基线与 Issue 正文均要求维护者在执行排期时确认具体 assignee。
