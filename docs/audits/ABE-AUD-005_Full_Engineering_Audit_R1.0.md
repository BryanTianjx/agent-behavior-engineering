# ABE-AUD-005 全面工程审计与整改基线 R1.0

| 属性 | 值 |
|---|---|
| 审计编号 | ABE-AUD-005 |
| 版本 | R1.0 |
| 日期 | 2026-12-07 |
| 仓库 | `BryanTianjx/agent-behavior-engineering` |
| 基线 | `main@506146941cf7342706c75caee1da08c8fd1c9550` |
| 上轮基线 | ABE-AUD-004: `4e8f8fae0bd4087176eadca7ba2cc94f5d88d918` |
| 变更跨度 | main 比 AUD-004 基线前进 38 commits |
| 审计状态 | Completed — Findings Open |
| 总体判定 | **NOT READY：主线 Mutation Gate 失败、Storage 读路径未落实句柄级隔离、Evidence 信任判定存在自述字段依赖，且 main 未启用分支保护** |
| 方法 | GitHub 源码与文档静态审阅、GitHub Actions run/job/log 核验、开放 Issues 与 PR 状态复核 |

---

## 1. 执行摘要

本轮以当前 main 的 commit `506146941cf7342706c75caee1da08c8fd1c9550` 为唯一代码事实基线。与 ABE-AUD-004 的 main 基线相比，main 已前进 38 个 commits，上一轮多项 CI 缺陷已修复；本轮不把历史报告中的失败继续当作当前事实。

**审计结论：NOT READY。** 最新 main CI Run #119（run ID `47782630783`）最终结论为 `failure`（08:55:40Z 完成），失败原因是 Mutation Testing job 未能创建输出目录，Mutation Gate 步骤被跳过。主质量 job、Linux / Windows Storage、ADR Consistency、TLA+、Alloy、IR Schema Compatibility、Schema Fixtures、Release Artifacts 和 Deep Quality 均通过。四个 Fuzz target 的 build + 600 秒深度运行最终全部成功。

本轮发现的主要风险并非只在 CI：
- Storage 的文件读取在检查 symlink 后使用 ambient `std::fs::File::open`，没有使用传入的 `Dir` 句柄，也没有实际执行调用注释所称的 Unix `O_NOFOLLOW`。
- Conformance 的强制证据绑定仍比较证据信封自带的 `trust_level`，而不是消费者独立验证后产生的有效信任等级；身份验证路径也没有在报告判定中调用实际 verifier。
- ToolCallCollector 的待处理请求只按 `tool_call_id` 索引，完成 / 失败事件没有校验执行 ID。
- SBOM 检查可在没有 SBOM 时跳过并返回成功；存在 SBOM 时，缺失或不允许的许可证只输出 WARNING。
- main 分支没有保护或 Required Status Checks。
- ABE-ENG-001 R1.1 的主线治理记录仍声明正文未修订、未发布，与此前工作上下文中的 Accepted R1.1 表述不一致。

### 1.1 发现统计

| 优先级 | 数量 | 说明 |
|---|---:|---|
| P0 | 2 | Mutation 深度门禁失败；main 无分支保护 / 必需检查 |
| P1 | 8 | Storage 读路径、Evidence Trust、ToolCall 关联、SBOM、Clock、ADR 状态校验、形式化工具工件完整性、规范版本治理 |
| P2 | 1 | Frontend 依赖审计遗漏 devDependencies |
| 持续能力缺口 | 1 | 真实第三方 Runtime Collector 尚未实现（已在 README 明确标记，按 #56 追踪） |

发现统计为本轮审计管理口径；持续能力缺口不代表代码中完全没有通用 Collector，而是没有真实 Hermes / Codex / Claude Runtime Hook 的端到端证明。

---

## 2. 审计范围与方法

### 2.1 范围

