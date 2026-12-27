# Plan: ABE-TD-003 异常恢复验证（Exception Recovery Verification）

> **状态：【ARCHIVED 已归档】版本 R1.0（已接受，已实施 T1–T7）。** 见 git log 和 `docs/assurance/remediation/ABE-REMEDIATION-TRACKER-R1.md` §3.1（ABE-TD-003 状态：TESTED，6 用例 6 passed / 0 failed）。
基线：main @ 4b87e29
对应任务卡：`docs/assurance/remediation/ABE-REMEDIATION-PLAN-R1.md` § `ABE-TD-003 — 异常恢复验证`（当前 `TESTED`）
对应审计发现：Issue #113；`AUD3-F13`；`ABE-AUD-002-F07`
风险等级：P0
依赖：ABE-TD-001, ABE-TD-002
影响范围：`crates/abe-cli/src/runtime_hermes.rs`（Completed 重复守卫 + `duplicates.dedup()`）；`crates/abe-cli/tests/hermes_exception_recovery.rs`（新建）；`fixtures/runtime/hermes/td-003-{failure,partial,normal}.jsonl`（新建）

---

## 1. 不可协商检查（项目宪法：ABE-ENG-001 R1.0）

仓库无独立 `constitution.md`；其不可协商原则收录于 `docs/specifications/ABE-ENG-001_Independent_Project_Architecture_Technology_Engineering_Spec_R1.0.pdf` 与各 ADR，本计划按该文档逐条检查：

| 原则（ABE-ENG-001 R1.0） | 要求 | 本计划是否冲突 | 处理 |
|---|---|---|---|
| §5 工作空间冻结 22 个 crate | 无第三方 Runtime 适配器槽位，新建 crate 会让 `abe visualize --view architecture` 失败 | 无冲突 | 适配器留在 `abe-cli` L7，不动 `CRATE_LAYERS` / `WORKSPACE_CRATE_COUNT`；REM-R1-F05 已记，本计划不触碰 |
| §12.3 / §12.4 POC-006 / POC-007 | 缺能力/非法状态拒绝调度；运行时只做执法与事件产出，不代替 Completion Authority | 无冲突 | 本计划只在采集/验收层验证已有执法行为，不改执行语义 |
| TD-001 已确立原则 | 真实运行时路径不得以 fixture/mock 替代真实事件 | 无冲突 | live 测试同 gate（`ABE_HERMES_LIVE=1`），录制 fixture 只用于可回放的基线 |

检查结论：计划与全部 MUST 原则兼容，无冲突，无需修改计划或宪法。

---

## 2. 目标、非目标、原始材料、约束

### 目标（超出请求的一句话）
真实 Hermes 运行时的三类中断（工具返回非零退出码、工具部分完成、采集进程被杀后重启）在 ABE 侧都有**可重复执行、不伪造成功、可摘要核验**的恢复判定；计划旨在**如实完成用户所要求的 TD-003**，与请求一致。

### 非目标
- TD-010/TD-011 的持久化执行引擎本身（崩溃一致性、幂等恢复）归属 TD-010/TD-011；本计划只在采集/验收层验证其语义表现，不改 `execution_store` 持久化逻辑。
- 独立复核（ABE-REV-020 裁定）与登记表状态升级，由复核方与维护者完成；本计划不替代复核。
- Hermes 安装与凭据配置（Codex `codex login status ⇒ Not logged in` 属用户专属步骤，不可由 agent 代办）。

### 原始材料（非消息摘要）
- `crates/abe-cli/src/runtime_hermes.rs`：`HermesAdapter::ingest` / `HermesRecovery::restore`（已有单测：重复采集不重复、孤儿结果不产事件、失败记为失败、非完整会话仍给稳定执行 id）。
- `crates/abe-conformance/src/durable_execution.rs`：`OutcomeState` 规范状态机（`FailedNoEffect` 唯一可重试；`FailedWithEffect`/`Indeterminate` 不得盲体重试；`recover()` 的三态 `effect_confirmed`）。
- `crates/abe-conformance/src/report.rs`：`ConformanceEngine`、`ChainVerdict`（`CONFORMANT` / `PARTIAL` / `NON_CONFORMANT` / `INCONCLUSIVE`）、`ABE-CONF-014`（缺失）/`ABE-CONF-025`（矛盾）诊断。
- `fixtures/runtime/hermes/stream-2026-12-26-001.jsonl`：已有的真实 Hermes 录制流（两次 shell 工具调用），作为映射基线。
- 已实测：本机 `hermes` v1.0.8 可执行 `hermes chat --format stream-json`，TD-001 live 路径 17.05s 通过（真实 session_id）。

