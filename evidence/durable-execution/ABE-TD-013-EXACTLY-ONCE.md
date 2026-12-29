# TD-013 外部副作用幂等保障 — exactly-once 限定措辞

本文成文于 `agent-behavior-engineering` 基线 `main @ 7cef15e4`，落在 TD-013 / TD-014 之下，**不新增第 29 个任务号**。

## 1. 限定措辞（exactly-once）

ABE 对「外部副作用幂等保障」的承诺边界如下：

> **ABE 承诺：在同一逻辑调用（由幂等键 `(instance_id, contract_id, tool_call_id)` 决定）的全部重试与恢复过程中，ABE 控制边界内的外部副作用最多派发一次，且同一幂等键不得被两次提交给外部执行器。**

关键限定：
- **「最多一次（at-most-once）」而非「恰好一次（exactly-once）」**：ABE 不承诺外部系统一定会应用副作用（外部系统可能本身失败、网络中断、接收方拒绝）；ABE 只承诺**不会因重试而让同一逻辑调用的副作用被派发超过一次**。
- **边界限定**：保障仅覆盖 ABE 持久化执行引擎（`DurableEngine` + `AttemptJournal`）对外部 `ToolExecutor` 的分发。外部系统自身是否幂等、是否去重、是否部分应用，不在 ABE 保障范围内，须由外部系统自行保证。
- **失败语义**：若副作用已应用但结果未确认（`Indeterminate` / `LostResponse` / `ReconciliationRequired`），ABE **不**盲目重发，而是进入外部对账（reconciliation），由人或外部系统判定副作用是否已生效。

## 2. 幂等键作用域（TD-011）

幂等键由以下三元组决定性推导，跨进程重启稳定：

```
material = "abe.durable.idempotency.v1\n{instance_id}\n{contract_id}\n{tool_call_id}"
idempotency_key = "ik-" + SHA-256(material)
```

- 相同 `(instance_id, contract_id, tool_call_id)` → 相同幂等键；不同 `tool_call_id` → 不同键。
- 键在 `ExecutionInstance.consumed_idempotency_keys` 中注册，首次消费后，相同键的 `start_attempt` / `start_attempt_with_key` 返回 `DurableError::DuplicateIdempotencyKey`（拒绝重复提交）。
- 重试（`retry_attempt` / `dispatch_durably` 的 retry 路径）**复用原幂等键**，`retry_count` 递增，**不新增消费记录**。外部系统可依据相同幂等键做去重。

## 3. 外部副作用的确认三态（TD-012）

`Attempt.effect_confirmed` 为三态，决定恢复行为：

| 值 | 含义 | 恢复处置 | 是否可重试 |
|---|---|---|---|
| `Some(false)` | intent 已持久，dispatch 窗口未打开，副作用 provably 未发生 | `FailedNoEffect`，可安全重试（复用同一幂等键） | 是 |
| `Some(true)` | 副作用已确认应用 | 终态，不再重发 | 否 |
| `None` | dispatch 窗口已打开，结果未持久，副作用 **may have happened** | `ReconciliationRequired`，必须外部对账，**不得 blind redispatch** | 否 |

恢复绝不将 `None`（unknown）降级为 `Some(false)`（no effect），防止把「可能已发生」错误当作「确定未发生」。

## 4. 顺序契约（crash window，Issue #114 / ABE-REV-019）

每次 `dispatch_durably` 按顺序执行，任一持久化写入失败均中止并保留最后一个已持久事实：

1. `persist_intent`（或 `persist_retry_intent`）并 commit —— 意图持久；
2. `mark_dispatch_started` —— 打开 dispatch 窗口，副作用 **may** 发生，`effect_confirmed` 置 `None`；
3. 调用外部 `ToolExecutor` 执行副作用；
4. `persist_result` 并 commit —— 结果持久，`effect_confirmed` 置 `Some(true)` / `Some(false)` / `None`。

