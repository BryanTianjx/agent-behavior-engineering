# TD-011/012/013 崩溃注入测试矩阵（故障点 × 期望恢复态）

本文成文于 `agent-behavior-engineering` 基线 `main @ 7cef15e4`，对应 `crates/abe-conformance/tests/durable_contract_negative.rs` 的自动化用例。矩阵按「故障点（注入方式） × 期望恢复态」组织，用于验证耐久执行引擎在各类崩溃窗口下的恢复行为。

> **本轮修订**：原文的「Dispatch 窗口打开失败」「结果持久化失败」两行标注为
> `dispatch_durably_follows_ordering_contract`（扩展），但该用例的 journal **每个写入都失败**，
> 因此它只在**第一次**写入（`persist_intent`）处中止，后两个故障点从未被执行到——
> 矩阵声称的覆盖并不存在。本轮用一个「单次失效」的 journal 重写了注入点，
> 使每一行都对应一个真实执行的用例（见 §4 故障点覆盖对照）。

## 1. 矩阵总览

| 故障点 | 注入方式（journal / engine） | 期望恢复态 | 是否可重试 | 验证用例 |
|---|---|---|---|---|
| Intent 持久化失败 | journal 在 `persist_intent` 处单次失效 | dispatch 中止；副作用**从未派发**；无任何持久事实 | N/A（未开始） | `crash_before_the_intent_is_durable_never_dispatches_the_side_effect` |
| Dispatch 窗口打开失败 | journal 在 `mark_dispatch_started` 处单次失效 | dispatch 中止；intent 已持久（`effect_confirmed = Some(false)`）；副作用未发生 | **是**（retry-safe） | `crash_after_the_intent_but_before_the_dispatch_window_stays_retry_safe` |
| 结果持久化失败 | journal 在 `persist_result` 处单次失效 | dispatch 中止；副作用**已派发**；`effect_confirmed = None`，结果未持久 | **否**（需对账） | `crash_after_the_dispatch_window_but_before_the_result_requires_reconciliation` |
| 外部副作用：无副作用失败 | `effect()` 返回 `ExecutionOutcome::FailedNoEffect` | 状态 → `FailedNoEffect`，`effect_confirmed = Some(false)` | 是（retry-safe） | `partial_completion_lands_partial_not_conformant` |
| 外部副作用：已有副作用失败 | `effect()` 返回 `ExecutionOutcome::FailedWithEffect` | 状态 → `FailedWithEffect`，`effect_confirmed = Some(true)` | 否（需对账） | `partial_completion_lands_partial_not_conformant` |
| 超时 / 无响应 | engine `mark_unknown` | 状态 → `Indeterminate`，`effect_confirmed = None` | 否（unknown 保留） | `partial_completion_lands_partial_not_conformant` |
| 响应丢失 | engine `mark_lost_response` | 状态 → `LostResponse`，`effect_confirmed = None` | 否（unknown 保留） | `partial_completion_lands_partial_not_conformant` |
| 需外部对账 | 恢复时发现 `effect_confirmed = None` | 状态 → `ReconciliationRequired`，不得 blind redispatch | 否 | `reconciliation_required_is_unknown_not_downgraded`、`crash_after_the_dispatch_window_but_before_the_result_requires_reconciliation` |
| 恢复时：intent 已持久、未 dispatch | journal 行 `effect_confirmed = Some(false)`，非终态 | → `FailedNoEffect`，retry-safe，复用同一幂等键 | 是 | `crash_after_the_intent_but_before_the_dispatch_window_stays_retry_safe`、`recovery_across_crash_does_not_redispatch_unknown` |
| 恢复时：dispatch 窗口已开、无结果 | journal 行 `effect_confirmed = None`，非终态 | → `ReconciliationRequired`，不 blind redispatch | 否 | `crash_after_the_dispatch_window_but_before_the_result_requires_reconciliation`、`recovery_across_crash_does_not_redispatch_unknown` |
| 重复提交相同幂等键 | `start_attempt` / `start_attempt_with_key` 传已消费 key | `DurableError::DuplicateIdempotencyKey`，拒绝新 dispatch | N/A | `duplicate_idempotency_key_is_rejected`、`start_attempt_with_consumed_key_returns_duplicate_error` |
| 重试复用幂等键 | `retry_attempt` 复用原 `idempotency_key` | `retry_count` +1，不新增消费记录，外部系统可去重 | 是 | `retry_reuses_idempotency_key_without_new_consumption` |
| 已终止 instance 新建 attempt | `engine.terminate` 后 `start_attempt` | `None`，拒绝新 attempt | N/A | `terminated_instance_rejects_new_attempts` |
| **顺序契约** | 记录 journal 写入与副作用派发的交错序列 | `persist_intent → mark_dispatch_started → effect → persist_result` | — | `the_dispatch_window_opens_before_the_side_effect_and_the_result_persists_after` |
| **exactly-once 跨重启** | 成功派发后重启并重放同一逻辑调用 | 幂等键已消费 → `DuplicateIdempotencyKey`；副作用**未**二次派发 | — | `the_same_logical_call_applies_at_most_one_side_effect_across_a_restart` |

## 2. 恢复态定义（OutcomeState）

