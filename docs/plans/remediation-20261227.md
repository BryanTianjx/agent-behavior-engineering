# ABE 主线整改计划（基于 2026-12-27 全面 Code Review）

状态：【ARCHIVED 已归档】全部 16 项任务（T1–T16）均已完成并本地 commit，未 push。见 git log 76179e9b…e09ac08e。
审计基准：main @ 6865e972（本地与 github/main 已分支，未推送）
宪法：`CONTRIBUTING.md`（项目不可协商原则，见下文“宪法检查”）

## 一、目标、非目标、假设

### 目标（Goal beyond the request）

请求本身是“按评审建议整改”。该计划指向的真实结果是：**main 分支的全部质量门禁在 Linux 上可复现通过，信任/溯源层对生产者自陈 fail-closed，且真实第三方 Runtime（Hermes）端到端集成有可执行的集成测试骨架**。达到此结果后，项目方可推进 R2 Production Candidate（Issue #113 的独立验收仍在 Phase 3）。

### 非目标（Non-goals）

- 不新增 Crate、Backend 或基础设施（评审明确：当前更要把已有架构转化为可独立复核的证据，而非扩张）。
- 不重新设计 Storage（方向正确，只做跨平台验收与错误映射）。
- 不把 Reference Runtime 测试当作第三方 Runtime 集成证据（TLA+/Alloy 工具运行 ≠ 性质已编码 ≠ 真实模型满足，五件事严格区分）。
- 不合并四个 Dependabot PR，直到主线门禁恢复后再逐个验证。
- 不自动触发 git commit/push/release：每批完成后仅在本地提交，是否推送由你决定。

### 已知事实（Known facts）

- `cargo fmt --all --check` 失败于 `crates/abe-conformance/src/test_support.rs`（附近第 52 行）。
- Windows clippy 两处未使用变量：`crates/abe-storage/src/sqlite_index.rs` 第 77 行 `file_name`、第 87 行 `parent`（`#[cfg_attr(... allow(unused_variables))]` 在 clippy 下未生效）。
- `.github/workflows/ci.yml` mutation-testing 步骤使用 `${github.event_name}`（坏替换），导致整个步骤不执行，没有突变报告。
- `negative_mount_boundary_inside_the_project_is_refused` 依赖 `unshare --map-root-user --mount`；Runner 无用户命名空间权限时应打印跳出标记并干净退出，不能把未执行当 PASS。
- `negative_symlinked_storage_root_is_refused` 在 Windows 上得到 `io error: cannot open storage root`，而非稳定诊断码 `ABE-STOR-004`。
- `ConformanceEngine::new()` 默认 `verifier: None, strict_no_verifier: false`；`TrustPolicy::unverified_policy_level(ProducerKind::Runtime)` 直接给 `RuntimeObserved`，生产者自称 `producer_kind=runtime` 即可获高等级，存在误用风险。
- `Verifier::new(ring)` 默认 `InMemoryReplayGuard`（24h TTL），服务重启后重放记录丢失，不满足跨重启持久化重放防护。
- `RuntimeEventCollector::new()` 时钟读取失败回退为 `"1970-01-01T00:00:00Z"`，且事件直接 `clock_source: Some("system")`，未区分发生时间/采集时间/持久化时间，未用明确错误状态表示时钟不可用。

## 二、宪法检查（对 CONTRIBUTING.md 每条 MUST）

| # | 原则（MUST） | 计划是否触及 | 结论 |
|---|---|---|---|
| 1 | Canonical IR 是唯一权威语义来源；后端/视图不得重定义 IR 语义 | 未新增后端，不改 IR 语义 | 满足 |
| 2 | Domain/IR crate 不得依赖 API、Storage、具体后端或外部 CLI | 仅改既有 crate 内部 | 满足 |
| 3 | Runtime 独立性：ABE 只建模/验证/编译，连接的 Runtime 拥有执行和强制；适配器/采集器只负责事件捕获 | T15 明确区分参考运行时与 Hermes 第三方运行时 | 满足 |
| 4 | 变换必须声明映射种类、假设、不支持构造与语义损失 | 依赖升级（quick-xml）在 T7 中记录 API 兼容性影响 | 满足 |
| 5 | Fail closed：缺失报告/无效证据/不支持状态/UNKNOWN/TIMEOUT/工具错误不得视为成功 | T4/T5/T8/T10/T11 均按 fail-closed 改 | 满足 |
| 6 | 信任由独立评估：生产者自陈信任等级不是证明，消费者侧验证与 Trust Policy 决定有效信任 | T8（默认严格）、T9（生产者自称上限测试） | 满足 |
| 7 | 架构变更需 ADR 与评审 | 本计划不改冻结边界/规范语义，无需新 ADR | 满足 |