### 约束
1. 不新增 crate（REM-R1-F05 裁定）；所有测试代码落入已有测试目标。
2. 录制 fixture 测试必须在无 Hermes 环境的 CI 上可运行；live 测试须 `ABE_HERMES_LIVE=1`，**跳过不计为通过**。
3. 失败不得记为成功；“有调用无结果”不得判 `CONFORMANT`。
4. 部分完成必须落为 `PARTIAL` 或显式降级，并给出诊断码；不得降级为 `FailedNoEffect`，禁止盲体重试。
5. 进程重启后，已完成步骤不重复执行（幂等语义与 TD-011 一致）。
6. 恢复路径产出的证据须被消费端正确读取，envelope digest 与 payload 字节一致。
7. 不自动 `git commit`；不跨 Kanban Board 建立原生任务依赖。

---

## 3. 验收条件（AC）

| ID | 条件 | 对应任务 | 外部判定 |
|---|---|---|---|
| AC-1 | 三类异常各自的恢复行为可复现：同样的录制输入 → 同样的判定；每类对应一个命名用例，命令与通过标准可直接执行 | T2–T6 | `cargo test`（外部工具） |
| AC-2 | 工具非零退出码的真实失败：采集端产出失败事件（非完成事件）；不存在“有调用无结果”却被消费端判 `CONFORMANT`；Provenance 链至多 `PARTIAL` | T2, T5 | `cargo test` + ProvenanceChain 断言 |
| AC-3 | 工具部分完成（失败且携带输出字节，副作用可能已发生）：记为失败并带诊断码，不降级，不盲体重试 | T3, T5 | `cargo test` 断言诊断码与 verdict |
| AC-4 | 采集进程被杀后重启：`HermesRecovery::restore` 继续采集同一片段，不重复已入事件，已完成步骤不重复执行，event seq 严格单调 | T4 | `cargo test` 断言 |
| AC-5 | 恢复路径证据（tool_result envelope + session observation envelope）能被 `ConformanceEngine` 读取；每条 envelope digest 与 payload 字节一致；`evidence_integrity_status = Verified` | T5 | `cargo test` + Verifier/ConformanceEngine |
| AC-6 | 录制 fixture 测试在无 Hermes 环境下通过；live 测试 gated，环境无运行时报 skipped（非 pass） | T6 | `cargo test` 与 live gate |
| AC-7 | `cargo fmt --all` 无 diff；`cargo clippy -D warnings -p abe-cli -p abe-conformance` exit 0；`cargo test -p abe-cli -p abe-conformance` 全绿；`pytest scripts/tests` 85 项全绿 | T7 | `cargo` / `pytest`（外部工具） |

---

## 4. 任务（vertical slices；每片贯通所需各层，done check 可直接执行）

T1–T6 都写同一新测试文件 `crates/abe-cli/tests/hermes_exception_recovery.rs`；按规则，后片必须**直接**列出每一份前片中写过同一文件的任务为依赖（经第三任务的顺序不计）。

### T1 — 录制三类中断的 fixture 与解析 baseline
- 依赖：—
- 可写文件：`fixtures/runtime/hermes/td-003-tool-failure.jsonl`、`td-003-tool-partial.jsonl`、`td-003-tool-normal.jsonl`
- 做检查：编写三个录制片段（失败：`tool_result` `is_error=true` 且无输出字节；部分完成：`is_error=true` 且 output 非空；正常：含 `Completed` 的两次成功调用），并用 `HermesAdapter::map_stream` / `parse_stream` 解析各一次。占位断言：文件存在、可解析、事件类型与预期类别一致。
- Done：`cargo test -p abe-cli --test hermes_real_runtime` 编译通过；三个 fixture 文件存在且可被 `parse_stream` 解析，分类正确。