| 状态 | 含义 | 可否重试 | 副作用可能已发生 |
|---|---|---|---|
| `NotStarted` | 未派发 | N/A | 否 |
| `Rejected` | 派发前被拒绝 | N/A | 否 |
| `FailedNoEffect` | 故障前无副作用 | **是**（唯一可重试） | 否 |
| `FailedWithEffect` | 故障后可能有副作用 | 否 | 是 |
| `Started` | 已派发，结果未知 | N/A（非终态） | 是 |
| `Succeeded` | 完成并确认 | N/A（终态） | 是 |
| `Indeterminate` | 副作用可能发生，本地确认缺失 | 否 | 是 |
| `LostResponse` | 响应丢失（unknown 的一种） | 否 | 是 |
| `ReconciliationRequired` | 发现不确定副作用，需外部对账 | 否 | 是 |
| `Cancelled` | 完成前停止 | N/A | 否 |

## 3. 关键不变式（必须始终成立）

1. **unknown 永不降级为 no effect**：`Indeterminate` / `LostResponse` / `ReconciliationRequired` **不得**转为 `FailedNoEffect`。违例即为 `DurableError::IllegalTransition`。
2. **unknown 永不盲目重试**：仅 `FailedNoEffect` 可通过 `retry_attempt` 重试；unknown 状态的后续 attempt 必须先经过 `ReconciliationRequired`（`verify_contract` Rule 6：unknown 后无对账即不得再派发）。
3. **幂等键只消费一次**：重试复用原 key，`retry_count` 递增，不新增 `consumed_idempotency_keys` 记录；非原 key 的重复提交被 `DuplicateIdempotencyKey` 拒绝。
4. **部分完成不被整体覆盖**：`FailedWithEffect` / `Indeterminate` / `LostResponse` 各自保留独立状态，不得因另一 attempt 的 `Succeeded` 而被整体判定为 `Conforming`（逐 ToolCall 独立）。
5. **顺序契约**：`persist intent → mark_dispatch_started → dispatch side effect → persist result`，任一持久化写入失败均中止并保留最后已持久事实。
6. **dispatch 窗口先于副作用**：窗口在副作用**之前**打开。顺序颠倒会使「窗口与结果之间崩溃」被误判为「无副作用」，从而重复派发——这是 exactly-once 的根基，故由序列断言直接守住。

## 4. 故障点覆盖对照（注入点 → 实际执行到的写入）

`CrashingJournal` 采用**单次失效**语义：只有被指定的写入会失败一次，其后的写入全部成功。这精确模拟真实崩溃——崩溃进程死在第 N 次写入（此前的写入已提交，第 N 次未提交），而**重启后**的进程面对的是健康的 journal。

| 注入点 | `persist_intent` | `mark_dispatch_started` | 副作用 | `persist_result` | 副作用派发次数 |
|---|---|---|---|---|---|
| `PersistIntent` | **失败** | 未到达 | 未到达 | 未到达 | 0 |
| `MarkDispatchStarted` | 成功 | **失败** | 未到达 | 未到达 | 0 |
| `PersistResult` | 成功 | 成功 | 已派发 | **失败** | 1 |
| 无注入（成功路径） | 成功 | 成功 | 已派发 | 成功 | 1 |

## 5. 变异敏感性（mutation sensitivity）

用例必须能**分辨**实现被破坏的情形，否则「全绿」不构成证据。下表为实测结果：临时改坏 `crates/abe-conformance/src/durable_execution.rs` 后重跑本用例文件，随后恢复。

| 变异 | 改坏的内容 | 必须失败的用例 | 实测 |
|---|---|---|---|
| M1 | 把 `mark_dispatch_started` 移到副作用派发**之后** | 顺序契约用例 + retry-safe 用例 | **2 failed**（顺序契约用例与 `crash_after_the_intent_but_before_the_dispatch_window_stays_retry_safe`） |
| M2 | 恢复时把 unknown（`effect_confirmed = None`）降级为 `FailedNoEffect` | 对账必需用例 | **2 failed**（`crash_after_the_dispatch_window_but_before_the_result_requires_reconciliation` 与 `recovery_across_crash_does_not_redispatch_unknown`） |
| M3 | 去掉已消费幂等键的重复提交拒绝 | 幂等键用例 | **3 failed**（`duplicate_idempotency_key_is_rejected`、`start_attempt_with_consumed_key_returns_duplicate_error`、`retry_reuses_idempotency_key_without_new_consumption`） |

变异 M3 的补充观察：跨重启的 exactly-once 用例在 M3 下**仍通过**，因为 journal 侧同样以 `DuplicateIdempotencyKey` 拒绝重复键——幂等键的消费由引擎内存与 journal 持久层**双重**保证，端到端属性不依赖单点。

## 6. 运行命令

```
cargo test -p abe-conformance --test durable_contract_negative
```

预期：**14 passed / 0 failed**；失败则表示某个故障点的恢复态与矩阵不符，须修复实现而非修改预期。

## 7. 与 TD-011 / TD-012 / TD-013 的对应

- **TD-011 幂等键作用域**：幂等键由 `(instance_id, contract_id, tool_call_id)` 决定，跨重启稳定；重复提交被拒；重试复用键。对应矩阵行：重复提交、重试复用幂等键、exactly-once 跨重启。
- **TD-012 6 态恢复语义**：`ExecutionOutcome` 新增 `ReconciliationRequired`，映射到 `OutcomeState::ReconciliationRequired`；部分完成（`FailedWithEffect` / `Indeterminate` / `LostResponse`）落 PARTIAL，不被整体覆盖；逐 ToolCall 结论独立。对应矩阵行：所有恢复态、不变式 1/2/4。
- **TD-013 外部副作用幂等保障**：exactly-once 限定——同一幂等键的外部副作用最多一次，unknown 不 blind redispatch，跨恢复不重复派发，dispatch 窗口先于副作用。对应矩阵行：已有副作用失败、需外部对账、跨恢复不 blind redispatch、幂等键只消费一次、顺序契约、exactly-once 跨重启。