**宪法结论：** 计划与全部 MUST 一致，无冲突；无需修宪。

## 三、任务分解（每项单一动作，有可检查的 done check）

### Phase 1 — 恢复主线工程质量（最高优先级，CI 门禁）

**T1 — 修复 Rustfmt（test_support.rs）**
- 写文件：`crates/abe-conformance/src/test_support.rs`
- 依赖：无
- Done check：`cargo fmt --all --check` 退出码 0；`git diff --stat` 仅此文件变更。

**T2 — 修复 Windows Clippy 未使用变量（sqlite_index.rs）**
- 写文件：`crates/abe-storage/src/sqlite_index.rs`
- 依赖：无
- Done check：`file_name`/`parent` 在非 Linux 路径下不再产生 unused-variable（`#[allow(unused_variables)]` 作用域正确，或按平台条件编译避免计算）；Linux 上 `cargo clippy --workspace --all-targets -- -D warnings` 退出码 0。（Windows 目标无法在本地编译，以 Linux clippy + 代码复核为证据。）

**T3 — 修复 Mutation Testing shell 插值（ci.yml）**
- 写文件：`.github/workflows/ci.yml`
- 依赖：无
- Done check：`bash -n .github/workflows/ci.yml` 语法合法；不再出现 `${github.event_name}` 这种 Shell 直接插值；改为 `env: EVENT_NAME: ${{ github.event_name }}` 并由 Shell 读取 `$EVENT_NAME`；mutation 测试步骤在非 pull_request/push 事件下按 `Report mutation gate scope` 步骤退出 1，不静默跳过。

**T4 — Linux Mount Namespace 测试按权限优雅跳过（confinement_boundaries.rs）**
- 写文件：`crates/abe-storage/tests/confinement_boundaries.rs`
- 依赖：无
- Done check：`cargo test -p abe-storage --test path_security` 运行结束；`unshare` 不可用时 `negative_mount_boundary_inside_the_project_is_refused` 打印 `{SKIP_MARKER}` 并正常返回，不报 `Operation not permitted` 失败；有权限时按原逻辑执行。

**T5 — Windows 存储根错误映射为稳定诊断码 ABE-STOR-004**
- 写文件：`crates/abe-storage/src/`（符号链接根拒绝处的错误映射位置）
- 依赖：无
- Done check：符号链接根场景返回的错误包含 `ABE-STOR-004` 且不写入项目目录；Linux 测试套件不受影响；`cargo test -p abe-storage --locked` 退出码 0。

**T6 — 本地重跑完整质量门禁**
- 不写代码（验证任务）
- 依赖：T1–T5
- Done check：`cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo build --workspace --locked`、`cargo test --workspace --locked` 均退出码 0。

**T7 — 验证四个 Dependabot 更新（不合并，逐个确认）**
- 涉及文件：`Cargo.toml` / `Cargo.lock`（仅在确认后写）
- 依赖：T6
- Done check：thiserror/tokio/jsonschema/quick-xml 各分支在本地 `cargo build --locked` + `cargo test -p <受影响crate>` 通过；jsonschema/quick-xml 重点回归 BPMN 解析；形成“合并 / 暂缓”的书面决策记录，不默认合并。

### Phase 2 — Trust & Provenance 保证（P0/P1）

**T8 — ConformanceEngine 默认改为严格无验证器模式**
- 写文件：`crates/abe-conformance/src/report.rs`
- 依赖：T6
- Done check：`ConformanceEngine::new()` 的 `strict_no_verifier == true`；`strict_no_verifier()` 与 `with_verifier()` 仍可显式覆盖；新增单元测试：生产者自称 `producer_kind=Runtime, trust_level=RuntimeObserved`、无 Consumer Receipt 时，有效信任上限不超过 `SelfReported`/被 `Unverified`；`cargo test -p abe-conformance` 通过。