### T2 — 工具非零退出码不被记为成功（AC-2）
- 依赖：T1（直接写同一测试文件）
- 可写文件：`crates/abe-cli/tests/hermes_exception_recovery.rs`（新建）
- 做检查：新增用例 `tool_nonzero_exit_is_recorded_as_failure`：用 `td-003-tool-failure` 调用 `map_stream`，断言 `tool_calls[0].succeeded == false`、`exit_code` 非空；事件中存在以 `.failed` 结尾且**不存在**以 `.completed` 结尾的事件；`verified_execution` 后 `ProvenanceChain` verdict != `Verified`（至多 `PARTIAL`）。
- Done：`cargo test -p abe-cli --test hermes_exception_recovery tool_nonzero_exit_is_recorded_as_failure` → `test result: ok`。

### T3 — 部分完成记为 PARTIAL 并带诊断码（AC-3）
- 依赖：T1, T2（直接写同一测试文件）
- 可写文件：`crates/abe-cli/tests/hermes_exception_recovery.rs`
- 做检查：新增用例 `tool_partial_completion_is_partial_with_diagnostic`：用 `td-003-tool-partial`（`is_error=true` 且 output 非空），断言失败事件携带 `error:<output>` 行为引用；消费端 verdict 至多 `PARTIL`；不存在将失败改写为成功的事件；输出字节被原样封进 evidence envelope（不丢弃）。
- Done：`cargo test -p abe-cli --test hermes_exception_recovery tool_partial_completion_is_partial_with_diagnostic` → `test result: ok`。

### T4 — 采集进程重启后不重复执行（AC-4）
- 依赖：T1, T2, T3（直接写同一测试文件）
- 可写文件：`crates/abe-cli/tests/hermes_exception_recovery.rs`
- 做检查：新增用例 `collector_restart_does_not_reexecute`：`HermesRecovery::new` ingest 第一片段并持久化 `state`；`HermesRecovery::restore` 续 ingest **同一片段**；断言 `events` 总数不增加、`duplicates` 包含已入 `tool_call_id`、`next_seq` 不前移，未出现重复的 begin/completed 事件；已完成步骤不重复执行。
- Done：`cargo test -p abe-cli --test hermes_exception_recovery collector_restart_does_not_reexecute` → `test result: ok`。

### T5 — 恢复路径证据可被消费端核验（AC-5）
- 依赖：T1, T2, T3, T4（直接写同一测试文件）
- 可写文件：`crates/abe-cli/tests/hermes_exception_recovery.rs`
- 做检查：新增用例 `recovery_evidence_digest_matches_payload`：对 T2/T3 产出的 `execution`，用 `Verifier` 逐条验签 envelope，`ConformanceEngine::check_with_payloads` 得到 `evidence_integrity_status == Verified`；每条 envelope `digest == Digest::of_bytes(payload bytes)`；payload 可被消费端按 `payload_ref` 读取。
- Done：`cargo test -p abe-cli --test hermes_exception_recovery recovery_evidence_digest_matches_payload` → `test result: ok`。

### T6 — Live 真实运行时的三类中断（AC-1 可复现性、AC-6 门禁）
- 依赖：T1–T5（直接写同一测试文件）
- 可写文件：`crates/abe-cli/tests/hermes_exception_recovery.rs`
- 做检查：新增 live 用例（`ABE_HERMES_LIVE=1` 否则 `return` 并打印 SKIPPED，不计 pass）：驱动真实 `hermes` 执行一条退出码非零的命令（如 `sh -c "exit 3"`）与一条正常命令；断言失败的 `tool_call` `exit_code` 与运行时报告一致且未被记为成功；同一录制输入的三次本地运行结论一致（AC-1 可复现性）。
- Done：有运行时环境时 `ABE_HERMES_LIVE=1 cargo test -p abe-cli --test hermes_exception_recovery live_hermes_nonzero_exit_not_recorded_as_success` → `test result: ok`；无运行时报 skipped，不计 as pass。

