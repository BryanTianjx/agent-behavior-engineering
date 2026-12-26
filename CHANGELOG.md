# 变更日志

本文件记录 ABE 面向使用者和贡献者的重要变更，采用 [Keep a Changelog](https://keepachangelog.com/) 的组织方式，
版本号遵循 [语义化版本](https://semver.org/lang/zh-CN/)。

## 记录规则

- 所有尚未随正式版本发布的变更记录在 [Unreleased] 下。
- 优先使用 Added、Changed、Fixed、Security、Deprecated、Removed 分类；复杂工程整改可保留主题小节，但必须说明可观察结果与证据。
- 记录已完成且可追溯的变更，不把计划、未执行检查或仅声明的能力写成已完成。
- 对测试、形式化验证、Fuzz、Mutation、SBOM 和 Runtime 集成，区分已执行、跳过、未运行和结果未知。
- 发布时将对应内容归档到版本与日期标题下；不得覆盖或重写已发布版本的历史记录。
- 本文件不是实时发布就绪声明；当前能力成熟度和未关闭风险以 README.md 与 docs/audits/README.md 为准。

## [Unreleased]

### Added — ABE 保障整改与闭环阶段：真实 Hermes Runtime 端到端接入

> 阶段：ABE Assurance Remediation & Closure Phase
> 关联任务：ABE-TD-001 / TD-002 / TD-004（Issue #113 的技术部分）
> 关联 Issue：#113

- **Hermes Runtime 适配器** —— 新增 `crates/abe-cli/src/runtime_hermes.rs`：解析真实
  `hermes chat --format stream-json` 事件流，映射为 ABE `RuntimeEvent` 与 `EvidenceEnvelope`，
  并经既有 `ToolCallCollector` 绑定 producer `rt:hermes`（不代签外部事件、不编造 IR 引用）。
  新增采集工具 `crates/abe-cli/src/bin/abe-hermes-capture.rs`：驱动真实进程，
  失败 / 超时 / 截断 / 空捕获均非零退出。
- **真实 Runtime E2E** —— 新增 `crates/abe-cli/tests/hermes_real_runtime.rs`（5 个用例）与真实会话夹具
  `fixtures/runtime/hermes/stream-2026-12-26-001.jsonl`（2 次真实 shell 工具调用，
  sha256 `074a8e4d…c5`）。**live 路径实测通过**：`ABE_HERMES_LIVE=1` 下对真实 `hermes` 进程
  执行 17.05s，真实 `session_id` / `tool_call_id`，provenance 链 `Verified`，
  消费端重算摘要 `VERIFIED`。live 用例受环境变量门控（CI runner 无该运行时与其凭据），
  CI 跑录制夹具路径；**跳过的 live 运行不计为通过**。
- **整改基线** —— 新增 `docs/assurance/`（整改执行基线 R1.1、状态跟踪表 R1.2、六个工作包证据区、
  闭环报告骨架、REV-019 结构化发现表）。登记表升至 R1.26：**无行状态变更**，
  §5 全表口径 62 条与分布 5 / 51 / 0 / 6 不变。

### Fixed — CI 与 Windows 门禁

- **格式门禁** —— `crates/abe-conformance/src/test_support.rs:52` 不符合 rustfmt 规范，导致
  `scripts/tests` 的 `test_repository_current_tree_is_formatted` 失败，CI 的 `gate-self-tests`
  作业为红。`cargo fmt --all` 修复后 **85 项全绿**（字节等价，不改行为语义）。
- **Windows clippy 作业回归** —— T3 存储收敛（`3b4b1b0`）引入两处平台专属告警：
  `crates/abe-storage/src/sqlite_index.rs:77` / `:87` 未使用变量（句柄相对打开仅 Linux 可用，
  但变量在所有平台计算）、`crates/abe-storage/tests/confinement_boundaries.rs:35` / `:39` 死代码
  （挂载命名空间常量仅 Linux 测试使用），使 `windows-clippy` 作业 **exit 101**。
  已修复为**仅静默告警**（`#[cfg_attr(not(target_os = "linux"), allow(unused_variables))]` +
  常量 cfg 化），运行时行为逐平台不变；原生 Windows
  `cargo clippy --workspace --all-targets --locked -- -D warnings` 现为 **exit 0**。

### Known limitations（本轮**未**完成，不得按已完成引用）

- **适配器的架构落点未裁定** —— ABE-ENG-001 §5 冻结 22 个 crate，且其中没有第三方 Runtime
  适配器实现的槽位。适配器因此落在 `abe-cli`（L7），**未改动**任何冻结常量；
  提升为独立 L4 crate 需 **ADR + ABE-ENG-001 R1.1 修订**，属维护者裁定。
- **签名归属** —— 证据由**适配器**的密钥签名，证明「适配器观察到了该载荷」，
  **不证明** Hermes 自身身份；Codex 适配器仍因 `codex login status ⇒ Not logged in` 被认证阻塞
  （登录属用户专属步骤）。
- **符合性结论** —— Hermes 无契约状态机、事件不带 IR 引用，故 `behavior_element_refs` 为空，
  符合性报告**不是** `CONFORMANT`（尽管 provenance 链闭合为 `Verified`）。
- **独立复核** —— `ABE-REV-020` 已发起，**裁定未返回**；本轮**未**申请任何登记表行升级
  （按登记表 §7 规则 1 / 6）。

### Added — ABE-REV-019 独立复核报告与治理闭环记录

> 复核基线：`52dc1c4`（冻结快照）；集成后基线：`3b4b1b0`（T1–T4 合并后）
> 关联 Issue：#111、#112、#113、#114、#115、#116

- **独立复核报告 R1.0** —— 新增 `docs/reviews/ABE-REV-019-INDEPENDENT-REVIEW_R1.0.md`，
  对 Issue #111–#116 逐项给出四类判定（`CONFIRMED` / `NOT REPRODUCED` / `DESIGN GAP` /
  `INSUFFICIENT EVIDENCE`）：#111 `CONFIRMED`；#112（Evidence Trust，P0）、#114（Durable Execution，P0）、
  #115（Storage TOCTOU，P1）、#116（Release Gates，P1）判 `DESIGN GAP`，分别由 T1/T2/T3/T4 整改落地但
  **尚未取得独立复核**；#113（真实 Runtime E2E，P0）判 `INSUFFICIENT EVIDENCE`——真实第三方 Agent Runtime
  的端到端证据仍缺失（Codex 适配器因 `codex login status ⇒ Not logged in` 被认证阻塞，登录属用户专属步骤），
  是本轮唯一未关闭的 P0。整体结论**维持 NOT READY FOR PRODUCTION / Engineering Preview**。
- **复核方法学** —— 冻结基线先行、结论不回改漂移；证据边界显式登记（真实 Runtime E2E、Windows 原生复跑、
  GitHub Actions `runner_id > 0` / `steps > 0` 三类证据本轮**未取得**，依赖它们的结论一律标
  `INSUFFICIENT EVIDENCE`，不以「本地绿」替代「远端真跑过」）。
- **登记表 R1.25** —— `docs/architecture/assurance-gaps.md` 新增 R1.25 变更行登记本次复核；
  本轮**无行状态变更**（按 §7 规则 1/6，T1–T4 条目最高只能写「待重新验证」，不得自行升 `VERIFIED`），
  §5 全表口径 62 条与归属分布 5 / 51 / 0 / 6 均不变；顺带修正 R1.24 遗留的版本号内部不一致
  （文档首行标题此前仍写 `R1.23`、§5 标注 `（R1.23）`，而 §8 变更记录最新行已是 `R1.24`），并把表头基线
  从 `4e50264` 更新到 `3b4b1b0`。
- **R2.0 执行记录** —— `docs/roadmaps/ABE-ROADMAP-002_Engineering-Assurance-Closure_R1.0.md` §9 新增
  「R2.0 Execution Record — REV-019 Independent Review」，记录 T1–T4 的合并顺序（按 T4 → T3 → T2 → T1
  避免依赖倒置）、四道门禁的当前裁定（Gate A 成立；B / C / D 未达）、#113 作为唯一 open P0 的原因，
  以及三条显式登记的已知限制（Windows 侧负向本机不可实跑、SQLite 无 `/proc/self/fd`、CI 远端执行证据缺口）。
- **复核记录集登记** —— `docs/reviews/README.md` 清单新增 REV-019 行，写明复核对象
  （`52dc1c4` / `3b4b1b0`）、结论与四条范围限制。


### Changed — Repository documentation

- 标准化根目录 README、贡献指南与安全策略之间的职责边界和交叉引用。
- 明确 ABE 的 Runtime-independent 定位、Canonical IR 权威性、Evidence Trust 和第三方 Runtime 集成验收边界。
- 修正形式化验证与 Runtime 集成限制的表述，使其与当前工程审计区分一致。

### Runtime 事件 Producer 来源绑定（ABE-008 / AUD3-F14）

> 整改基线：`docs/audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md` §12 ABE-008
> （Runtime Adapter 事件完整性/来源可信性不足，P1），关联 `ABE-AUD-003` §AUD3-F14
> （Runtime 执行与 Evidence Provenance 闭环）。

- **此前 provenance 链在生产路径上闭不上**：`RuntimeEvent.producer` 字段自 AUD3-F14 引入，
  链判定要求 `tool_call`(3) / `runtime_event`(4) 两个节点绑定来源；但真正写事件的
  `ToolCallCollector` 与 `ReferenceRuntime` 一律硬编码 `producer: None`，
  于是「已验证」只能由测试手工构造的 `RuntimeEvent` 达成——真实执行路径产出的事件永远无法闭合链路。
- **现两者各持可选 `producer`**（`with_producer` / `set_producer`），并**只对自己发起的事件**
  打来源标记：从外部源 drain 进来的事件保留其自带 producer，collector 不代他人背书；
  未绑定时保持 `None`（诚实的「未断言」态），消费端不得据此视为已验证。
- **端到端闭环改由生产路径证明**：`crates/abe-conformance/tests/producer_binding.rs`
  用 collector 实际发出的事件闭合 `ProvenanceChain::from_execution` → `Verified`，
  并断言 `ConformanceReport.provenance_verdict` 同步为 `Verified`。

**门禁实测**（本地，Linux）：`cargo test -p abe-conformance` 233 passed / 0 failed（新文件 5 项）；
`cargo clippy --workspace --all-targets --locked -- -D warnings` 干净；`cargo fmt --all --check` 干净；
`cargo test --workspace --locked` 853 passed / 0 failed；`scripts/check_assurance_register.py` PASS（62 行）；
`python3 -m unittest discover -s scripts/tests` 81 项全绿；`scripts/check_doc_consistency.py` PASS。
变异实测（证明断言绑定防御）：①collector 停止打 producer → 端到端用例失败
（`left: None / right: Some("rt:adapter")`）；②collector 改写 drain 进来的外来 producer → 外来 producer 用例失败
（`left: Some("rt:adapter") / right: Some("rt:other")`）；两组变异各只打掉对应那一条，其余 4 项仍过。
（以上于 2026-12-24 在 `tools/scripts/abe-gate.sh` 独占 target dir 下复跑确认，变异后源码按字节还原。）

### 审计缺口登记表计数修正与门禁补强（登记表 R1.22）

- **修正一处登记计数缺陷**：`docs/architecture/assurance-gaps.md` §5「全表当前口径」的归属分布
  原写「已闭环 4 / 待重新验证 50 / 待整改 2 / 外部能力阻塞 6」，与主表实际行不符
  （实为 4 / 51 / 1 / 6：全表仅 ABE-008 一行 `待整改`，`待重新验证` 少计 1）。
  随 ABE-008 关闭后为 4 / 52 / 0 / 6（合计 62 不变）。
  **缺陷起讫已定位**：偏离始于 `6b56b93`（把 AUD3-F14 的归属写成词表外的「待独立复核」，
  该词不在 §2.1 词表内、也不在门禁的已知词表内，故计数与实际行开始脱节），
  `4abbceb` 修回词表内词后未同步重算；写下「4 / 50 / 2 / 6」的是 `1788c00`
  （AUD3-F14 升 `VERIFIED` 那一轮，正确地把 1 条从「待重新验证」移到「已闭环」，
  却把先前那处「待整改」多计一并沿用）。R1.20 自己的口径（2 / 52 / 2 / 6）与实际行一致。
  历史原值保留在 §8 变更记录中，不回改。
- **该缺陷此前无门禁可查**：`scripts/check_assurance_register.py` 的规则 6 只校验全表**总数**、
  规则 4 只校验 AUD-005 **子表**，全表归属**分布**这一格完全无检查。
  现新增规则 7：校验「全表当前口径」的归属分布与主表实际行**逐归属**一致，
  并补 3 项负向用例（分布数字错 / 漏归属项 / 整段分布缺失）。

### ABE-008 独立复核通过并升格（登记表 R1.23）

- **独立复核结论 PASS**：复核方 `verifier`（未参与 `63a3426` 的实现）出具
  `docs/reviews/ABE-REV-017-ABE-008-PRODUCER-BINDING-INDEPENDENT-REVIEW_R1.0.md`
  （已登记进 `docs/reviews/README.md` 清单）：**P0/P1/P2 = 0，P3 = 4**（均为文档/API 层面观察项，无代码缺陷）。
- **复核方独立复现了实现方的全部数字**（853/0、233/0、5/0、62 rows、81 OK），并**另做了**实现方未做的
  两组变异（runtime 侧停止打标、provenance 判定守卫被删）与 **4 类门禁篡改**实验
  （分布数字错 / 漏归属项 / 整段缺失 / 改行不同步分布，退出码均为 1；未篡改副本为 0）——
  断言非空转与门禁 fail-closed 双向坐实。
- **ABE-008 升 `VERIFIED`/`已闭环`**：复核产物路径与被复核 sha 已写入登记表「证据锚点」列
  （§7 规则 1 / 规则 6）；§5 全表分布同步为 **5 / 51 / 0 / 6**（合计 62 不变）。
- **范围限制随行登记**：本条闭环仅覆盖「本仓内两条 runtime 写路径的 producer 绑定」——
  Windows 行为未验证、真实第三方 Runtime 采集未验证（仍属 AUD3-F13 / AUD5-F11 外部能力阻塞）；
  producer 为发起方**自述**，本条证明「来源已被绑定/断言」而非「来源已被独立核验」。

### Windows clippy 门接入 CI（登记表 R1.24）

- **此前 CI 只在 Ubuntu 侧跑 clippy**：`quality` job 的 `runs-on: ubuntu-latest` 意味着
  `cfg(windows)` 代码路径从未被 lint 过，`cfg(unix)` 排除后残留的 import 也无人察觉——
  这正是 R1.21 记下的「Windows clippy 门未接入 CI」能存活两轮的原因。
- **新增 `windows-clippy` job**：`cargo clippy --workspace --all-targets --locked -- -D warnings`
  （Windows runner，固定 toolchain 1.98.1），并把该 job 名加入 workflow YAML 门禁的
  `--require-job` 清单——否则 job 被删或改名不会被任何门禁发现。
- **接入前先跑原生 Windows clippy，逐个修掉真实报出的诊断**（不凭推测）：
  `abe-formal-alloy` 6 处、`abe-formal-tla` 2 处、`abe-storage` 1 处 `clippy::unnecessary_unwrap`
  （`is_ok()` + `unwrap_err()` 改为等价 `match`）；前两类按「仅 `cfg(unix)` 用例可达」加 `#[cfg(unix)]`。
  修完前 5 处后才暴露第 6 处（`abe_ir::CanonicalIrPackage`）——这正是必须以真实输出为准的原因。
- **实测**：原生 Windows（cargo 1.98.1）`cargo clippy --workspace --all-targets --locked -- -D warnings`
  → 退出码 0、0 诊断（修前为 101）；Linux 侧 fmt / clippy / `cargo test --workspace --locked` 全绿。
- **范围限制**：本轮只接 lint 门，Windows 测试套件仍由既有 `path-safety` job 承担；
  「Windows clippy 干净」指诊断数为 0，**不等于** Windows 全量行为已复核。

### 形式化工具作业真实执行模型检查（Issue #45 / #78）

> 整改基线：ABE-AUD-005 R1.0 §AUD5-F09（TLA+ / Alloy 工具 JAR 缺少摘要校验）与
> ABE-AUD-003 R1.0 §AUD3-F02（Fuzz / Mutation / Deep Quality 失败被吞）。

- **`TLA+ Model Check (TLC)` 与 `Alloy Model Check (Analyzer)` 此前是**空绿灯**：
  作业导出的是 `TLA_JAR` / `ALLOY_JAR`，而集成测试读的是 `ABE_TLA_JAR` / `ABE_ALLOY_JAR`，
  于是测试走 **skip 分支**直接返回——JAR 的 SHA-256 摘要被校验了，模型检查却从未真正执行。
  现改为导出 `ABE_TLA_JAR` / `ABE_ALLOY_JAR`，与测试读取的变量名一致。
- **skip 不再可能被读成 PASS**：两个作业在跑测试前显式断言 JAR 变量已设置且文件存在，
  否则以 `::error::` 直接失败，而不是让测试静默跳过。
  这正是本仓库「不得把 skipped / not run 记作 PASS」的治理要求。

**门禁实测**（本地）：`python3 scripts/check_workflow_yaml.py .github/workflows/ci.yml` 通过（13 个作业）；
上述 shell 守卫逻辑已单独验证（变量未设置时守卫如期触发）。
真实 TLC / Alloy 执行需要 Java 与固定摘要的 JAR，需在 CI 额度恢复后由一次真实 run 证明。

### CI 门禁 fail-closed 收口（Issue #44 / #46 / #52 / #53）

> 整改基线：ABE-AUD-003 R1.0 §AUD3-F01 / F09 / F10，ABE-AUD-002 F10。
> 授权依据：仓库维护者 BryanTianjx 授权关闭。

- **Workflow YAML 结构门禁**（新增 `scripts/check_workflow_yaml.py`）：workflow 无法解析时 GitHub 只会得到**零个作业**，
  run 仍然“成功”——一个不校验任何内容的绿灯。现在用真实 YAML 解析器校验
  `ci.yml` 与 `frontend.yml`，并断言 13 个必需作业存在（Issue #44）。
  负向 fixture 三件套：`scripts/tests/fixtures/invalid_root_pipe.yml`（孤立根级 `|`）、
  `invalid_indentation.yml`、`valid_workflow.yml`。
- **SBOM license 门禁 fail-closed**（新增 `scripts/check_sbom_licenses.py`）：此前 license 作业在 checkout 里找不到
  `*.cdx.json` 就打印“skipping”并 `exit 0`，缺 license 只打印 WARNING。现在作业内自行生成 SBOM 并绑定当前 commit，
  缺 license、不在允许清单、缺 SBOM、过期或不完整的豁免**全部失败**（Issue #53）。
  新增 `config/sbom-license-allowlist.json`（允许清单 v1.0.0）与 `config/sbom-license-exceptions.json`（豁免登记册，初始为空）。
- **Mutation 门禁对 v27 报告 fail-closed**（`scripts/mutation_gate.py`）：解析 `outcomes.json` 时，畸形条目、
  未知状态与顶层计数不一致**不再被静默跳过**，而是直接失败（Issue #52）；
  豁免登记册条目缺少 owner / justification / expiry 或已过期时**使门禁失败**（此前只打印 WARN）。
- **ADR 状态表 `Tested` 分支路径解析修正**（`scripts/check_adr_consistency.py`）：`Tested` 行的测试路径此前相对**模块级**
  `REPO_ROOT` 解析，而不是注入的 `ABE_REPO_ROOT`，导致负向测试无法真正拒绝不存在的测试路径；
  现已与 `Implemented` 分支一致（Issue #46）。
- **门禁自测进入 CI**（新增 `gate-self-tests` 作业）：`scripts/tests/test_mutation_gate.py` 与
  `scripts/tests/test_frontend_audit_exceptions.py` 此前在 CI 中**从未被执行**，属于死代码。
- **门禁状态区分**：fuzz 作业新增“Report fuzz gate scope”步骤，在未执行 fuzz 门禁的事件上显式输出
  **NOT RUN**，不再让绿色作业被读成“fuzz 已通过”（Issue #45）。

**门禁实测**（本地，独占 `CARGO_TARGET_DIR`）：`cargo fmt --all --check` 通过；`cargo clippy --workspace --all-targets -- -D warnings` 通过；
`cargo test --workspace --locked` **783 passed / 0 failed**；`python3 scripts/check_adr_consistency.py` 通过（15 个 ADR 文件）；
`python3 scripts/check_doc_consistency.py` 通过；`scripts/test_adr_consistency_negative.py` **14 项全部通过**（新增 2 项）；
`scripts/tests/test_mutation_gate.py` **25 passed / 0 failed**（新增 9 项）；`scripts/tests/test_check_sbom_licenses.py` **15 passed / 0 failed**（新增）；
`scripts/tests/test_check_workflow_yaml.py` **7 passed / 0 failed**（新增）；`scripts/tests/test_frontend_audit_exceptions.py` **7 passed / 0 failed**。

### 可视化工作台 VIS-R11-001…005 整改收口（Issue #60–#64，ABE-VIS-001 R1.1）

> 整改基线：ABE-VIS-001 R1.0 / R1.1 §14 与 §3.2；Issue 为 ABE-VIS-001 R1.1 工程任务
> `VIS-R11-001`…`VIS-R11-005` 的追踪条目，非新增架构决策。
> 授权边界：只读工作台、Bundle v0.1 不升级、不写回 IR（ABE-ADR-012 决策 3 / 9）。

- **视图映射表落到前端唯一注册表**（`src/types.ts` `VIEW_KIND_REGISTRY`）：ViewKind、
  用户显示名、视图类别、artifact 形态四列齐全，与 Rust 侧 `ViewKind` 七个变体一一对应；
  `viewKindInfo()` 对未知 ViewKind 抛错（fail-closed），不静默映射为 MSC / SDL 原生视图。
  映射表与契约边界已写入 `frontend/visualization-workspace/README.md` §2.1。
- **Bundle 契约校验补齐 fail-closed 分支**（`src/bundle.ts`）：
  - **未知 Runtime artifact kind 被拒绝**（Issue #63）：此前任意 kind 的 artifact 都会被读取 `payload.events`；
    现在只接受 `runtime_trace` 与 `assurance`，其余 kind 直接拒绝加载，不猜测语义。
    `src/components/RuntimeExplorer.tsx` 同步只在 `runtime_trace` 上取事件列表。
  - **Projection Coverage 非法比值不再显示为有效百分比**（Issue #62）：分子大于分母、
    负数与非有限值一律返回 `null`；分母为 0 仍显式显示 N/A，不伪造 0%。
- **语义损失展示不再伪造映射类别**（Issue #61）：删除每条损失下方硬编码的
  「IR element mapping」标签——上游权威形态是后端描述符的损失文本本身
  （ABE-ENG-001 §8.2），工作台不补造数据里没有的映射规则或引用。
- **长文本语义损失真正可展开**（Issue #61）：补齐 `.loss__text` / `.loss__text--expanded` /
  `.loss__toggle` 样式；此前展开按钮只改自身文案，截断文本无法真正展开，原始信息实际不可读。
- **组件渲染测试补齐**（Issue #60 / #61 / #62 / #64）：新增
  `src/components/GraphView.render.test.tsx`（11 项）与 `src/components/TraceExplorer.test.tsx`（3 项），覆盖视图切换器、
  原生 / 派生标注、零分母 N/A、语义损失 0 / 多条 / 长文本、以及跨视图追溯
  （同一 IR element 在两个视图中被引用）。
- **门禁实测**（独占 `CARGO_TARGET_DIR`，`main@2e2d9fa`）：`npm run typecheck` 通过；
  `npm run test` **78 passed / 0 failed**（基线 56，新增 22）；`npm run check:read-only` 通过；
  `npx vite build` 通过。Rust 侧 `cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、
  `cargo test --workspace --locked`（783 passed / 0 failed）未回归。

### F08 File Store 路径边界与符号链接安全（Issue #22，ABE-AUD-002-F08）

> 整改基线：ABE-AUD-002 R1.0 §`ABE-AUD-002-F08`（审计基线 `a3c0b9f`）。
> 该项此前**没有**专属 Issue，已按 AUD-002 附录 C.4 补建 [#22]。

- **统一的项目根目录约束解析层**（新增 `crates/abe-storage/src/confined.rs`）：
  所有触及项目包的文件系统操作（读、写、删、改名、索引）都改为**相对于已打开的
  目录句柄**解析目标，而不是「先拼路径、再打开」。Linux 上由内核
  `openat2(RESOLVE_BENEATH)` 完成「约束判定 + 打开」的**单次**系统调用，
  不存在「检查」与「使用」之间的窗口；其他平台由 `cap-std` 逐段解析并逐段复检。
  这直接落实了 AUD-002 F08 整改任务 4（TOCTOU：采用目录句柄相对操作）。
- **符号链接一律不穿越**：任一路径分段是符号链接即拒绝（无论它指向项目根内还是
  根外）。根外的链接由内核拒绝；根内的链接由本层显式拒绝，使「记录的相对路径」
  与「实际写入的字节」始终一致。
- **项目目录本身也受约束**：项目目录经由根句柄解析，因此被替换成符号链接的
  项目目录无法把读写重定向到存储根之外。
- **跨平台路径预期显式化**：Windows 驱动器前缀（`C:\`）、UNC（`\\server\share`）
  与设备路径（`\\?\`、`\\.\`）在**所有平台**上一律按词法拒绝（`ABE-STOR-001`），
  不依赖宿主 OS；空路径、`.`、`..`、绝对路径同样拒绝。拒绝发生在任何文件系统
  访问之前，因此被拒绝的路径**不产生任何副作用**。
- **稳定诊断码**：`ABE-STOR-001`（非法相对路径）、`ABE-STOR-002`（解析越界 /
  穿越符号链接）、`ABE-STOR-003`（路径无法解析）。
- **原子写纪律保持不变**（ABE-014）：同目录临时文件 → 写满 + `sync_all` →
  `rename` → 目录 `fsync`；任一步失败清理临时文件，目标文件只会是旧内容或新
  内容，不会出现中间态。
- **新增依赖** `cap-std 4.0.3`（Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT，
  及其传递依赖均为 Apache-2.0 / MIT 系），`cargo audit` 无新增告警。
- **CI**：新增 `path-safety` Job，矩阵为 Linux + Windows，运行路径安全套件与
  `abe-storage` 回归套件。
- **负向测试**（新增 `crates/abe-storage/tests/path_security.rs`，19 条）：`../`
  穿越、绝对路径、指向根外的符号链接、多级符号链接链、写入时的符号链接替换
  竞态、Windows 驱动器/UNC/设备路径、Unicode 与控制字符路径、并发读写、写入
  中断与临时文件残留、改名越界、删除符号链接不触碰其目标。
- **门禁实测**（独占 `CARGO_TARGET_DIR`）：`cargo fmt --all --check` 通过；
  `cargo clippy --workspace --all-targets -- -D warnings` 通过；
  `cargo test --workspace --locked` **688 passed / 0 failed**（基线 669，新增 19）。

### 本轮修复（审计基线 `a3c0b9f` 构建阻断与 `allowed_in_states` 推导口径）

> 依据 ABE-AUD-002 R1.0（`docs/audit/`，审计基线 `a3c0b9f0897889e4b4bd705176b02151947f1934`）。
> 该基线提交**无法编译**，CI 四个 Job 全部失败（`Format / Lint / Build / Test`、
> `IR Schema Compatibility`、`Schema Fixtures`、`Release Artifacts`）；AUD-002 §2.3
> 声明本次审计未重新执行完整 `cargo test`，因此未捕获该缺口。本轮在审计基线上
> 恢复构建，并把实测证据回写进 ADR-013。

- **5 处编译阻断**（均由 `a3c0b9f` 引入，其 CI 从未跑通）：
  - `crates/abe-conformance/src/report.rs`：`as_deref` 用在 `Option<StableId>`
    （`StableId` 未实现 `Deref`）→ 改用 `.as_ref().map(|s| s.as_str())`。
  - `crates/abe-storage/src/file_store.rs`：`artifact_graph.nodes()` API 已变更 →
    改用 `nodes.values()`。
  - `crates/abe-model/src/process.rs`：非 unix 目标存在未使用变量 →
    `#[cfg_attr(not(unix), allow(unused_variables))]`。
  - `crates/abe-api/tests/integration.rs`：新增测试缺少 `use axum::http::StatusCode;`。
  - `crates/abe-conformance/src/runtime.rs`：新增测试使用裸名 `ContractState` /
    `ContractTransition` → 改用全限定 `abe_contract::`（对齐文件既有风格）。
- **REST API 契约缺陷：可选 body 被误判为格式错误**。axum 0.8 的
  `Option<Json<T>>` 并**不**让请求体可选——只要存在 `Content-Type` 仍会解析，
  空 body 直接返回 `400`（"EOF while parsing a value"）；而
  `/v1/projects/{id}/validate` 与 `/v1/projects/{id}/contracts` 的契约是
  「`canonical_ir` 可选，缺省时从已存储的项目包解析」。新增
  `crates/abe-api/src/extract.rs` 的 `OptionalJson` extractor（空 body → `None`，
  非空非法 JSON → `400`），两个端点改用它，并补充单元测试与集成测试
  `empty_request_body_is_treated_as_not_supplied_not_as_malformed`。
- **`allowed_in_states` 推导口径**（见 [ABE-ADR-013](docs/adr/ABE-ADR-013-action-constraint-state-derivation.md)，
  状态 `Accepted`，2026-12-06 由维护者签署）：`a3c0b9f` 首次真正执行该约束
  （`ABE-CONF-021`），但未同步示例轨迹，导致 5 个 `example_packs` 用例失败。
  实测证明 Canonical IR 只声明动作「executed on trigger」，**未**规定动作发生在
  迁移之前还是之后，而仓库内已提交示例两种读法都存在（`tool-agent` 在 source
  状态派发，`research-agent` / `durable-toolcall` 在 target 状态派发）。因此
  `allowed_in_states` 改为该 action 关联 transition 的 **source ∪ target**；
  强制力未被削弱——在无关状态派发动作仍然是违规（`ABE-CONF-021` 继续生效）。
- **生成产物与源 IR 重新对齐**：`examples/tool-agent/generated/` 下的产物此前已与
  当前 IR 脱节（`source_ir_digest` 仍为 `0a742c99…`，实际为 `9cf553f4…`——契约与
  模型视图生成后 IR 又被修改而未重新生成），本轮重新生成
  `tool-agent.contract.json`、`tool-agent.manifest.json`、`msc/msc.tool-agent` 与
  `sdl/sdl.tool-agent`；三个 backend 的重新生成结果现与入库产物逐字节一致
  （`diff -r` 无差异）。
- **门禁实测**（独占 `CARGO_TARGET_DIR`，符合 `docs/guides/worktree-dispatch-discipline.md` §5）：
  `cargo fmt --all --check` 通过；`cargo clippy --workspace --all-targets -- -D warnings`
  通过；`cargo test --workspace --locked` **608 passed / 0 failed**（84 个 test suite 全绿）。

### 已完成

- **E0 Repo Bootstrap**：建立 22 crate 的 Cargo Workspace，冻结依赖方向分层
  （ABE-ENG-001 §5.1），接入 `cargo fmt` / `clippy -D warnings` / `test` 质量门禁。
- **Canonical IR v0.1**：强类型 IR 类型、引用模型、规范化序列化与摘要
  （ABE-ENG-001 §7.1）。
- **JSON Schema 2020-12 子集**：`canonical-ir` / `behavior-profile` /
  `runtime-contract` / `evidence` 四套 Schema，结构校验与语义校验分离。
- **Validator**：引用完整性与 R1.0 语义规则集（终态出边、可达性、证据与
  capability 绑定）。
- **Backend Adapter**：`ModelBackend` 契约 + MSC / SDL / BPMN 三个原生格式后端。
- **可视化层**：`VisualizationBackend` 契约 + Mermaid 派生视图
  （ABE-ADR-011）。原生格式仍为权威产物。
- **Compiler**：带 fail-closed 门禁的 Runtime Contract 生成 + Mapping Manifest
  （含映射类型、假设与语义损失）。
- **Evidence / Conformance**：Evidence Envelope、信任策略（Agent 自述封顶
  `SelfReported`）与四态符合性判定。
- **形式化适配器**：TLA+ 与 Alloy 的受限子进程 Adapter；工具不可用时返回
  `UNKNOWN`，不当作通过。
- **CLI**：`init` / `validate` / `model generate` / `model check` / `visualize` /
  `verify` / `compile` / `conformance` / `report`。
- **REST API**：`/v1/projects`、`/v1/projects/{id}/validate`、
  `/v1/projects/{id}/contracts`、`/v1/conformance/checks`、`/v1/jobs/{job_id}`。
- **PoC 资产**：Tool Agent 端到端样例与 6 类符合性轨迹 fixture。
- **文档**：ABE-ADR-011（原生格式为权威产物，可视化为派生视图）。

### 本轮新增（负向 Fixture / Cross-model Validator / 参考 Runtime）

- **负向 Fixture 矩阵**
  - `fixtures/invalid/`（7 份，必须产生 error 级诊断）
    与 `fixtures/warnings/`（3 份，仅产生 warning 级诊断，
    在 `--strict` 下阻断）**分离**：避免「仅告警样例混在必须阻断的目录里」。
  - `fixtures/expected-diagnostics/` 逐份声明期望诊断；
    期望项缺失即测试失败（防止错误被静默忽略）。
  - 新增测试 `crates/abe-validator/tests/fixture_matrix.rs`：
    每份 invalid fixture 必须至少一个 error；每份 warning fixture 不得含 error；
    期望诊断必须全部命中；示例 IR 本身必须无 error（反向保证基线合法）。
- **Cross-model Validator**（`abe-validator::cross_model`）
  - `CrossModelRule` trait + `CrossModelValidator` 规则引擎；
    规则可分布在不同层级 crate，由调用方组合。
  - 已实现 CV-002（BPMN/SDL ↔ IR）、CV-003（BPMN ↔ MSC 交互完整性）、
    CV-004（MSC ↔ SDL 状态一致性）、CV-009（IR ↔ Runtime Contract 覆盖）。
  - IR 是**连接键**：各视图都是 IR 的派生投影，跨模型检查回答
    「视图是否忠实反映 IR、视图之间是否自洽」，IR 永远是判据。
  - `abe cross-check` CLI 命令。
- **参考 Runtime**（`abe-conformance::runtime`）
  - 消费 Runtime Contract，在派发前强制检查
    **状态 → 动作授权 → Capability** 三道门禁。
  - POC-006（缺 Capability）与 POC-007（非法状态）**真的被拒绝**，
    拒绝本身记录为可观测的 `ActionRejected` 事件并带元素引用。
  - 契约无初始状态时**拒绝启动**（fail-closed）。
  - `abe run` CLI 命令，产出 `events.json` / `evidence.json`。
  - 明确边界：**不**取代 Completion Authority，**不**持有长期凭据，
    **不**执行真实外部副作用（由注入的 `ToolExecutor` 负责）。
- **新增语义规则 SEM-006**
  - 要求 capability 或非 low 风险的动作必须绑定到至少一条转换；
    否则 Runtime Contract 无法约束其可派发状态，
    不变量（如 I2）会被静默丢失 —— 「转换伪无损」风险变体。

### 本轮补强（E5 符合性负向测试面）

- **Conformance 负向检测**（`abe-conformance`）
  - 事件乱序 `ABE-CONF-013`、事件缺失 `ABE-CONF-014`、时钟偏差 `ABE-CONF-015`
    均为 error 级诊断 → 结论只能是 `PARTIAL`（缺可信观测时不得判定完整符合）。
  - 证据伪造 `ABE-CONF-016`（载荷摘要与 `integrity_digest` 不符）与
    `ABE-CONF-017`（`trust_level` 越过该条证据的策略值）记为违规 →
    结论为 `NON_CONFORMANT`。
  - 新增 `PayloadRepository` 与 `check_with_payloads`：只有重算载荷摘要才可能
    声称完整性已校验；未提供载荷时 `assurance_note` 明确披露该限制。
- **四态序列化名称**修正为规范写法 `CONFORMANT` / `NON_CONFORMANT` /
  `PARTIAL` / `INCONCLUSIVE`（此前 `Conforming` 被序列化为 `CONFORMING`，
  与 ABE-ADR-011 的四态命名不一致）。
- **负向 fixture**：`fixtures/conformance/` 新增 5 份轨迹
  （乱序 / 缺失 / 时钟偏差 / 摘要不符 / 信任越级），
  期望诊断在 `fixtures/expected-diagnostics/<同名>.json`；
  `crates/abe-conformance/tests/negative_trajectories.rs` 逐份校验
  「具体态 + 非 CONFORMANT + error 级诊断」。

### 本轮补齐（CV 规则：CV-001 / CV-005 / CV-006 / CV-007 / CV-008 / CV-010）

- `abe-validator::cross_model` 新增六条 `CrossModelRule`，至此 ABE-ARCH-001 §9
  的跨模型检查表 10 条规则全部可执行：
  - **CV-001 HTN ↔ BPMN**：BPMN 活动必须解析到 IR，并被 `decomposes_to`
    追溯链接（`task:*` → 目标元素）覆盖；未映射活动必须在 IR 扩展
    `abe:unmappedBpmnActivities` 中显式声明。
  - **CV-005 SDL ↔ Petri Net**：每个 IR 状态必须有对应位所；迁移弧不得悬空；
    声明 IR 映射的迁移必须消耗源状态位所、产出目标状态位所；
    多输入同步迁移必须携带映射；非只读资源必须有容量为 1 的互斥位所。
  - **CV-006 IR ↔ DMN/Policy**：决策规则必须引用存在的动作、结果限于
    `allow`/`deny`；允许动作时必须声明其全部 capability 需求，
    并显式承认约束该动作的 `prohibition`。
  - **CV-007 IR ↔ TLA+**：模块必须记录来源 IR 摘要、保留 `Init`/`Next` 骨架，
    且每个 IR 状态、转换与不变量都可追溯；**不**把投影成功当作验证通过。
  - **CV-008 IR ↔ UPPAAL**：带超时策略的动作必须有时钟且上界一致，
    时间触发转换必须有显式时钟，时钟假设不得为空，同一元素不得重复绑定。
  - **CV-010 Runtime ↔ Evidence**：必需证据必须满足类型、来源、完整性
    （sha256）、可信级别、`Verified` 状态与事件关联；事件引用不得悬空。
    缺证据一律报告 error，不产生「通过」。
- 新增 L3 局部投影 DTO（`PetriView` / `DecisionView` / `TlaView` / `UppaalView`）：
  `abe-validator` 不得反向依赖 L4 投影 crate，故以稳定 DTO + 上层填充的方式组合。
- 新增 13 份 `fixtures/cross-model/` 样例与 6 份期望诊断，
  `crates/abe-cli/tests/cross_model.rs` 覆盖每条规则的负向/正向用例
  （含「缺证据不得判定成功」「时间触发转换缺时钟」）。

### 本轮新增（E3 Petri Net 分析 / 外部工具版本登记）

- **Petri Net 分析落地**（`abe-analysis-petri`，POC-014）
  - 从「结构启发式」改为真正的 **P/T 网标记图分析**：`net` 模块定义位置 /
    迁移 / 标记与点火语义（含弧权重、悬空弧不使能），`analysis` 模块在标记图上
    做有界广度优先探索。
  - **死锁**判定：可达标记中无任何迁移使能，且该标记不是终态标记
    （`PetriPlace::final_marking`）。终态无出边属于正常结束，**不再**被误报。
  - **可达性**判定：从初始标记可到达的位置集合；不可达位置、循环行为、
    终态可达性均可报告。
  - 探索有上限（默认 10 000 标记），**截断即结论不完整** ⇒ `UNKNOWN`，
    不得把「没找到反例」当成「已证明」（ENG-001 §8.3）。
  - 新增 `PetriVerifier`（`FormalVerifier` 适配，`isolation = in_process`，
    `external_tool_version = None`）与 `abe verify --verifier petri`。
  - `fixtures/petri/`（4 份：互等资源死锁、非终态死路、全可达正向流、不可达状态）
    与集成测试 `crates/abe-analysis-petri/tests/poc014_petri.rs`。
- **外部工具版本登记机制**（ENG-001 §4、§11）
  - `abe_core::toolpin`：`abe.toolpin/v1` 清单 DTO 与校验（占位版本
    `pinned` / `latest` / `unknown` 等一律拒绝）。
  - `tools/tla/tool.lock.json`（TLC **1.7.4**，`tla2tools.jar`，
    上游公布的 sha1 已登记）与 `tools/alloy/tool.lock.json`
    （Alloy Analyzer **6.2.0**，上游未公布摘要 ⇒ 显式 `null` + 失败关闭）。
  - `abe-formal-tla` / `abe-formal-alloy` 的 `external_tool_version` 与
    `external_tool` 改为从登记清单读取（`include_str!` 内嵌 + 解析），
    代码中不再有 `"pinned"` 字面量；登记无效时返回 `None`（未知）。
  - `tools/scripts/install-tool.sh` / `verify-tool.sh`：可复现下载 + 摘要校验，
    **没有校验值就不算安装成功**（退出码 3）。
  - `abe-backend-sdl` 不再声明未登记的外部工具版本（纯 Rust 子集实现，
    `external_tool_version = None`）；`tools/opengeode/README.md` 记录接入前置条件。
- **缺陷修复**：TLA+/Alloy 工具不可用时构造的诊断此前被丢弃，现在随
  `VerificationReport` 返回并由 `abe verify` 输出（说明「为什么是 UNKNOWN」）。

### 本轮新增（E3 形式化性质投影与反例归档）

- **性质投影可追溯**（`abe-formal-tla` / `abe-formal-alloy`）
  - TLA+ 模块新增 `StateVariableMap` / `ActionMap`，并把每条 IR 转换不变量
    逐字投影为模块行，使状态、动作、不变量都能追溯到 CV-007 要求的 IR 元素；
    `TlaProjection` 同步给出 `state_variables` / `actions` / `invariant_mappings`
    结构化映射，投影内容摘要由 `model_digest()` 给出。
  - Alloy 模型把每个 IR 状态投影为 `one sig` 原子、每条转换投影为带
    `from` / `to` 关系的 `Transition` 子签名与 `fact ..._wiring`，不变量与性质
    以可逐字追溯的行保留。
  - 两个适配器都以 `OMITTED_SEMANTICS` 常量显式声明被省略的语义维度，
    并写进投影产物与 `FormalArtifact.omitted_semantics`。
- **VerificationReport 记录可复现证据**（`abe-model`、§8.3）
  - 新增 `input_digest`（实际喂给工具的模型文本摘要）、`source_ir_digest`、
    `resource_limits`（本次生效的超时 / 内存 / 状态空间）与 `omitted_semantics`；
    `assumptions` 与 `model_boundary` 在任何结论下都非空，模型边界逐条列出
    被省略的维度。
  - 新增 `VerificationReport::report_digest()`（同一输入两次校验结果可比较）
    与 `has_reproducible_evidence()`（缺证据时返回 `false`，不得判定完整符合）。
- **反例解析与归档**
  - 新增 `abe-formal-tla::counterexample` / `abe-formal-alloy::counterexample`：
    把 TLC 的状态序列（`STATE n:` + `/\ var = value`）与 Alloy 的实例解归一化为
    `abe.counterexample/v1` JSON（`BTreeMap` 赋值 ⇒ 顺序稳定），丢弃耗时 / 进度 /
    求解器统计行，因此同一输入两次归档逐字节相同。
  - `TlcRunner` / `AlloyRunner` 新增 `workdir`（投影落盘，工具输入可复跑）与
    `archive_dir`（反例轨迹落盘）；`abe verify --archive-dir <dir>` 暴露该能力。
  - 墙钟超时改由 ABE 监督子进程强制执行（工具自身的 `-timeout` 不再是唯一防线），
    超时结论为 `TIMEOUT` 且 `counterexample` 为空；内存上限仍由工具启动器承担，
    该假设写入报告的 `assumptions`。
  - CLI 输出新增模型输入摘要、源 IR 摘要、资源限制、假设、模型边界与
    被省略语义，UNKNOWN 的「为什么」不再只靠诊断行。
- **硬约束不变**：工具不可用、执行失败或输出无法判定时结论均为 `UNKNOWN`，
  `counterexample` 为空；**不**把「模型生成成功」当作「模型验证通过」。

### 本轮修复（QA-002：形式化工具调用参数与登记清单对齐）

- **TLC 调用形式与 `tools/tla/tool.lock.json` 一致**
  - `TlcRunner` 默认按清单启动 `java -cp <workdir>/tla2tools.jar tlc2.TLC …`：
    `launcher`（`java`）与新增的 `main_class`（`tlc2.TLC`）都登记在清单里，
    代码只读取、不另写一份启动前缀。
  - `materialize` 现在同时落盘 `.tla` 与配套 `.cfg`（`SPECIFICATION Spec`），
    `-config` 收到的是 `.cfg` 路径。此前传的是性质 ID（如 `P-default`），
    TLC 会把它当文件名找不到而立刻失败。
  - 配置**只引用模块里真实定义的算子**（`operator_names(module)` 动态检测，
    `Spec` 缺失时退回 `INIT` / `NEXT`），不伪造检查点；未被编码为 TLA+ 谓词的
    性质与不变量在配置里明确声明「未被引用」，不因为它们存在就假装检查过。
  - 投影模块补上 `Spec == Init /\ [][Next]_vars`，使配置里的 `SPECIFICATION Spec`
    指向真实算子。
  - `is_available()` 在 `Pinned` 模式下同时要求启动器可执行**且**登记的 jar
    存在（只探测 `java` 会把「有 JVM、没 jar」说成可用）。
- **Alloy 调用形式与 `tools/alloy/tool.lock.json` 一致**
  - `AlloyRunner` 现在传 `java -jar <workdir>/org.alloytools.alloy.dist.jar <model.als>`；
    此前把 `.als` 直接放在 `-jar` 之后，java 会报 `Unable to access jarfile`。
- **契约被结构性钉住**：`crates/abe-formal-tla/tests/argv_contract.rs` /
  `crates/abe-formal-alloy/tests/argv_contract.rs` 用清单自己的占位符展开
  `invocation`，与实际拼出的 argv 逐 token 比对，不依赖真实工具是否安装；
  另有「假 `java` + 占位 jar」的端到端用例断言真正 spawn 出去的参数表。
- `TlcRunner::new(binary)` / `AlloyRunner::new(binary)` 仍是「直接启动给定可执行文件」
  （`Direct`，测试替身/本地包装脚本），不参与清单契约；生产路径是默认构造的 `Pinned`。
- 未执行真实 TLC / Alloy：本机没有 Java 与登记的 jar，因此本轮**不**宣称任何
  `VERIFIED`；`UNKNOWN` / `TIMEOUT` 到 `VerificationOutcome` 的映射未变。

### 本轮补强（E3 投影语义完备性：未编码即声明，QA-001 / QA-004）

- **投影不再伪造可检查的不变量 / 性质**（`abe-formal-tla` / `abe-formal-alloy`）
  - 移除 `Invariant_X == TRUE` 这类恒真定义与模块级裸表达式：IR 的不变量是自然
    语言，无法机械转写为可判定谓词，恒真定义一旦被 `.cfg` 的 `INVARIANT` 引用，
    只会得到「检查了一个空规格」的假通过。
  - 不变量与性质改为 `Unencoded obligations (declared, NOT evaluated)` 注释块内的
    可追溯原文；Alloy 侧不生成 `assert` / `check`。CV-007 的逐字可追溯要求不变。
- **`properties_encoded` 显式标记**（`abe-model`）
  - `FormalArtifact` 与 `VerificationReport` 新增 `properties_encoded: bool`
    （缺失时按 `false` 反序列化，fail-closed）：TLA+ / Alloy 投影为 `false`，
    Petri 分析为 `true`（真的求值 deadlock / reachability）。
  - `abe_model::UNENCODED_MODEL_DISCLOSURE` 是唯一事实来源：投影产物、
    `model_boundary`、`assumptions` 与 `abe verify` 输出都逐字引用
    「property and invariant bodies are not evaluated; the projected model is a
    traceability skeleton, not a checkable specification」。
- **「没有错误」不再等于通过**
  - TLC 报 `Model checking completed. No error has been found`、Alloy 报
    `No counterexample found` 时，若 `properties_encoded == false`，结论仍为
    `UNKNOWN`（附诊断说明「没有编码任何性质体」）——真实工具接入后也不会空假通过。
  - `abe verify` 新增输出行 `properties encoded: false (...)`。
- **补齐两条 fail-closed 分支的用例**（QA-004）
  - 投影落盘失败（workdir 不可写）⇒ `UNKNOWN`、`counterexample` 为空、不建归档目录；
  - 可用性探针通过但可执行文件随后消失 ⇒ `ToolUnavailable` 分支 ⇒ `UNKNOWN`；
  - 两处分支各自做 `Unknown → Verified` 变异后用例均变红。

### 复审整改（QA-001 / QA-002 / QA-003：让「工具可用 ⇒ 可复现验证」真的成立）

- **QA-001 落盘模块名与文件名一致**：`project_to_tla` 不再固定输出
  `---- MODULE ABehavior ----`，改为按投影标识归一化出的 TLA+ 标识符
  （`tla:pkg:tool-agent` → `tla_pkg_tool_agent`）；`TlcRunner::materialize` 用
  **同一个** `projector::module_name()` 命名 `.tla` / `.cfg`，并核对模块头与它一致，
  不一致即失败关闭。此前文件名是 `tla_pkg_tool-agent.tla`、模块头却是 `ABehavior`，
  TLC/SANY 会以「File name … does not match the name … of the top level module」
  拒绝解析——`-config` 修对了也一样跑不起来。
- **QA-002 移除清单里的 `-deadlock`**：TLC 的 `-deadlock` 含义是「**不**检查死锁」。
  带上它，`TlcRunner` 解析 `Deadlock reached` 的分支永不可达，存在死锁的规格可能被
  报成「没有错误」。现在不传该 flag，恢复 TLC 默认的死锁检查；新增假工具用例
  断言「输出 `Deadlock reached` ⇒ `CounterexampleFound`」。
- **QA-003 移除清单里的 `-timeout`**：TLC 1.7.4 的 `-help` / 官方参数表没有这个
  CLI 选项。墙钟超时一直由 ABE 的子进程监督强制（结论 `TIMEOUT`），因此调用里不再
  携带未经真机确认的 token；`tool.lock.json` 与 `tools/tla/README.md` 写明了理由。
- **契约用例加强**：`argv_contract.rs` 增加「清单与 argv 都不得包含 `-deadlock` /
  `-timeout`」以及「落盘 `.tla` 的文件名 stem == 模块头里的模块名 == 投影标识
  归一化结果」两条不依赖真实工具的结构性断言。

### 本轮补强（CLI / REST 入口接入载荷完整性校验）

- **`abe conformance --payload-root <dir>`**（`abe-cli`）：给出载荷根目录时按 `payload_ref`
  相对该目录读取载荷并重算 `integrity_digest`。摘要与声明不符 → `ABE-CONF-016`（error）
  **且构成违规** → `NON_CONFORMANT`；载荷不可得（缺失、越界引用、读取失败）→
  `ABE-CONF-016`（error）但**无违规** → `PARTIAL`（证据不完整，不得判为符合）。
  不给出载荷根时保持信封层检查，`assurance_note` 明确披露「摘要未重算」。
  载荷根不是目录时命令直接失败，不把「读不到载荷」伪装成检查结果。
- **CLI 文本输出**改用四态规范名（`conformance: CONFORMANT` 等，此前为 Debug 名
  `Conforming`），并在存在 `assurance_note` 时新增 `note:` 行；`--json` 输出结构不变。
- **`POST /v1/conformance/checks`**（`abe-api`）：语义与 CLI 一致 —— 请求体可选
  `payloads`（`payload_ref` → 载荷文本）以重算摘要；未提供则披露未重算。
  **拒绝**客户端指定的 `payload_root`（服务器不按调用方给出的路径读文件，
  以免暴露任意文件读取），空 `payloads`、非对象或非字符串取值一律 400。
- **载荷仓库实现**（`abe-conformance::payload`）：`DirectoryPayloadRepository`
  （仅接受根目录内的相对引用，绝对路径与 `..` 段视为载荷不可得；解析结果经
  `canonicalize` 校验真实路径仍在根内，指向根外的软链接同样视为载荷不可得）与
  `InlinePayloadRepository`（逐字匹配 `payload_ref`，不触碰文件系统）。
- **反向对照 fixture**：`fixtures/conformance/forged-digest/digest-matching-payload/`
  提供「声明摘要真正覆盖的字节」，保证摘要校验不是一律报错。

### 本轮新增（ABE VIS Phase 1：静态模型可视化）

- **统一节点标识**（`abe-model::visualization::diagram`）
  - `DiagramNode`（`node_id` + `ir_element_ref` + 属性）与 `DiagramEdge`
    （`source` / `target` / `relation` / `ir_element_ref`）：节点 id 由 IR 元素引用
    或 crate 名派生，**不依赖** Mermaid 行号或图形坐标；同一 IR 元素在不同视图中
    得到同一 `node_id`。
  - `DiagramArtifact`：携带 `source_ir_digest` / `source_facts_digest`、
    `is_derived_view`、`known_semantic_losses`，并可从 IR 派生视图无损转换为
    `ModelArtifact`（两条渲染路径共用同一份内容，不允许漂移）。
  - `DiagramTraceIndex`：节点 ⇄ IR 元素**双向**定位索引。
- **视图扩展**：`sequence` / `state` / `flowchart` / `activity` / `workflow` /
  `architecture` / `dependency`。`sequence` / `state` 的视图文面保持不变；
  `flowchart` 的文面已随统一节点模型重写（节点改用形状语法内联标签、转换改用
  `A --> B: label` 标签位，并去掉按 `action_refs` 生成的 5 条无意义动作自环），
  原因是旧文面把状态与动作混写在同一节点语法里，自环也不表达任何 IR 关系。
  仓库内示例产物 `examples/tool-agent/generated/diagrams/*.mmd` 已用新 CLI 重新生成，
  同时修正了 `state` 视图 `WAITING_TOOL --> RUNNING` 标签的基线遗留漂移
  （旧文件写 `collect_result`，工具输出为 `message:MSG-002`）。
- **架构事实单一来源**（`abe_core::architecture`）：crate 分层表与内部 path 依赖
  从架构门禁测试中抽出，门禁与依赖视图消费同一份事实，视图不可能与门禁结论漂移；
  未登记分层的 crate 会让事实构造直接失败，而不是让规则静默失效。
- **IR 引用补齐**：`ElementRefKind` 增加 `Message` / `Resource`（IR 已存在但此前
  无法引用）；新增 `CanonicalIrPackage::contains_element` 作为「节点可定位到 IR 元素」
  的判据入口。
- **导出**：`svg` / `png` / `pdf` 三种格式，内置确定性布局与写出器（PNG 使用内置
  光栅器 + stored-deflate 编码器，PDF 使用基础字体），**不依赖外部工具**；
  PNG / PDF 的非 ASCII 标签降级为 `?` 并写入导出 `warnings`（文本保真用 SVG）。
- **CLI**：`abe visualize --view <v>` / `--format <f>` / `--architecture-root <root>` /
  `--json`（打印节点级追溯索引）。

### 本轮新增（ABE VIS Phase 3：Runtime 动态可视化）

- **Runtime Event Collector**（`abe_conformance::trace`）
  - `RuntimeEventSource` 契约：参考 Runtime 适配器（`ReferenceRuntimeSource`）
    按游标增量交付真实执行事件，`Vec<RuntimeEvent>` 亦可作为事件源。
  - `CollectedEvent` 把**发生时间**（事件自身 `observed_at`）与**采集时间**
    （`collected_at`）分开记录，另带采集到达序号 `arrival_seq`；
    时间线只按发生时间排序，采集时间只用于诊断迟到与采集滞后。
  - 按 `(execution_id, event_id)` 幂等去重；重复事件沿用
    `ABE-CONF-012`「重复标识忽略」规则（warning），不另立规则。
- **执行时间线**（`ExecutionTimeline`）
  - 按 `execution_id` 分组，给出每条事件的发生偏移、到下一事件的耗时、
    迟到标记/迟到量、采集滞后，以及整条轨迹的跨度摘要；
  - 时间戳不可解析时 `order_established = false`，事件退回采集顺序排在末尾
    （fail-closed，不伪造时间序）；
  - 符合性结论**原样**来自 `ConformanceEngine`（同一代码路径，可用
    `reconstruct_with_engine_and_payloads` 走载荷完整性重算），
    因此 `ABE-CONF-011/012/013/014/015/016/017` 与 `abe conformance` 完全一致。
- **Execution Trace Store**（`abe_storage::TraceStore`）
  - 复用 `abe-storage` 的本地 SQLite 形态，事件级持久化执行轨迹；
    主键 `(execution_id, event_id)` 保证追加幂等，载入按 `arrival_seq` 还原采集顺序，
    两个时间字段原样往返。
- **Runtime 视图**（`abe_conformance::trace_view`）
  - `timeline` / `sequence` / `agent_state` / `tool_trace` / `recovery` 五类 Mermaid
    派生视图；每个产物都带 `is_derived_view = true`、
    `known_semantic_losses` 与来源轨迹摘要 `source_trace_digest`。
  - `recovery` 只在 `attempt_id` 发生变化时显示恢复边界；
    没有 attempt 元数据时明确写「未观察到恢复边界」，**不**虚构恢复过程。
- **CLI**：`abe trace --contract <c> --events <e> [--evidence <ev>] [--payload-root <r>]`
  `[--view <v>] [--store <sqlite>] [--out-dir <dir>] [--json]`。
- **Fixture**：`fixtures/vis/runtime/recovery-events.json`（Durable Execution
  两 attempt 场景），用于验证恢复边界与工具重试的展示；
  `fixtures/vis/runtime/rejection-before-call-events.json`（拒绝先于调用），
  钉住 `tool_trace` 的跨类发生序。

### 本轮修复的真实缺陷

- **参考 Runtime 证据信任等级自证**：`record_tool_evidence` 把工具结果直接写成
  `trust_level = externally_confirmed`，而 `TrustPolicy::evaluate(Tool, ToolResult,
  Verified)` 的策略值只有 `self_reported` —— Runtime 自己产出的证据按策略评级比
  其声明低两级，等于工具给自己升了两级。现改为**一律取策略值**
  （`record_runtime_evidence` 同样改走 `evaluate`），并把 `ABE-CONF-017` 的上界
  从「生产者类别的固定上限」收紧为「该条证据的策略值」：
  `Tool` 只有在 `evidence_type = external_confirmation`（工具代理外部系统的确认
  回执）时才能声明 `externally_confirmed`，`tool_result` 声明更高即为越级。
- **契约 `EV-TOOLRESULT` 的信任要求**：原 `externally_confirmed` 只有依赖
  「自证」才能满足，属不可诚实达成的要求；修正为 `self_reported`，与
  `TrustPolicy::evaluate` 一致。工具结果的保证改由 `integrity_digest`
  （`ABE-CONF-016`）、`tool_call_id` 关联与时钟偏差（`ABE-CONF-015`）承担。
- **`tool_trace` 视图颠倒跨类事件时序**：`render_tool_trace` 先遍历全部
  `ToolCall` 再遍历全部 `ActionRejected`，把「拒绝先于调用」画成
  「调用 → 拒绝」，与模块文档「事件顺序只由发生时间决定」冲突。现改为按
  `timeline.entries` 单遍生成节点，箭头只表达发生序；拒绝节点用
  `rejected` 样式区分，并在 `known_semantic_losses` 声明「箭头不表达因果」。
- **MSC 解析器**：在 `=>` 处切分后却把 sender 与 receiver 都从右侧读取，
  导致 receiver 恒为空，**所有 MSC 消息都解析失败**。
- **SDL 解析器**：用未 trim 的目标状态构造 `StableId`，所有转换都解析失败。
- **BPMN 解析器**：未提取 `abe:irElementRef` 扩展，
  导致「活动未映射到 IR Action」（POC-005）**无法检出**。
- **BPMN 生成器**：`abe:` 命名空间未声明，扩展元素不是合法 XML。
- **CLI `validate --json`**：结构层失败时只输出 stderr 字符串，
  没有 JSON 诊断 —— 违反 ENG-001 §10「所有验证命令均应支持机器可读 JSON 诊断」。
- **示例 IR**：`dispatch_read_tool` 未绑定到任何转换，
  契约无法表达不变量 I2「只能在 WAITING_TOOL 派发」；
  `TR-004` 的触发器语义错误（用了动作触发而非消息触发）。
- **证据要求未绑定生产者（冒名面）**：强制证据的「是否齐备」判定只比较
  `evidence_type` 与 `trust_level`，不看 `producer_kind` / `source` —— 信任等级按
  策略下调后，一份 `agent + tool_result + self_reported` 的信封即可冒充工具产物
  满足 `EV-TOOLRESULT`（Agent 的策略上界正是 `self_reported`，连 `ABE-CONF-017`
  都不会触发）；`runtime + tool_result + runtime_observed` 同理。现要求匹配同时
  绑定 `producer_kind`（IR 新增可选字段 `evidence_requirements[].producer_kind`，
  编译进契约同名字段）与 `source`（等于信封 `producer`，或为 `source_ref` 的整段
  前缀），**缺失绑定按「不可满足」处理**，诊断点名缺失维度（`ABE-CONF-010`）；
  参考 Runtime 的证据自报名改为契约声明的来源（`read-only-tool` 而非内部代号
  `reference-tool`），否则它自己产出的证据满足不了自己消费的契约。

### 本轮修复（ABE-VIS-03-FU：轨迹原子性 / 摘要身份 / 视图断言）

- **`TraceStore::append` 非原子**：批量写入过去逐行提交，中途某行失败（如
  `arrival_seq` 超出 SQLite INTEGER 的表示范围）时，已写入的行留在库里 ——
  返回 `Err` 却留下半份轨迹，重放时会被误读成一次完整采集。现在整批写入包在
  一个事务里，任一行失败即整批回滚，失败后连接仍可整批重试（`crates/abe-storage`；
  新增用例 `failed_append_leaves_no_partial_rows` 断言失败后 `count == 0`）。
- **`source_trace_digest` 含采集时间**：摘要曾把 `collected_at`（每次运行的墙钟）
  算进规范文本，同一份事件两次运行得到不同摘要，因此不能作为「视图 ↔ 轨迹」的
  跨运行身份。现移除采集时间，摘要口径 = **事件集身份**（执行标识 + 事件标识 +
  到达序 + 发生时间 + 事件种类）：同一份事件输入（同一到达序）在任意一次运行中
  得到相同摘要，到达序变化仍视为另一条轨迹。新增用例
  `source_digest_is_reproducible_across_runs_of_the_same_event_set`（不同采集时钟
  摘要相同 / 倒序到达摘要不同）与 CLI 级
  `source_trace_digest_is_identical_across_two_cli_runs`（两次真实运行摘要一致，
  且每个视图的摘要等于时间线摘要）钉住该性质。
- **视图声明未被断言**：`tool_trace` 的语义损失句「箭头只表达发生序，拒绝与它阻断
  的调用之间没有因果边」与拒绝节点的 `rejected` 样式过去没有任何用例钉住（删掉
  仍绿）。现由 `runtime_views_are_derived_and_declare_semantic_losses`（句子）与
  `tool_trace_paints_rejected_nodes_with_the_rejected_style`（`classDef rejected`
  与 `class reject0 rejected`，且调用节点不得被着色）分别断言，并用单点变异验证
  两条断言各自的敏感性。

### 本轮修复（ABE-BUG-01：解析诊断与 SDL round-trip）

- **三个 Backend 解析器不再丢弃诊断**（违反 ENG-001 §10 的 P1 缺陷）：
  MSC / BPMN / SDL 的 `parse` 过去把 error 级 `ABE-PARSE-*` 诊断在返回
  `Ok(ModelDocument)` 时丢弃，畸形输入被静默接受。现在存在阻断级诊断时返回
  `Err(Vec<Diagnostic>)`，不交出半成品文档；非阻断告警挂在新增的
  `ModelDocument::diagnostics` 上（serde 兼容旧数据，缺字段即空）。
- **SDL `generate → parse` 丢失 `INITIAL`**：状态行行尾 `;` 未剥离导致种类被读成
  `INITIAL;`，从 SDL 派生的后续模型看不到初始态；现按行剥离终止符后再判种类。
- **MSC `hscale` 行被当成参与者**：解析器把任何不含 `=>` 的行都当参与者声明，
  生成物里的 `hscale auto` 因此被登记为参与者；现按首词判别声明 / 指令行。

### 本轮新增（E6 集成样例与外部 Runtime 接入契约）

- **五个接入目录落地契约资产**（`integrations/`）：`codex` / `hermes` / `claude` /
  `generic` / `runtime-contract` 各含 `README.md`（事件模型 / 可观测性能力 / 证据来源 /
  已知限制）、`events.example.json`、`evidence.example.json`、`capability-declaration.md`
  与 `payload/`（证据载荷，用于重算 `integrity_digest`）。
- **Contract Feature 词表与状态词表**（`integrations/README.md`）：十项特性取自
  ABE-ENG-001 §7.2 / §7.3 / §11 的契约字段；状态区分 `enforced` / `conditional` /
  `native-unbound` / `not-enforced` / `unknown`。`RuntimeCompatibility` 只有
  `enforced_features` 与 `declared_unenforced_features` 两个字段，因此后三类在机器可读层
  一律落到「未声明为已强制」—— 未实现不得伪装为已执行（§7.2）。
- **`runtime-contract/`（参考 Runtime 的消费样例）如实披露强制面**：
  `state_machine` / `action_authorization` / `capability_check` 有真实强制点
  （`ReferenceRuntime::transition` / `dispatch`）；`prohibited_behaviors`、
  `retry_timeout_policies`、`contract_integrity` **没有任何强制执行点**，因此不进
  `enforced_features`；`evidence_integrity` / `trust_ceiling` / `evidence_requirements` /
  `ir_traceability` 只在 ABE 侧特定路径生效（`conditional`）。
- **`codex` / `hermes` / `claude` / `generic` 不声明任何强制特性**：本仓库没有它们的接入
  实现，`enforced_features` 为空。Hermes 的危险命令审批系统（`hermes approvals`）是
  命令级、可被 `--yolo` 关闭、且未与契约绑定，记为 `native-unbound` 而非 `enforced`；
  codex / claude 侧未核实的能力记为 `unknown`。
- **新增验收测试** `crates/abe-conformance/tests/integration_examples.rs`（11 个用例）：
  - 五份事件样例用 `abe_conformance::RuntimeEvent`、五份证据样例用
    `abe_evidence::EvidenceEnvelope` 解析成功；
  - `StableId` 合法性、RFC 3339 时间戳、事件顺序与时间序一致、`behavior_element_refs` 非空；
  - `integrity_digest` 与随仓载荷字节逐一一致（摘要不可编造）；
  - 样例无信任越级（`TrustPolicy::is_trust_escalation`）；
  - 声明可解析为 `RuntimeCompatibility`，且 `enforced` ∪ `unenforced` 恰好覆盖十项词表、
    不重叠；无接入实现的目录不得声明 `enforced`；
  - 参考目录的声明与 `examples/tool-agent/generated/tool-agent.contract.json` 的
    `runtime_compatibility.enforced_features` 交叉一致；
  - 参考目录样例在随仓契约 + 载荷仓库下判为 `CONFORMANT`。

### 本轮新增（ABE-CV-02：Backend 往返基线 / Golden / 语义损失报告）

- **Golden 基线**（`fixtures/golden/`）：MSC / SDL / BPMN 三个 Backend 对固定 IR
  （`examples/tool-agent/canonical-ir.json`）的输出规范化快照
  （`msc.golden` / `sdl.golden` / `bpmn.golden`）与 `manifest.json`
  （输入 IR 摘要、各基线字节摘要、Backend 与规则集版本）。规范化规则
  （`CRLF → LF`、去行尾空白、单换行结尾）与重新生成命令写在
  `fixtures/golden/README.md`；用仓内固定文件实现，**不引入** `insta` 等新依赖。
- **往返等价性基线**（`crates/abe-cli/tests/backend_round_trip.rs`）：
  `IR → 模型 → AST → 语义投影` 两侧投影后逐维度比较，子集逐 Backend 显式声明
  （MSC：消息；SDL：状态 + 转换图；BPMN：活动），未比较的维度一律显式列出。
  另有**敏感性**用例（篡改生成物后必须判为不等价）与「参与比较的维度不得为空」
  前置断言，证明绿色不是空转。
- **逐 Backend 语义损失报告**（`docs/reports/backend-semantic-losses.md`）：
  由测试生成、禁止手工编辑；「声明损失」小节逐条等于各 Backend 的
  `BackendDescriptor.known_semantic_losses`（`semantic_loss_report_declared_losses_match_descriptor`
  断言），整份文件与生成器输出逐字节相同（`semantic_loss_report_is_current` 断言）。
  报告另记「观测缺口」：往返暴露、但**尚未**进入 `known_semantic_losses` 的损失
  （MSC 不承载 states/transitions 却声明支持、消息标识退化、SDL trigger 被效果后缀污染
  与 guard/action_refs 不恢复、状态种类降级为两位、SDL 未声明 `RoundTrip` 能力、
  BPMN sequenceFlow 解析后不恢复为转换等），按卡面 out of scope 只记录并挂后续卡，
  不在本卡内改生成/解析语义。
- **测试依赖**：`abe-cli` 的 `[dev-dependencies]` 增加 `abe-domain`（测试侧按
  `StateKind` 做与 Backend AST 同粒度的降级投影），运行时代码依赖不变。

### 本轮新增（治理：ADR 评审记录 + 证据/版本策略文档）

- **ADR 评审记录补齐**：`docs/adr/` 下新增 ABE-ADR-001..010 共 10 份文档，
  每份含背景 / 决策 / 备选方案与冲突处置 / 后果 / 实施状态（代码落点实测）/
  评审记录（判据逐条核对 + 结论建议 + 签署栏）。ADR-011 同步补评审记录。
- **ADR 状态机**：`docs/adr/README.md` 与 `docs/guides/adr-process.md`
  新增 `Under Review` 状态与签署规则 —— 结论 / 评审人署名 / 日期
  必须由人工评审人填写，未签署的 ADR 不得作为实现判据。
- **《证据策略》**（`docs/architecture/evidence-policy.md`）：
  证据等级 EV-1..EV-5、来源分级 S0..S4（与 `TrustLevel` 一一对应）、
  完整性校验五步、完成判定边界；登记 5 项实测实现差距（摘要未重算、
  判定读取自报 `trust_level`、`INCONCLUSIVE` 不可达等）。
- **《版本兼容与迁移策略》**（`docs/architecture/versioning-and-migration-policy.md`）：
  覆盖 ENG-001 §15 的八个版本对象，执行期 Pin Set、迁移报告 9 项必备字段、
  兼容性判定矩阵与 CI 门禁挂钩；登记 4 项实现差距。

### 本轮新增（ABE-CV-02-FU：Backend 往返等价性缺口修复）

ABE-CV-02 基线暴露的 10 条未声明缺口逐条变成**已修复**或**显式声明**
（`docs/reports/backend-semantic-losses.md` 的「观测缺口」不再出现「未声明」）。

- **AST 扩展**（`abe-model::ast`，向后兼容：新字段都有 `serde` 默认值）：
  `StateNode.kind`（精确 `StateKind`，`None` 表示只恢复两位）、
  `TransitionNode.action_refs`（IR 动作标识）、`ModelAst.participants`
  （参与者声明）；`ModelNodeKind` 增加 `Participant`。
- **MSC**：消息行改带 IR 标识（`message MSG-001 agent => tool : READ_REQUEST`），
  解析后 `node_id` / `ir_element_ref` 就是 `MSG-*`，同名消息不再合并；
  参与者声明进入 AST（标识 + 显示名 + 声明顺序）。描述符不再声明支持
  `states` / `transitions`（改列 `unsupported_features`），并声明
  「IR states, transitions and actions are not represented in the MSC subset」。
- **SDL**：`transition` 行带 IR 转换标识；解析器把 `[guard("…"), action(…)]`
  效果后缀与触发事件分离，恢复 `guard` / `action_refs` / 转换标识；
  状态行按六种 `StateKind` 恢复（不再压成 initial/terminal 两位）；
  描述符补 `RoundTrip` 能力，并声明「state display names are not preserved」。
  SDL 的解析器从 `generator.rs` 拆到 `parser.rs`（与 MSC / BPMN 同构）。
- **BPMN**：状态以流程节点承载（`startEvent` / `endEvent` /
  `intermediateCatchEvent`，`abe:irElementRef kind="state" stateKind=…`），
  每条 IR 转换（含不在 `workflows[].transition_refs` 中的 TR-007 / TR-008）生成
  一条 `<sequenceFlow>`，端点就是源 / 目标状态节点；`<abe:irTransition>` 恢复
  转换标识 / IR 状态端点 / 动作引用，守卫用标准 `<conditionExpression>` 承载。
  原先「触发动作 / 进入目标状态首个动作」的启发式端点推导被删除。
  描述符补 `states` 支持，守卫损失改为「task 不按工作流排序」的显式声明。
- **语义损失变化（ABE-ENG-001 §14）**：
  - MSC 由 2 条增至 3 条（新增「states/transitions/actions 不承载」），
    其余不变；
  - SDL 由 2 条增至 3 条（新增 state 显示名不保留），并新增 `RoundTrip` 能力；
  - BPMN 仍为 2 条，但**守卫不再计入损失**（`conditionExpression` 承载），
    改为声明「BPMN task 不按工作流排序」。
- **往返契约**：`contract_for` 的比较维度只增不减（MSC 增加 `participants`、
  消息比较 `MSG-*`；SDL 转换比较 `id` / `trigger` / `guard` / `action_refs`、
  状态比较 `kind`；BPMN 增加 `states` 与 `transitions`），并新增
  `compared_contract_never_shrinks_below_the_abe_cv_02_baseline` 钉住基线维度。
  新增守卫 / 动作引用 / 状态种类的内联 IR 用例与逐缺口敏感性用例。
- **基线**：`fixtures/golden/{msc,sdl,bpmn}.golden` 与 `manifest.json` 按新生成器
  重新生成；`docs/reports/backend-semantic-losses.md` 同步重新生成。
- **依赖调整**：`abe-backend-bpmn` 的 `abe-domain` 从 `[dev-dependencies]` 移入
  `[dependencies]`（状态节点需要 `StateKind`，与 `abe-model` 的既有依赖方向一致）；
  不引入新 crate。

### 本轮新增（E6 场景 B / C 示例落地）

- **`examples/research-agent`（PoC 场景 B）**：`canonical-ir.json` 建模「分解研究任务 →
  并行检索两条独立来源 → 汇总 → 冲突处理」：`DECOMPOSING` 同时分叉到
  `SEARCHING_PRIMARY` / `SEARCHING_SECONDARY`，两条分支汇合到 `AGGREGATING`；
  检测到冲突时进入等待态 `CONFLICT_REVIEW`，由人工决议后才允许 `PUBLISHING`。
  分支超时策略明确写为「记录 `UNKNOWN_OUTCOME` 继续，不自动重试」。附带
  `requirements/requirements.yaml` 与三类轨迹 fixture（`success` / `conflict` /
  `unknown-outcome`），证据要求绑定 `producer_kind` + `source`（主索引 / 独立存档）。
- **`examples/durable-toolcall`（PoC 场景 C）**：`canonical-ir.json` 建模外部调用、
  进程崩溃、恢复后识别 `UNKNOWN_OUTCOME` 并对账。`invoke_external_system` 的
  `retry_class` 为 `unknown_outcome`，超时策略写明「never retry automatically」；
  重新派发只允许从 `RECONCILING` 触发且必须复用同一幂等键（`idempotent_only`）；
  对账不可得时升级到 `MANUAL_REVIEW`。不变量 P4 同时写进 `constraints`（`CON-D1`）
  与 `requirements/requirements.yaml`。附带 `success` / `unknown-outcome` 两类轨迹 fixture。
- **新增验收测试** `crates/abe-cli/tests/example_packs.rs`（9 个用例）：
  - 两个示例的 IR 走与 `abe validate` 相同的 schema + 语义路径，必须 0 诊断；
  - scenario B 的并行分叉 / 汇合 / 冲突等待态与交互场景断言；
  - scenario C 的 `retry_class = unknown_outcome`、超时策略「never retry」、
    重新派发仅限 `RECONCILING`、分类被编译进 Runtime Contract 的
    `retry_and_timeout_policies`，以及 P4 不变量存在；
  - 四个正向 / 未决轨迹用 IR 编译出的契约 + 目录载荷仓库做符合性检查：
    `success` / `conflict` → `CONFORMANT`，`unknown-outcome` → `PARTIAL`
    （缺 `EV-EXTERNAL-RESULT` / `EV-SOURCES-SECONDARY` 的 `ABE-CONF-010`），
    且轨迹里没有第二次外部调用（P4 在轨迹层面也成立）；
  - 每个 fixture 均带 `payloads/`，`assurance_note` 不得出现 `NOT re-verified`。

### 本轮补强（ABE-CV-02-FU 跟进：子集版本号与 BPMN `workflows` 声明一致性）

收口 QA 独立复审 `t_7676d840` 的 QA-R2-003 / QA-R2-004 两处「声明 vs 实测」残留。

- **缺陷 A（QA-R2-003）：子集语言版本随文法升版。** MSC / SDL 的写出形态在同一批
  改动里新增了**必选**标识记号（MSC `message <MSG-ID> …`、SDL `transition <TR-ID> …`），
  两个 `supported_language_version` 却仍停在 `0.1.0`。实测：0.1.0 时代的 MSC 读取器
  解析新版产物会把关键字 `message` 当作发送方（`sender=message`、`receiver=tool`、
  0 条诊断）—— 静默误读。故 MSC / SDL 的子集版本升到 `0.2.0`：
  **0.1.0 读取器无法正确解析 0.2.0 产物；0.2.0 读取器仍接受 0.1.0 形态**
  （读侧兼容、写侧不兼容）。MSC 的误读有实测（`sender=message`）；SDL 的 0.1.0 时代
  读取器（`2a15b37:crates/abe-backend-sdl/src/generator.rs:156` 的
  `ModelBackend::parse`）对 0.1.0 形态产物 `RESULT ok`（`states=8` / `transitions=8` /
  0 条诊断），对 0.2.0 产物返回 `Err` + 8 条 `ABE-PARSE` error
  （`invalid SDL transition identifier`，13–20 行）—— **明确拒绝**，不是误读、也不是
  忽略；故 0.2.0 产物必须配 0.2.0 读取器，该结论为实测而非按文法推理。口径逐条写入
  `docs/reports/backend-semantic-losses.md` §2.1（写出 / 读取器仍接受的旧形态 /
  旧版读取器处理新版产物），并由
  `subset_language_versions_match_report_and_writer` 与
  `subset_language_readers_accept_previous_versions` 钉住（旧形态是否可读是实测，
  不是声称）。BPMN 的**产物结构**在父卡已变（新增 `startEvent` / `intermediateCatchEvent` /
  `endEvent` 状态节点与 `<abe:irElementRef kind="state">`、`<abe:irTransition>`；`abe` 扩展
  命名空间未变）：0.1.0 读取器对这些新元素是**忽略**而不是误读（实测 `activities=5` /
  `states=0` / `transitions=0` / 0 条诊断）—— 静默降级（状态机读成空），不是误读；
  按本表口径 bpmn 仍为 `0.1.0`，代价是旧读取器读不到状态机。
- **缺陷 B（QA-R2-004）：BPMN `workflows` 声明补齐损失。** `supported_ir_features`
  仍声明 `workflows`（全部 IR 转换都被投影为顺序流），但 `workflows[]` 的分组成员关系
  （工作流标识 / 名称 / `transition_refs` 分组）在生成物与 `ModelAst` 中都没有承载，
  而 `known_semantic_losses` 只声明了 action ordering。新增逐字声明
  「IR workflow membership (`workflows[].transition_refs`) is not represented in the
  BPMN subset」，并同步进观测缺口 `workflow membership`（报告 §5.3）。
  BPMN 声明损失由 2 条增至 3 条：这是**既有未声明缺口的显式化**——BPMN 生成物字节不变
  （`bpmn.golden` 无 diff），实际语义损失没有新增，本卡不改 `backend_version`。口径说明：
  《版本兼容与迁移策略》（`docs/architecture/versioning-and-migration-policy.md`，main 上由
  `44fd494` 引入；本分支基点尚无该文件，合并后解析）§3.5 /
  §6 把「改变语义损失声明」列为 Backend 的 major 变更（需迁移报告），而本仓
  `backend_version` 直接取自 crate 版本、未与损失声明联动（同文档 GAP-VER-02，处置为
  「另行开卡」）：该联动缺口保持**显式未闭环**，本卡范围内只对齐「声明 vs 实测」，
  不擅自改 crate 版本。
- **基线**：`fixtures/golden/{msc,sdl}.golden` 的 `subset` 头部与
  `fixtures/golden/manifest.json` 的摘要按 `0.2.0` 重新生成；
  `docs/reports/backend-semantic-losses.md` 用 `ABE_UPDATE_REPORT=1` 重新生成。
  BPMN 生成物字节不变（`bpmn.golden` 无 diff）。

### 本轮补齐（ABE-TEST-02：零测试 crate 的直接测试）

四个 crate（`abe-compiler` / `abe-domain` / `abe-transform` / `abe-project`）此前只有
架构测试的**依赖方向**校验、没有直接行为测试。本轮补齐 **49 条**直接测试，
workspace 用例数 495 → **544**：

- **`abe-compiler`（25 条）**：`CompilationGate::evaluate` 的 fail-closed 判定
  （`Some(false)` ⇒ Deny；`None` + `require_validation_passed` ⇒ Deny；
  `None` 下 `require_reports` 两个分支；blocking / warning 诊断；每条 Deny 的理由逐字断言）+
  `compile` 产出（`source_ir_digest` 随 IR 内容变化、六种 `StateKind` 的
  `(initial, terminal)` 投影、守卫驱动的语义损失 `affected_elements`、动作约束的源状态绑定、
  capability / retry / timeout 投影、禁止类约束、未绑定 `producer_kind` 不补默认值、
  缺验证/验证失败/阻断诊断三条拒绝路径、IR 缺必需字段时的解析失败）。
- **缺陷修复**：`CompilationGate` 在 `require_reports && validation_passed.is_none()`
  时只置 `blocking`、**不 push reason**，返回 `(Deny, [])` —— 拒绝却无可定位理由
  （违反 ABE-ENG-001 §10 与本卡 AC）。补一行理由文本
  `validation reports are missing (require_reports)`，**Allow/Deny 判定语义不变**；
  由 `missing_reports_alone_denies_with_non_empty_reason` 覆盖，并以「回退该行 ⇒ 用例变红」
  反证（`mutation3`）。
- **`abe-domain`（11 条）**：`StateKind` 六值终态集合（穷举）、`(initial, terminal)`
  布尔投影把三个终态塌缩为一（显式钉住已知降级损失）、serde snake_case 往返、
  `BehaviorState` 相等包含 `kind`、`TransitionGuard` 透明字符串、`RiskClass` 全序、
  `as_str()` 与 serde 名一致、`BehaviorAction` 默认 `retry_class = never`（fail-closed 默认值）。
- **`abe-transform`（6 条）**：`MappingType` 损失分类、`has_semantic_loss()` 的两个判定分支、
  假设去重保序、清单/规则集 serde 形态、规则按 id 精确查找、规则顺序与版本原样保留。
- **`abe-project`（7 条）**：manifest YAML 无损往返、缺必需字段解析失败、
  `RequiredCheck` snake_case、未声明后端路径不写成 `null`、产物图按 id 索引/覆盖、
  `downstream_of` 递归收集且不混入无关节点、`derived_from` 成环时终止且不重复。
- **敏感性证据**：对 `gate.rs` 的两条定向变异（① `require_validation_passed` 取反
  ② 删除 `Some(false)` 的 `blocking = true`）分别使 5 条 / 2 条用例变红，
  `git checkout --` 还原后复绿且 `sha256` 与提交版本逐字节一致；另对
  `abe-domain::StateKind::is_terminal` 做一次变异（把 `Waiting` 也算终态），2 条 domain 用例变红。
- **未改语义**：`compiler.rs` 两条 `cannot be traced back to the IR` 诊断在当前派生方式下
  不可达（防御性代码），未改；`abe-domain` 的降级损失只被测试钉住，未被「修复」。

### 本轮新增（ABE-GOV-02：IR Schema 兼容性报告机制与发布门禁）

旧 `ir-schema-compatibility` job 只做「报告文件是否存在」检查，且只在 PR 标题含
`[schema]` 时运行；旧 `release-artifacts` 的 `cargo cyclonedx --workspace` 与上传
`target/*.cdx.json` 既不成立也匹配不到产物。本轮把这三点改成实质校验：

- **兼容性比对引擎**：`abe-schema::compat` 把两份 JSON Schema 展开成
  「字段路径 → 结构约束」表再做集合差，产出新增 / 删除 / 变更三类清单与破坏性判定
  （删除字段、改类型、收紧必填 / 枚举 / pattern / 长度上下界 ⇒ 破坏）。
- **CLI**：`abe schema compatibility-report`（基线可用 `--baseline-ref <git-ref>`
  取可复现来源，或 `--baseline <path>`；产出 JSON + Markdown）与
  `abe schema check-compatibility-report`（门禁：破坏性变更必失败；报告漏项 /
  过期项 / 结论不一致 / Markdown 缺字段一律失败）。
- **报告**：`docs/specifications/ir-schema-compatibility-report.{json,md}` 由工具生成
  （当前 main 与分支 Schema 无结构差异，故三类清单为空，门禁通过）。
- **CI 门禁**：`ir-schema-compatibility` 去掉 PR 标题条件（无条件执行）、`fetch-depth: 0`
  取 base 提交，用工具重算实际差异后再解析已提交报告逐项比对；破坏性变更、
  报告漏项 / 过期项 / 结论不一致一律失败。实测反证：把 Schema 的
  `agent_definition.description` 真删掉后，该 job 的两条命令分别输出
  `removed=1 breaking=true` 与 `::error::破坏性变更必须失败…`，退出码 1。
- **发布产物**：`cargo cyclonedx` 没有 `--workspace` 子命令（实测
  `error: unexpected argument '--workspace' found`，退出码 2），默认即按 workspace
  逐包产出且落在**包目录**。CI 改为 `cargo cyclonedx --format json --spec-version 1.5`
  → `crates/<pkg>/<pkg>.cdx.json`（实测 22 份，与 `cargo metadata` 的 22 个包一致），
  收口到 `dist/` 后断言份数等于 workspace 包数、逐份校验 `bomFormat=CycloneDX`
  与 `specVersion=1.5`；`sha256sum target/release/abe > dist/abe.sha256` 后
  `sha256sum -c` 现场回验，`upload-artifact` 的 `target/release/abe` + `dist/`
  与产物路径一致。
- **自测夹具与报告样本**：`fixtures/schema-compatibility/next/canonical-ir.schema.json`
  （假想 v0.2，同时含新增 / 删除 / 兼容变更 / 破坏性变更）让三类清单都有真实内容；
  `expected-report.{json,md}` 是工具对其产出的**逐字节样本**（新增 1 / 删除 1 /
  变更 2、`breaking=true`），由测试重新生成并比对，样本过期即失败。确定性另由
  「同一对 Schema 两次运行输出逐字节一致」的单元 + CLI 测试钉住。

### 已知限制

- 外部形式化工具（TLC / Alloy Analyzer）已**锁版并登记摘要**
  （TLC 1.7.4 / sha1 `bee4a54f…`；Alloy 6.2.0 / 上游未公布摘要 ⇒ 显式 `null` + 失败关闭），
  版本由 `tools/*/tool.lock.json` 经 `include_str!` 内嵌提供，代码中不再有 `"pinned"` 字面量。
  当前审计快照中，TLA+ / Alloy CI 检查 Job 已执行并通过；但这只证明该次 CI
  所覆盖的任务执行成功，不代表所有声明性质均已编码、检查，也不代表工具工件完整性
  与可复现性问题已全部关闭。未编码性质、缺失工件、工具不可用、执行失败或结果无法
  判定时，相关结论仍必须保持 UNKNOWN 或非通过状态。CI Job 的 PASS 不得扩大解释
  为全部形式化性质均已验证。
- 跨模型规则引擎已落地 ABE-ARCH-001 §9 的全部 10 条规则
  （CV-001…CV-010，`crates/abe-validator/src/cross_model.rs`）。但
  CV-005 / CV-006 / CV-007 / CV-008 所需的 Petri / DMN / TLA+ / UPPAAL 视图
  必须由上层（L5+）在完成投影后填充；`abe cross-check` 未提供对应视图时
  这些规则只能报「视图缺失」，不能声称已覆盖。CLI 传入的 runtime 事件与
  证据目前仍是空输入。
- 跨模型规则的结论是「映射与覆盖」判定，不构成形式化验证结论；
  `crates/abe-validator/src/cross_model.rs` 明确本层不调用外部形式化工具，
  形式化性质仍需 Verifier 产出（工具不可用时为 `UNKNOWN`）。
- `research-agent` 与 `durable-toolcall` 示例已落地（见上节），但仍是**样例资产**：
  没有 HTN/PDDL 规划器（`tasks.subtask_refs` 只是声明），也不经过参考 Runtime
  真实执行——轨迹 fixture 是手写的合法轨迹，用于符合性检查，不是 Runtime 产物。
- integrations/ 已包含通用 Collector / Adapter 基础组件、接入契约与样例；
  但尚未完成 Hermes / Codex / Claude 等真实第三方 Runtime Hook / Adapter 的端到端验收。
  enforced_features 等能力声明不能代替真实派发路径上的拦截、事件关联与负向拒绝证据；
  在形成可复跑的真实 Runtime 证据前，不得宣称第三方 Runtime 已集成或受到 ABE 强制。
- `prohibited_behaviors` 与 `retry_and_timeout_policies` 在契约里有字段，但
  `abe-conformance` 与参考 Runtime 都**没有**对应的强制执行点；把样例判为 `CONFORMANT`
  不构成「禁止行为已被检查」的证据。
- Runtime 动态视图的恢复过程只能从 `attempt_id` 变化推断：参考 Runtime 当前
  始终写入 `attempt_id = None`，也不产生 checkpoint 事件，因此对参考 Runtime 的
  真实执行，`recovery` 视图会明确显示「未观察到恢复边界」。checkpoint 内容、
  工具输入输出与参与者身份同样不在 `RuntimeEvent` 契约内，视图已在
  `known_semantic_losses` 中逐条声明，不得据此声称已展示完整恢复过程。

- 证据要求的生产者绑定只校验**声明的身份**（`producer_kind` / `producer` /
  `source_ref`），不做签名与身份认证：伪造自报名的信封仍可能满足要求，
  需 ABE-ADR-008 的签名 / 校验机制补足。
- `fixtures/{invalid,warnings,cross-model}` 下的 IR 样例尚未声明
  `evidence_requirements[].producer_kind`；这些样例不参与符合性证据匹配，
  若被 `abe conformance` 使用，其证据要求按「不可满足」处理（fail-closed）。