恢复时（`DurableEngine::recover`）：
- `effect_confirmed = Some(false)` 且非终态 → `FailedNoEffect`（retry-safe）；
- `effect_confirmed = None` 且非终态 → `ReconciliationRequired`（必须外部对账，不得 blind redispatch）；
- 未知结果（unknown）被原样保留，**永不**降级为 `FailedNoEffect`。

## 5. 不承诺的内容

ABE **不**承诺：
- 跨多个不同 `tool_call_id` 的逻辑调用之间的全局 exactly-once；
- 外部系统在收到副作用后崩溃导致的部分应用状态；
- 网络分区下外部系统的可见性与 ABE 的状态一致性（须由外部系统自身的事务/去重层保证）。

这些属于外部系统责任边界，不在 TD-013 / TD-014 的 ABE 侧保障范围内。

## 6. 验证用例

本措辞对应的自动化证据见 `crates/abe-conformance/tests/durable_contract_negative.rs`：

| 用例 | 覆盖的承诺 | 注入点 |
|---|---|---|
| `idempotency_key_is_stable_across_restart` | 幂等键稳定，作用域区分 | — |
| `duplicate_idempotency_key_is_rejected` / `start_attempt_with_consumed_key_returns_duplicate_error` | 重复提交被拒 | — |
| `retry_reuses_idempotency_key_without_new_consumption` | 重试复用键，不新增消费 | — |
| `reconciliation_required_is_unknown_not_downgraded` | unknown 不降级为 no effect | — |
| `partial_completion_lands_partial_not_conformant` | 部分完成落 PARTIAL，逐 ToolCall 独立 | — |
| `per_toolcall_conclusion_is_independent` | 一个 attempt 的 unknown 不影响另一个 | — |
| `recovery_across_crash_does_not_redispatch_unknown` | 跨恢复不 blind redispatch | — |
| `crash_before_the_intent_is_durable_never_dispatches_the_side_effect` | intent 未持久时副作用**从未**派发 | `persist_intent` |
| `crash_after_the_intent_but_before_the_dispatch_window_stays_retry_safe` | 窗口未开 ⇒ 可安全重试（复用同键） | `mark_dispatch_started` |
| `crash_after_the_dispatch_window_but_before_the_result_requires_reconciliation` | 窗口已开且结果未持久 ⇒ 必须对账，不得重发 | `persist_result` |
| `the_dispatch_window_opens_before_the_side_effect_and_the_result_persists_after` | 顺序契约本身（窗口先于副作用） | 序列断言 |
| `the_same_logical_call_applies_at_most_one_side_effect_across_a_restart` | 同一逻辑调用跨重启**最多一次**副作用 | 跨重启 |

运行命令：
```
cargo test -p abe-conformance --test durable_contract_negative
```

预期：**14 passed / 0 failed**；失败则表示 exactly-once 限定措辞与实现不一致，须先修复实现或修正措辞，不得以「改措辞掩盖行为」方式通过。

### 6.1 变异敏感性

为证明上述用例能**分辨**「承诺被破坏」而非仅在完好实现上通过，实测改坏实现后的失败情况（改坏 → 重跑 → 恢复）：

| 变异 | 改坏的内容 | 实测失败用例数 |
|---|---|---|
| M1 | `mark_dispatch_started` 移到副作用派发之后 | 2（顺序契约用例 + retry-safe 用例） |
| M2 | 恢复时把 unknown 降级为 `FailedNoEffect` | 2（对账必需用例 + 跨恢复用例） |
| M3 | 去掉已消费幂等键的重复提交拒绝 | 3（幂等键用例） |

详见 `ABE-TD-011-012-013-CRASH-INJECTION-MATRIX.md` §5。

**M3 的补充观察**：跨重启的 exactly-once 用例在 M3 下仍通过——journal 持久层同样以 `DuplicateIdempotencyKey` 拒绝重复键。即幂等键的消费由**引擎内存与 journal 双重**保证，端到端的「最多一次」属性不依赖单点。
