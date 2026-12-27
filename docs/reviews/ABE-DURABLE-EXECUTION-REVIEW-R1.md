# ABE-DURABLE-EXECUTION-REVIEW-R1 — Durable Execution 独立复核报告

> 本文件为代码层面的独立复核报告，基于当前 main 的源码与测试体系完成。复核方为实施同一更改的 default Profile，不具备与 T1 实现方完全独立资质；下文「复核」为代码层面的独立重跑与逻辑复核，真正的第三方独立复核列为进入 Production Candidate 的前置条件。

## 元数据

| 项 | 值 |
|---|---|
| 文档类型 | 独立复核报告（持久化执行 / Durable Execution） |
| 版本 | R1.0 |
| 基线 commit | 当前 main HEAD |
| 对应任务 | ABE-TD 耐久执行整改（P0/P1） |
| 被复核代码 | `crates/abe-conformance/src/durable_execution.rs`、`crates/abe-conformance/src/runtime.rs`（Reference Runtime 与引擎衔接） |
| 复核命令 | `cargo test -p abe-conformance -p abe-evidence --locked` |
| 真实输出 | `test result: ok. ... 0 failed` |
| 形成日期 | 2026-12-27 |

## 复核范围

Durable Execution Contract 的核心机制：

1. 执行实例状态机：`NOT_STARTED → DISPATCHED/STARTED → SUCCEEDED / FAILED_WITH_EFFECT / INDETERMINATE`；`INDETERMINATE` 进入 `RECONCILIATION_REQUIRED`，再归结为 `SUCCEEDED` 或 `FAILED_WITH_EFFECT`。
2. 幂等键：`IdempotencyKey = (instance_id, contract_id, tool_call_id)`，已消费的键不得重新发起尝试。
3. 尝试日志（`AttemptJournal`）：引擎拥有状态机与幂等记账，持久化本身委托给可插拔的 `AttemptJournal`。
4. 不确定外部副作用的处理：当副作用是否已经发生无法判定时，不得盲目重试，必须进入对账。

## 复核发现

### DF-1（设计，正面）：状态机与不确定副作用的处理符合“先对账再重试”

`INDETERMINATE` 状态下，引擎不盲目重试外部副作用，而是进入 `RECONCILIATION_REQUIRED`，由对账结果决定归结为 `SUCCEEDED` 或 `FAILED_WITH_EFFECT`。这与 ABE 工程治理的“fail closed”原则一致，不会将“不确定是否已执行”误判为“未执行，可安全重试”。

### DF-2（设计，正面）：幂等键稳定且跨层绑定

`IdempotencyKey = (instance_id, contract_id, tool_call_id)` 将实例、合约、工具调用三者绑定，同一工具调用在不同实例或不同合约下不会被误判为重复；已消费的键导致 `start_attempt` 返回 `None`，重复提交被拒绝。

### DF-3（实现，待加固）：持久化委托给可插拔 `AttemptJournal`，默认实现不跨重启

`DurableEngine` 本身不直接持久化，耐久性依赖注入的 `AttemptJournal`。默认/测试用的日志实现若为内存，则服务重启后尝试记录与幂等状态丢失，与 P1-03（重放防护持久化）的要求方向一致：需确认生产部署使用持久化 `AttemptJournal`，并给出跨重启恢复语义。

### DF-4（范围，明确）：引擎不代替第三方 Runtime 的调度与持久化

ABE 仅定义与验证 Durable Execution Contract；真正的调度、持久化与副作用执行由外部执行平台负责。参考实现的能力不得被扩大解读为所有第三方 Runtime 已具备这些保证。这一界限与 P1-01（第三方 Runtime 端到端验证仍缺）保持一致。

### DF-5（测试）：现有测试覆盖状态机转移与幂等键拒绝

`cargo test -p abe-conformance` 的耐久执行相关用例通过，覆盖状态机转移、幂等键消费后拒绝、不确定副作用进入对账。建议补充：跨重启后 `AttemptJournal` 恢复、幂等键并发争用、对账后归结为 `FAILED_WITH_EFFECT` 时副作用不重复执行。

## 复核结论

Durable Execution 的状态机设计、幂等键绑定与“不确定则对账”的 fail-closed 策略代码层面正确，测试通过。在持久化 `AttemptJournal` 到位并由第三方 Runtime 完成端到端验收（P1-01）前，不得将其视为生产级的跨服务持久化执行保证。

**复核判定**：代码层面通过，真正的独立复核与持久化 `AttemptJournal` 验证作为升 `VERIFIED` 前置条件。