**T9 — 生产者自称 Runtime 身份不得提权（负向测试）**
- 写文件：`crates/abe-evidence/src/trust.rs`（新增单元测试）
- 依赖：T8
- Done check：`ProducerKind::Runtime` + `VerificationStatus::Verified` + 高自陈等级，`effective_trust`（无 receipt）上限为 `SelfReported`；`is_trust_escalation` 为 true；`cargo test -p abe-evidence` 通过。

**T10 — 持久化 ReplayGuard（SQLite，跨重启）**
- 写文件：`crates/abe-evidence/src/verification.rs`（新增 `SqliteReplayGuard`、复合键 `(execution_id, tool_call_id, evidence_id)`、原子查重写入、TTL/清理；`Verifier` 新增持久化重放守卫构造入口）
- 依赖：T8
- Done check：`cargo test -p abe-evidence` 通过；新增“重启后重放测试”：同一 `ReplayKey` 用两个独立 `Verifier` 实例（模拟重启）先 `check_and_insert` 成功，第二次实例再插入同一键返回 false（被拒）；定义 TTL、清理、并发、恢复语义并在文档/注释中说明。

**T11 — Clock Source 与时间语义整改**
- 写文件：`crates/abe-conformance/src/collector.rs`、`crates/abe-conformance/src/trace.rs`
- 依赖：T6
- Done check：区分 `event_time`（发生时间）/`observed_at`（采集时间）/`persisted_at`（持久化时间）；`clock_source` 作为真实采集元数据而非固定 `"system"`；时钟不可用使用明确错误状态，不再回退 `"1970-01-01T00:00:00Z"`；新增时间回拨、时钟偏差、事件乱序测试；`cargo test -p abe-conformance` 通过。

**T12 — 独立复核 Evidence Trust（消费者侧）**
- 写文件：`docs/audits/`（独立复核报告）+ 如发现代码缺口则对应修复
- 依赖：T8–T11
- Done check：出具《Evidence Trust 独立复核报告》，签名/撤销/过期/ receipt 绑定四维均被消费者侧独立验证，生产者自陈字段不能提权；代码缺口若有，形成后续修复任务。

**T13 — 多 ToolCall 事件关联与 Provenance 验证**
- 写文件：`crates/abe-conformance/src/provenance.rs`（测试）
- 依赖：T6
- Done check：新增单元/集成测试，同一 `execution_id` 下多个 `tool_call_id` 的 begin/complete/fail 被正确关联、不跨执行串溯；Provenance 链对多 ToolCall 场景 verdict 正确；`cargo test -p abe-conformance` 通过。

**T14 — Durable Execution 独立复核**
- 写文件：`docs/audits/`（独立复核报告）
- 依赖：T6
- Done check：出具《Durable Execution 独立复核报告》，覆盖状态机转移安全、幂等键 `(instance_id, contract_id, tool_call_id)`、不确定副作用恢复；不将参考实现能力误读为第三方 Runtime 保证。

### Phase 3 — 真实第三方 Runtime 集成（Production 阻塞，Issue #113）

**T15 — Hermes 作为首个真实 Runtime 的端到端集成测试骨架**
- 写文件：`tests/integration/` 或 `crates/abe-conformance/tests/`（新增 Hermes E2E 测试文件）；必要时写文档说明 Hermes 版本/配置
- 依赖：T8–T11
- Done check：集成测试编译通过；涵盖真实 ToolCall 派发与结果采集、禁止动作实际阻断、多 ToolCall 事件关联、Evidence 签名与 Consumer 验证、事件丢失/重复/乱序/重放；**真实运行受限于 Hermes 凭据/访问权限** — 若本地无 Hermes 可用，该任务以“骨架编译通过 + 实际运行阻塞于 Hermes 凭据（需你提供或开通）”结案，不虚构运行结果。

### 关闭门（Closing gate — 由未执行构建的审查者/你复核）

**T16 — 关闭验证门（role: verify）**
- 不写代码（运行全部真实验证命令）
- 依赖：T1–T15
- Done check：再次执行 `cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo build --workspace --locked`、`cargo test --workspace --locked` 全部退出码 0；所有 done check 证据归档；若审查不干净，新增修复任务并重跑门，最多两轮修复，之后公开未决发现项。