1. 架构治理：README、22 个 Cargo crates、依赖方向、ADR-001 至 ADR-013、ABE-DES-001、规范版本登记。
2. Canonical IR / Model：IR package、MSC / SDL / BPMN Backend、Schema、Validator、Cross-model Validation。
3. Runtime / Contract / Conformance：Runtime Adapter、ExecutionOutcome、Durable Execution、Runtime Event、Collector、Conformance。
4. Evidence / Trust：Evidence Envelope、Payload Integrity、Producer Identity、TrustPolicy、Mandatory Evidence Binding。
5. Storage：项目根隔离、symlink / reparse point、handle-relative 文件操作、原子写入、跨平台测试。
6. Visualization：Bundle Contract、Frontend Parser、只读门禁、Frontend CI、ABE-VIS-001 #60–#73。
7. 工程质量：Rust CI、Fuzz、Mutation、SBOM、Dependency Audit、TLA+ / Alloy、ADR Consistency、Frontend CI。
8. 治理：main branch protection、开放 Issues、PR 记录、ABE-ENG-001 / ABE-VIS-001 版本状态。

### 2.2 方法与限制

- 代码事实基于 GitHub main 源码与当前文件内容；CI 事实基于 Actions run、job steps 和日志。
- 本轮未在本地重新执行 Rust / Frontend 测试，也未执行 Storage 并发竞态攻击实验或密码学渗透测试。
- 静态代码能确认 API 使用方式和检查缺口，但不能代替可复现 exploit。涉及 Storage race 的结论区分“已确认实现缺口”与“尚未完成攻击复现”。
- Run #119 在审计快照时尚未结束，因此不报告整体 run 的最终 conclusion；其 Mutation job 已失败是确定事实。
- 前端最近一次成功 workflow 为 Run `47629481851`；其后 main 前进 61 commits，但比较结果未发现 `frontend/**` 文件变化，因此路径过滤没有触发新 Frontend Run。本轮不能把旧 run 当作当前 commit 的前端重新验证。

---

## 3. 当前架构与治理基线

### 3.1 正向架构观察

- Cargo workspace 仍为 22 个 crates；前端保持独立于 Cargo workspace。
- Canonical IR 是唯一权威行为语义；MSC / SDL / BPMN 作为派生模型视图。
- Domain / IR 层禁止依赖 API、Storage、具体 Backend 和第三方 CLI；机器可读依赖事实由 `abe_core::architecture` 提供，架构测试消费该事实。
- Runtime Contract 与 Reference Runtime 已具备动作、状态、Capability 和执行结果语义。
- Conformance 已有四态、Evidence Payload Integrity 重算入口、事件顺序检查、空事件流检查和元素引用解析。
- Frontend Bundle Parser 拒绝缺失 / 不支持的版本、允许 write-back 的 bundle，以及缺失 `node_id` 的节点；只读检查有独立脚本和测试。
- README 与 ABE-DES-001 明确声明 E6 真实 Runtime Collector 尚未落地，未把 Generic Adapter / 示例误称为 Hermes 或 Codex 的真实 Hook。

这些是架构能力与实现进展的正向观察，不等于 P06 Evidence Trust、P07 Provenance 或 E6 Runtime Integration 已达到完整验收。

### 3.2 规范版本治理差异

main 的事实如下：
- `README.md` 仍将 ABE-ENG-001 R1.0 PDF 列为上位规范。
- `docs/architecture/ABE-ENG-001-R1.1-revision-register.md` 明确写明：这是登记文件，不是 R1.1 正文；R1.1 正文未修订、未发布。
- `docs/specifications/` 当前存在 ABE-ENG-001 R1.0 PDF 和 ABE-VIS-001 R1.0 文档，没有 R1.1 正文。
- 当前可见 GitHub 分支列表只有 `main`，没有可供复核的 Accepted R1.1 分支。

因此，当前 main 不应被描述为已经采用 ABE-ENG-001 R1.1 / ABE-VIS-001 R1.1 正式规范基线。此前工作上下文中有关 Accepted R1.1 的记录，需要与当前主线规范登记、评审文件和规范正文重新对齐。该问题列为 #79。

### 3.3 分支保护

GitHub main branch metadata：
- `protected = false`
- `protection.enabled = false`
- `required_status_checks.enforcement_level = off`
- `required_status_checks.contexts = []`

这意味着仓库虽然运行 CI，但 GitHub 没有强制要求 CI 通过才能进入 main，也没有通过分支保护阻止普通直接推送。CI 失败与“无法合入”是两件不同的事；当前配置没有建立强制闭环。详见 #77。

---

## 4. CI 运行证据

### 4.1 当前 main run #119