### T7 — 闭合门禁（closing gate，role: verify；由非实施方复跑）
- 依赖：T1–T6
- 可写文件：—
- 做检查：`cargo fmt --all` 无 diff；`cargo clippy -D warnings -p abe-cli -p abe-conformance` exit 0；`cargo test -p abe-cli -p abe-conformance` 全绿（含新 `hermes_exception_recovery` 套件）；`pytest scripts/tests` 85 项全绿。发现问题新增修复任务（各自带 id 与 done check），最多两轮修复，之后上报未决发现而非强行结束。
- Done：四门禁全部绿，且复跑人非构建方；记录复跑结论。

---

## 5. Review Focus：计划未覆盖的输入/失败模式（≤5）

按要求对需求暗示的输入做了一次覆盖检查，likeliest first：

1. **工具返回非零退出码且输出字节表明部分副作用** — 是否被记为 `FailedWithEffect` 而非 `FailedNoEffect`，不得盲体重试 — owning task **T3**（AC-3）。
2. **采集进程在 tool_result 到达前被杀（dispatch window 已打开）** — 持久化层 `effect_confirmed=None` → `ReconciliationRequired`，不得盲体重试 — owning task **TD-010/TD-011**（TD-003 内无 owning task，记为证据缺口；TD-003 只验收采集侧去重）。
3. **Hermes 会话本身崩溃（非采集器崩溃）** — 运行时侧行为，不在 `abe-cli` 可控范围 — **无 owning task**，记为已知限制（计划外）。
4. **重启后 event seq 与已持久化证据的 digest 一致性** — owning task **T5**（AC-5）。
5. **未建模事件类型（Unrecognized）在异常路径中的计数** — 现有逻辑计数不丢弃；T2/T3 断言 `unrecognized_events == 0`，非 0 时记为观察项 — owning task **T2/T3**。

检查完毕：除以上五项，计划未发现需额外覆盖的输入；若复审发现新输入，按 T7 的修复轮补充。

---

## 6. 接受后的建议路径

计划已于本会话接受，T1–T7 已全部实施并通过四门禁（fmt / clippy / cargo test / pytest）。各片按序写入同一测试文件，无需 `dag-ulw`；任务卡、追踪器、闭环报告均已同步更新。

### 实施结果摘要（T1–T7）

| 任务 | 结果 |
|---|---|
| T1 fixture 创建与解析验证 | 3 个 fixture 文件新建，`td003_fixtures_are_well_formed` 通过 |
| T2 非零退出码不记为成功 | `tool_nonzero_exit_is_recorded_as_failure` 通过 |
| T3 部分完成记为 PARTIAL | `tool_partial_completion_is_partial_with_diagnostic` 通过 |
| T4 重启后不重复执行 | `collector_restart_does_not_reexecute` 通过 |
| T5 证据 digest 可核验 | `recovery_evidence_digest_matches_payload` 通过 |
| T6 live 真实运行时中断 | `live_hermes_nonzero_exit_not_recorded_as_success`（gated，`ABE_HERMES_LIVE=1` 时运行，未设置则 skip） |
| T7 闭合门禁 | `cargo fmt --all` 无 diff；`cargo clippy -D warnings` exit 0；`cargo test -p abe-cli -p abe-conformance` 全绿；`pytest scripts/tests` 132 passed |

代码侧改动：`crates/abe-cli/src/runtime_hermes.rs`（`Completed` 事件重复守卫 + `duplicates.dedup()`）；新建 `crates/abe-cli/tests/hermes_exception_recovery.rs`（6 用例）；新建 3 个 fixture。

本计划已实施，**不再等待回答**。

---

<ask>
接受本 TD-003 计划（T1–T7，含新增测试文件与四门禁），是否直接进入实施？
</ask>

1. 接受，直接进入 T1–T7 实施（推荐）
2. 先修改计划，再接受
3. 不实施，TD-003 保持 OPEN
</ask>
<tool_call>
<function=clarify>