## 四、验收标准（Acceptance Criteria）

1. `cargo fmt --all --check` / `cargo clippy --workspace --all-targets -- -D warnings` / `cargo build --workspace --locked` / `cargo test --workspace --locked` 在 Linux 上全部通过，且有命令输出作为证据。
2. Mutation Testing 工作流真正执行并生成突变报告（不再因 shell 插值静默不执行）。
3. `ConformanceEngine::new()` 默认 fail-closed（严格无验证器）；生产者自称 `producer_kind=runtime` 且无 Consumer Receipt 时不能获 `RuntimeObserved`。
4. 重放守卫支持持久化（SQLite），同一 `(execution_id, tool_call_id, evidence_id)` 跨重启后被拒。
5. 时钟不可用不再伪造 `"1970-01-01T00:00:00Z"`；事件时间三概念分明。
6. Windows 存储根符号链接拒绝携带稳定诊断码 `ABE-STOR-004`；Linux mount namespace 测试无权限时干净跳出。
7. 四个 Dependabot 更新在主线门禁恢复后各自验证并记录合并/暂缓决策。
8. 出具 Evidence Trust 与 Durable Execution 独立复核报告。
9. Hermes 第三方 Runtime E2E 测试骨架编译通过；实际端到端运行阻塞于 Hermes 凭据，如有则执行并出具 Assurance Bundle。

## 五、验证策略（Verification Strategy）

每个代码任务的 done check 都通过**外部裁判**完成：`cargo fmt`、`cargo clippy`、`cargo build/test`（Linux 可运行）、`git diff`、单元测试断言；Windows 目标因本地无法编译，以代码复核 + Linux 侧等价检查为证据，明确标注“不能在本地运行 Windows CI”。没有外部裁判的步骤记为证据缺口（本计划中 T15 的真实 Hermes 运行即为条件性证据缺口，需 Hermes 凭据后补齐）。

## 六、Review Focus（未由计划测试覆盖的输入/失效模式，最多 5 条）

1. 外部调用方直接使用 `ConformanceEngine::new()`（默认）对生产者自陈 `producer_kind=Runtime`、`trust_level=RuntimeObserved`、无 Consumer Receipt 的证据做 conformance —— 预期 `Unverified`/fail-closed；仅 CLI 路径当前显式用 `strict_no_verifier()`，库默认路径的负向测试由 **T8** 补齐。
2. 同一 `(execution_id, tool_call_id, evidence_id)` 在 Verifier 实例丢弃/进程重启后重新提交 —— 预期被持久化 ReplayGuard 拒绝；由 **T10** 的重启重放测试覆盖。
3. 采集器时钟不可用 —— 预期明确错误状态，绝不出现 `"1970-01-01T00:00:00Z"`；由 **T11** 覆盖。
4. `github.event_name` 缺失（如 `workflow_dispatch`） —— 预期 mutation 任务 fail-closed、不静默跳过；由 **T3** 的 scope-report 步骤（退出码 1）覆盖。
5. 检查完成：除上述已落入对应任务的测试外，未发现额外完全无测试的失效模式；若复审时发现新项，按“最多两轮修复”进入后续修复任务。

## 七、交付与提交方式

- 每批完成一个任务或一组相关任务后，在本地 `git commit`（类型 `fix`/`chore`/`test`，遵循 `CONTRIBUTING.md` §7 格式，**不 push**，不触发 release）。
- 提交前每批再运行一次该批相关的 done check，确保不引入回归。
- 所有任务完成并通过 T16 关闭门后，向你汇总全部提交 SHA、运行证据与未决项，再由你决定是否 push / 创建 PR。

---

**计划已写完，尚未执行任何代码改动。请按以下选项之一回复：**

- **接受（Recommended）**：我开始按 Phase 1 → Phase 2 → Phase 3 逐批实现，每批本地 commit，完成后汇总并等待你决定是否 push。
- **部分接受**：只执行 Phase 1（恢复 CI 门禁），其余阶段后续再定。
- **拒绝/修改**：指出需要调整的任务、范围或做法，我重新写计划。

（如不回复，计划保持“未接受”，我不启动任何代码改动，也不提交。）