- Run：[47782630783](https://github.com/BryanTianjx/agent-behavior-engineering/actions/runs/47782630783)
- Commit：`506146941cf7342706c75caee1da08c8fd1c9550`
- 审计快照：2026-12-07 08:48Z
- Run 状态：`failure`（最终结论；08:55:40Z 完成）
- 已确定的失败：Mutation Testing (Deep)

### 4.2 Job 结果

| Job | 审计快照结果 | 说明 |
|---|---|---|
| Format / Lint / Build / Test | **PASS** | rustfmt、Clippy、Build、Test、Dependency Audit 均完成 |
| Storage Path Safety (Linux) | **PASS** | path-security 与完整 Storage suite 通过 |
| Storage Path Safety (Windows) | **PASS** | path-security 与完整 Storage suite 通过 |
| ADR Consistency Gate | **PASS** | 当前 ADR 行通过；但 checker 对未知中文状态仍有接受缺口 |
| IR Schema Compatibility | **PASS** | 当前 job 成功 |
| Schema Fixtures | **PASS** | 当前 job 成功 |
| TLA+ Model Check | **PASS** | 当前 job 成功 |
| Alloy Model Check | **PASS** | 当前 job 成功 |
| Quality Gate (Deep) | **PASS** | 全量 workspace / all-features 测试成功 |
| Release Artifacts | **PASS** | 工件生成 job 成功；不等于 SBOM License Gate 已验证 |
| License / SBOM Consistency | **PASS（不具备有效 SBOM 验证含义）** | 无本地 SBOM 时直接 skip + exit 0 |
| Mutation Testing (Deep) | **FAIL** | cargo-mutants 无法创建输出目录；Mutation Gate 被跳过 |
| Fuzz Testing × 4 | **PASS** | 四个 target build + 600s deep fuzz 全部成功 |

### 4.3 Mutation 失败证据

Run #119 的 Mutation job：
- cargo-mutants 安装成功，版本为 27.1.0；
- 执行命令：`cargo mutants ... --output target/cargo-mutants`；
- 日志：`Error: create output parent directory "target/cargo-mutants" — No such file or directory`；
- Mutation Testing step exit code 1；
- `Enforce mutation quality gate` 被跳过；
- `target/cargo-mutants/` 不存在，因此没有 Mutation report artifact。

同一问题也出现在前一轮 Run #116。该失败不是 Mutation score 不达标，而是 Mutation 根本没有开始。详见 #52。

### 4.4 Fuzz 证据

- Run #115：[47779172415](https://github.com/BryanTianjx/agent-behavior-engineering/actions/runs/47779172415)：MSC、SDL、BPMN、IR 四个 target 的 build 和 600s deep run 全部成功。
- Run #119：四个 target 的 build + 600s deep run 均成功，四个 job 最终 conclusion 均为 success。

因此 ABE-AUD-003 / ABE-AUD-004 中的 cargo-fuzz 参数不兼容与 target 缺失问题已有实质修复；但 #51 仍需核验 IR property tests、corpus、crash regression 和完整工件留存后才能关闭。

### 4.5 Frontend CI

最近一次 Frontend workflow：[Run 47629481851](https://github.com/BryanTianjx/agent-behavior-engineering/actions/runs/47629481851)，结果 PASS。此后 main 有 61 commits，但变更文件列表未包含 `frontend/**`，所以 path filter 未触发新 Frontend workflow。当前没有本次 main SHA 上重新运行 Frontend CI 的证据。

---

## 5. 发现清单

### AUD5-F01 — P0：main 未启用分支保护和 Required Status Checks

- **分类**：Confirmed repository governance gap
- **证据**：GitHub main branch metadata 显示 `protected=false`、`protection.enabled=false`、Required Status Checks 为空。
- **影响**：普通直接推送和未通过 CI 的变更不受 GitHub 分支策略阻止。CI 运行不等于 CI 被强制执行；Fail-Closed 原则没有被仓库权限策略落实。
- **整改**：建立 main ruleset / branch protection；要求 PR；禁止 force-push / branch deletion；配置 PR 可执行的 Required Checks；为 Frontend path-filtered workflow 设计不会令无关 PR 永久 pending 的必需检查策略；明确 deep-only jobs 的 pre-release enforcement。
- **Issue**：[#77](https://github.com/BryanTianjx/agent-behavior-engineering/issues/77)。

### AUD5-F02 — P0：Mutation Testing 深度门禁在 main 失败

- **分类**：Confirmed CI failure
- **代码位置**：`.github/workflows/ci.yml` 的 Mutation Testing job。
- **证据**：[Run #119](https://github.com/BryanTianjx/agent-behavior-engineering/actions/runs/47782630783)，job `146505034439`；Run #116 同样失败。
- **现象**：cargo-mutants 27.1.0 已安装，但 `target/cargo-mutants` 输出父目录不存在，Mutation 命令直接退出；报告解析步骤被跳过，未生成报告。
- **影响**：当前 main 的深度 Mutation Gate 没有任何 mutation score / surviving mutant 证据。工具安装修复不等于 Mutation Gate 已恢复。
- **整改**：确保输出父目录存在或使用有效的临时输出位置；执行实际 mutation；验证报告 schema、结果数量和 summary 数量一致；缺少 mutant ID、无效 outcomes、报告缺失均 fail-closed。
- **Issue**：[#52](https://github.com/BryanTianjx/agent-behavior-engineering/issues/52)，既有任务，本轮补充新证据。

### AUD5-F03 — P1：Storage 读路径绕过传入的 capability Dir 句柄

- **分类**：Confirmed implementation gap；竞态利用尚未在本轮复现
- **代码位置**：`crates/abe-storage/src/confined.rs`：
  - `read_to_string(project_path, dir, relative_path)`
  - `read(project_path, dir, relative_path)`
  - `open_file_no_follow(project_path, _dir, relative_path)`
- **静态证据**：
  - 读取函数先调用 `refuse_symlink_components(dir, relative_path)`；
  - `open_file_no_follow` 随后通过 `std::fs::read_link(&full_path)` 做独立 ambient path 检查；
  - 最终使用 `std::fs::File::open(&full_path)` 打开；
  - 传入的 `_dir: &Dir` 在实际读取中被忽略；
  - 实际实现没有使用调用注释声称的 Unix `OpenOptions::custom_flags(O_NOFOLLOW)`。
- **影响**：读取操作没有通过已打开的项目目录句柄进行 handle-relative open。检查与打开之间可发生路径组件替换；项目路径也可能在检查后被替换。该实现不具备注释声称的原子 no-follow 语义。
- **整改**：以项目 Dir handle 为唯一访问边界；采用 handle-relative no-follow 打开；Linux 使用适当的 `openat2/openat + O_NOFOLLOW` 语义，Windows 评估 reparse-point / handle-relative 等价机制；覆盖 read、write、rename、remove。
- **负向测试**：在 metadata/read_link 检查与 open 之间并发替换 final file、父目录、项目目录；断言外部路径从未被读取或写入。
- **Issue**：[#55](https://github.com/BryanTianjx/agent-behavior-engineering/issues/55)，既有安全验证任务，本轮补充更具体的实现偏差。

### AUD5-F04 — P1：Conformance 强制证据匹配依赖证据信封自述 trust_level

- **分类**：Confirmed trust-policy integration gap
- **代码位置**：
  - `crates/abe-evidence/src/binding.rs`：`EvidenceRequirementBinding::gap`
  - `crates/abe-conformance/src/report.rs`：mandatory evidence matching 与 Producer Identity 检查
  - `crates/abe-evidence/src/envelope.rs`：`consumer_verified`、`effective_trust_level`、`producer_identity`
- **现象**：
  1. `EvidenceRequirementBinding::gap` 直接比较 `envelope.trust_level`，不比较消费者验证后产生的 `effective_trust_level`。
  2. `ConformanceEngine` 把原始 `evidence` 传给 mandatory requirement matching。
  3. 没有 `producer_identity` 时，报告路径采用兼容性 `continue`，不生成身份验证诊断。
  4. 有身份时，报告路径检查 `consumer_verified`、`identity.authenticated`、`identity.revoked` 和签名是否存在；它没有在该路径中调用真实 signature verifier，也没有完整校验 `signature_valid`、`signature_verified_by`、`signature_verification_method` 与完整 `expires_at`。
  5. `EvidenceEnvelope` 与 `ProducerIdentity` 的这些字段属于可序列化数据，不能仅凭布尔值证明它们来自可信 Consumer。
- **影响**：producer 声明的 `trust_level` 或 `consumer_verified` 不能代替消费者独立验证。强制证据要求可能仅因信封自述字段达到 trust threshold 而被满足。
- **整改**：建立不可由不可信 JSON 直接构造的 ConsumerVerificationReceipt / VerifiedEvidence 类型；在消费入口完成 key resolution、算法、签名覆盖范围、有效期、撤销和 identity 绑定；mandatory requirement 只接受 consumer-derived effective trust。
- **负向测试**：伪造 trust_level、缺失 identity、自述 consumer_verified、伪造签名字符串、签名元数据篡改、过期 / 撤销 / 未知 key、跨 execution 证据混用均不得满足强制证据要求。
- **Issues**：[#47](https://github.com/BryanTianjx/agent-behavior-engineering/issues/47)、[#57](https://github.com/BryanTianjx/agent-behavior-engineering/issues/57)，本轮补充代码定位与信任链证据。

### AUD5-F05 — P1：ToolCall Collector 未校验 execution_id 与请求归属

- **分类**：Confirmed correlation-integrity defect
- **代码位置**：`crates/abe-conformance/src/collector.rs`：
  - `ToolCallCollector.pending: HashMap<StableId, ToolCallState>`
  - `begin_tool_call`
  - `complete_tool_call`
  - `fail_tool_call`
- **现象**：pending map 只以 `tool_call_id` 为 key；Pending state 虽存储 `execution_id`，但 complete / fail 不比较存储值与调用者提供的 execution ID，终态事件使用调用者传入的 execution ID。相同 tool_call_id 还可能覆盖另一个 execution 的 pending entry。
- **影响**：execution B 的完成 / 失败事件可以错误解析 execution A 的 pending ToolCall，造成事件与证据跨执行串联。
- **整改**：使用 `(execution_id, tool_call_id)` 复合键；或建立等价不可歧义的 correlation contract；终态事件使用原请求的 execution ID；定义重复 active ID 行为。
- **Issue**：[#76](https://github.com/BryanTianjx/agent-behavior-engineering/issues/76)。

### AUD5-F06 — P1：SBOM License Gate 在缺失输入时返回 PASS

- **分类**：Confirmed fail-open CI configuration
- **代码位置**：`.github/workflows/ci.yml` 的 License / SBOM Consistency job。
- **证据**：[Run #119](https://github.com/BryanTianjx/agent-behavior-engineering/actions/runs/47782630783)，job `146505034615`。
- **现象**：
  - 当前 job 在 checkout 工作区中查找 `*.cdx.json`；
  - SBOM 由独立 Release Artifacts job 生成，但 License job 未下载该 artifact；
  - 找不到文件时输出 skip 信息并 `exit 0`；
  - 即使找到 SBOM，缺失或不允许的 license expression 也只输出 WARNING，脚本最终仍可 exit 0。
- **影响**：CI 绿色状态不证明当前 commit 的 SBOM 存在、绑定正确或 license metadata 合法。
- **整改**：下载并验证同一 commit 的 SBOM artifact；缺失、格式错误、组件 license 缺失或不允许的表达式默认失败；仅允许有 owner / scope / reason / expiry 的例外。
- **Issue**：[#53](https://github.com/BryanTianjx/agent-behavior-engineering/issues/53)，既有任务，本轮补充实际 PASS-but-skipped 证据。

### AUD5-F07 — P1：Runtime 时间戳和 clock_source 仍不可信

- **分类**：Confirmed implementation gap
- **代码位置**：
  - `crates/abe-conformance/src/trace.rs`：`RuntimeEventCollector::new`
  - `crates/abe-conformance/src/collector.rs`：`ToolCallCollector`
  - `crates/abe-conformance/src/runtime.rs`：`NoopAdapter::health`、`ExecutionReconciler::reconcile`
- **现象**：
  - RuntimeEventCollector 在系统时间不可用时仍回退到 Epoch 字符串；
  - ExecutionReconciler 的 `reconciled_at` 仍固定为 `1970-01-01T00:00:00Z`；
  - NoopAdapter 的 `last_check` 仍使用 Epoch；
  - ToolCallCollector 的 `event_time` / `observed_at` 由调用方传入，但事件被标记为 `clock_source = "system"`，Collector 并未实际产生这些时间。
- **影响**：时间戳来源与字段声明不一致；Epoch 哨兵可能被误读为真实时间。
- **整改**：统一 Clock injection；明确 occurrence / observed / collected / persisted 时间的来源；不可用时用显式 Unknown / ClockUnavailable 表达；不得给调用方传入的时间戳标记为 system clock。
- **Issue**：[#50](https://github.com/BryanTianjx/agent-behavior-engineering/issues/50)。

### AUD5-F08 — P1：ADR lifecycle checker 接受任意中文状态文本

- **分类**：Confirmed validation weakness
- **代码位置**：`scripts/check_adr_consistency.py` 的状态合法性判定。
- **现象**：当前逻辑以 `bool(pure_status) or _has_cjk` 判定状态合法。任何包含 CJK 字符的未知状态字符串都可能通过合法性检查；例如任意未登记中文状态不会因不属于八种生命周期状态而失败。
- **CI 证据**：Run #119 ADR Consistency Gate PASS，但这只证明当前 ADR 行通过，不能证明未知中文状态被拒绝。
- **整改**：只允许明确列出的英文 canonical lifecycle enum；如需兼容历史中文状态，应建立显式映射表；未识别值必须 fail。
- **负向测试**：`未知状态`、拼写错误、混合状态和未知英文状态均必须失败。
- **Issue**：[#46](https://github.com/BryanTianjx/agent-behavior-engineering/issues/46)。

### AUD5-F09 — P1：TLA+ / Alloy 工具 JAR 下载缺少摘要校验

- **分类**：Confirmed supply-chain integrity gap
- **代码位置**：`.github/workflows/ci.yml` 的 TLC / Alloy 下载步骤。
- **现象**：workflow 从版本化 GitHub Release URL 下载 TLA+ `tla2tools.jar` 1.7.4 与 Alloy Analyzer 6.2.0 JAR；下载后仅记录文件字节数，没有在执行前验证仓库固定的 SHA-256 或 release signature。
- **影响**：模型检查结果依赖下载工件，但当前 CI 没有把执行工件的字节身份绑定到审查过的版本。
- **整改**：将每个工件的摘要纳入审查过的配置；下载后先验证；摘要缺失 / 格式错误 / 不匹配必须在 Java 执行前失败；上传证据包含版本和 digest。
- **Issue**：[#78](https://github.com/BryanTianjx/agent-behavior-engineering/issues/78)。

### AUD5-F10 — P1：ABE-ENG-001 R1.1 规范状态在主线不可复核

- **分类**：Confirmed governance provenance mismatch
- **证据**：
  - README 仍列 ABE-ENG-001 R1.0；
  - R1.1 revision register 声明 R1.1 正文未修订、未发布；
  - main 中无 R1.1 normative body 和 ABE-VIS-001 R1.1 accepted review artifact；
  - 当前可见分支只有 main。
- **影响**：主线的规范状态与此前审计/工作上下文中“R1.1 Accepted”表述不一致，无法从 main 重现完整签署证据与规范正文。
- **整改**：统一 README、revision register、review record 和规范正文的权威状态。若 R1.1 已 Accepted，应恢复持久可审查的签署记录和修订正文；若尚未发布，则校正引用，不得将登记或评审工作分支描述为主线现行规范。
- **Issue**：[#79](https://github.com/BryanTianjx/agent-behavior-engineering/issues/79)。

### AUD5-F11 — P1：真实 Runtime Integration 仍未完成

- **分类**：Known capability gap / not a hidden implementation claim
- **证据**：README 明确写明 E6 进行中，`integrations/*` 目前只有接入契约与样例，没有真实采集器 / 适配器；`enforced_features` 为空。
- **补充观察**：`ToolCallCollector` 是可被调用的通用关联 helper，不会自行拦截 Hermes / Codex ToolCall。integrations/hermes、integrations/codex 仍是 README、capability declaration、示例 events/evidence 和 payload。
- **影响**：Reference Runtime / Generic Adapter 测试不能证明第三方 Runtime 的真实 Hook、工具派发前拦截、事件采集或来源真实性。
- **整改**：优先选一个真实 Runtime，完成可复现 Hook / Collector、版本矩阵、原始事件 fixture、ToolCall correlation、能力声明和 Consumer verification；未实现的能力继续标记 unsupported / unverified。
- **Issue**：[#56](https://github.com/BryanTianjx/agent-behavior-engineering/issues/56)；端到端链路见 #57。

### AUD5-F12 — P2：Frontend Dependency Audit 排除了开发 / 构建依赖

- **分类**：Confirmed audit-scope gap
- **代码位置**：`.github/workflows/frontend.yml`：`npm audit --omit=dev`。
- **现象**：TypeScript、Vite、Vitest、React plugin 等位于 `devDependencies`，当前审计命令明确排除它们。它们仍会在 CI build / test 环境执行。
- **影响**：构建工具链依赖的漏洞不在当前 Frontend Dependency Audit 范围内。
- **整改**：审计完整依赖树，或建立有明确风险理由的分层审计与例外流程；锁文件缺失、例外过期必须失败。
- **Issue**：[#80](https://github.com/BryanTianjx/agent-behavior-engineering/issues/80)。

---

## 6. ABE-AUD-004 与既有整改 Issue 复核

| Issue | 当前基线观察 | 处置 |
|---|---|---|
| #45 Quality fail-closed | SBOM Gate 可无输入 PASS；Mutation 失败会使 job 失败，但 Gate 本身未执行 | 保留并补充 #52 / #53 证据 |
| #46 ADR lifecycle | 当前 ADR Gate PASS，但未知 CJK 状态可通过 | 保留 |
| #47 Signature / key expiry | Conformance 报告路径没有真实 verifier 调用，字段检查不完整 | 保留 |
| #48 Verified trust anchor | 无 anchor 已拒绝；raw digest 的可信来源仍由调用者保证 | 部分修复，保留 |
| #49 Runtime outcome | Outcome enum 已区分 NotStarted / Started / Succeeded / FailedNoEffect / Indeterminate；仍需故障注入和恢复负向测试 | 部分修复，保留 |
| #50 Clock | Epoch fallback、Reconciler Epoch、NoopAdapter Epoch、ToolCall clock_source 误标仍存在 | 保留 |
| #51 Fuzz | Run #115 四个 target deep fuzz 全部通过；Run #119 build 全通过、deep run 进行中 | 部分修复，待 corpus/property evidence |
| #52 Mutation | cargo-mutants 安装修复，但输出目录错误导致未执行 | 保留 |
| #53 SBOM | job PASS 实际可能 skip；warning 不失败 | 保留 |
| #54 Windows Storage | Run #119 Linux / Windows 完整 Storage suite 均通过 | 正向证据已具备；仍需负向映射碰撞和独立 review |
| #55 Symlink race | 读取实现未使用 Dir handle，且无实际 O_NOFOLLOW | 保留并提升实现缺口具体性 |
| #56 Runtime Collector | README 仍声明没有真实 Runtime Hook / Collector | 保留 |
| #57 Provenance | 强制证据匹配仍使用自述 trust_level，缺少真实 Consumer verification | 保留 |
| #74 Rust format | Run #119 主质量 job 通过，原格式回归已修复 | 代码修复；负向格式回归测试与正式关闭证据待补 |
| #75 AUD-004 coordination | AUD-004 的 run #105 / commit 已过时 | 由本报告更新审计快照；保留历史记录 |

### 6.1 ABE-VIS-001 #60–#73

本轮没有重复创建 Visualization Issues。#60–#73 继续作为独立 Visualization Backlog。前端 Bundle Parser 的版本、read-only 和 node_id 约束有实现与测试；更深的 Bundle / TraceIndex 完整性、Runtime Explorer、Assurance Explorer、跨域追溯和性能基准仍按原 Issue 依赖推进。

---

## 7. 整改优先级与执行顺序

### Phase 0 — P0：恢复可强制的主线门禁

1. #52：修复 Mutation 输出路径，使 mutation 实际执行、报告生成和 Gate 解析完成。
2. #77：启用 main ruleset / Required Status Checks，阻止直接绕过 CI 的变更。
3. #53：SBOM Gate 不得因缺失输入返回 PASS。

### Phase 1 — P1：修复信任与安全边界

1. #55：将 Storage read 路径改为 handle-relative no-follow。
2. #47 / #57：Consumer Verification、Effective Trust、Mandatory Evidence Binding 统一使用可信验证结果。
3. #76：ToolCall correlation 必须绑定 execution_id。
4. #50：Clock injection、时间戳来源和 ClockUnavailable 语义统一。
5. #78：形式化工具 JAR 摘要校验。

### Phase 2 — P1：恢复治理与可审计性

1. #46：ADR lifecycle 状态 allowlist 与负向测试。
2. #79：统一 ENG-001 R1.1 规范版本与 Accepted 状态证据。
3. #56：真实 Runtime Hook / Collector 首个可验收集成。
4. #51：补齐 IR property / crash corpus / regression evidence。
5. #54：补齐 Windows / Linux logical identity 碰撞负向测试后再关闭。

### Phase 3 — P2 / 后续能力

1. #80：Frontend 全依赖树审计。
2. #60–#73：按 Visualization Backlog 的依赖关系继续实现。
3. 建立跨域 Assurance Provenance 的独立 Consumer Verification 报告。

---

## 8. 全局验收门禁

所有 ABE-AUD-005 整改 Issue 关闭前，必须提供：

- [ ] 明确的代码基线 commit SHA。
- [ ] 具体代码文件 / 函数 / 测试定位。
- [ ] 正向测试与针对失败路径的负向测试。
- [ ] 相关 CI job 实际执行，不能将 skipped / not run / warning-only 作为 PASS。
- [ ] 跨平台问题提供 Linux / Windows 证据及跳过项说明。
- [ ] Trust / Provenance 问题必须有真实 Consumer 验证链和 tamper / replay / forged identity 负向测试。
- [ ] Security 问题提供 API 语义审查与可复现攻击测试；未复现不得宣称漏洞已被利用。
- [ ] 文档、ADR、README、revision register 与实现状态一致。
- [ ] 非实现者独立审查。
- [ ] 未经明确授权不得自动 merge、release 或关闭不满足证据条件的 Issue。

---

## 9. GitHub Issue 映射

### 9.1 本轮新增 Issues

| Issue | 发现 | 优先级 |
|---|---|---|
| [#76](https://github.com/BryanTianjx/agent-behavior-engineering/issues/76) | ToolCall execution-scoped correlation | P1 |
| [#77](https://github.com/BryanTianjx/agent-behavior-engineering/issues/77) | main branch protection / Required Checks | P0 |
| [#78](https://github.com/BryanTianjx/agent-behavior-engineering/issues/78) | Formal tool JAR digest verification | P1 |
| [#79](https://github.com/BryanTianjx/agent-behavior-engineering/issues/79) | ENG-001 R1.1 governance status reconciliation | P1 |
| [#80](https://github.com/BryanTianjx/agent-behavior-engineering/issues/80) | Frontend dev dependency audit | P2 |

### 9.2 本轮补充证据的既有 Issues

- #45：Fail-Closed Gate 与 SBOM / Mutation 结果。
- #46：ADR 状态解析仍接受任意 CJK 状态。
- #47：Consumer signature verification / key expiry 缺口。
- #48：trust anchor 已拒绝缺失情形，但 anchor 来源仍未类型化。
- #49：ExecutionOutcome 类型进展及剩余故障注入要求。
- #50：Epoch / clock source 问题。
- #51：四个 fuzz target 的实际执行证据。
- #52：Mutation 输出目录失败。
- #53：SBOM Gate skip + warning-only。
- #54：Windows / Linux Storage suite 通过证据。
- #55：Storage read path 实际绕过 Dir handle。
- #56：真实 Runtime Hook 未实现及 Collector 边界。
- #57：Effective Trust / Consumer Verification 未形成闭环。
- #74：格式回归已在当前主质量 job 修复，负向测试仍待补。
- #75：AUD-004 coordination 快照已过期，由 AUD-005 更新。

---

## 10. 产物与治理状态

- 审计报告：`docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md`
- 审计索引：`docs/audits/README.md`
- 报告分支：`audit-abe-aud-005-r1`
- 基线：`main@506146941cf7342706c75caee1da08c8fd1c9550`
- 当前 CI：Run #119 最终 conclusion 为 failure；四个 Fuzz target 成功，Mutation job 失败。
- 新增 Issues：#76–#80。
- 已向 #45–#57 中相关 Issue 及 #74、#75 补充本轮复核证据。
- main 未修改；未创建 PR；未 merge；未 release；未自动关闭任何 Issue。
- 本轮未在本地执行全量测试、Storage exploit 或密码学渗透测试。

**最终判定：NOT READY。** 优先修复 Mutation Gate 与 main branch governance；同时把 Storage 文件读取、Evidence Trust 和 ToolCall correlation 视为核心安全 / 可信保证整改，而不是普通质量债务。
