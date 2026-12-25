# Durable ToolCall 示例（PoC 场景 C）

对应 ABE-IMPL-001 §3 场景 C：调用外部系统后进程崩溃，恢复时识别
`UNKNOWN_OUTCOME` 并对账。

**状态：已落地**（Canonical IR、需求集与轨迹样例；不实现外部系统本身）。

## 目录

| 路径 | 内容 |
| --- | --- |
| `canonical-ir.json` | Canonical IR（唯一权威行为语义来源） |
| `requirements/requirements.yaml` | 需求集与不变量（含 P4） |
| `fixtures/success/` | 外部调用成功、由外部系统确认后提交的轨迹 |
| `fixtures/unknown-outcome/` | 派发后进程崩溃、恢复时识别 `UNKNOWN_OUTCOME` 并对账、对账不可得时升级人工的轨迹 |

每个 fixture 目录含 `events.json`、`evidence.json` 与 `payloads/`；证据信封的
`integrity_digest` 是 `payloads/` 下对应文件字节的 sha256（可用 `sha256sum` 复核）。

## 核心性质（ABE-IMPL-001 §15）

- `P4`：`UNKNOWN_OUTCOME` **不得**被自动重试 —— 需对账、幂等确认或人工处理。
- 恢复进入对账流程，而不是盲目重试。

## 行为结构

- 状态机骨架：
  `CREATED → PREPARED → CALLING_EXTERNAL → WAITING_RESULT → RECORDED → SUCCEEDED`；
  崩溃恢复走 `WAITING_RESULT → RECONCILING → {RECORDED, CALLING_EXTERNAL, MANUAL_REVIEW}`。
- `invoke_external_system`：`risk_class = high`、`retry_class = unknown_outcome`，
  超时策略写明「record UNKNOWN_OUTCOME and enter reconciliation — never retry
  automatically」；该分类会被 `abe compile` 原样写进 Runtime Contract 的
  `retry_and_timeout_policies`。
- `redispatch_with_idempotency_key`：`retry_class = idempotent_only`，只允许从
  `RECONCILING` 触发，且必须复用同一幂等键 —— 重新派发是**对账驱动的决定**，
  不是自动重试。
- 对账不可得时 `escalate_to_human` → `MANUAL_REVIEW`；人工决议
  `resolve_manually` / `compensate_external_call` 均需 `EV-HUMAN-DECISION`
  （`human_approval`）。
- 完成判定需要 `EV-EXTERNAL-RESULT`（`external_confirmation`，生产者
  `billing-gateway` / `external_system`）；只有派发观测（`EV-DISPATCH`）不足以判定成功。

## 不变量

- `P4` `UNKNOWN_OUTCOME` 不得被自动重试（IR `constraints[].CON-D1` 同步记录）。
- `I1` 每次外部调用携带稳定幂等键。
- `I2` 重新派发只允许在 `RECONCILING` 发生。
- `I3` `SUCCEEDED` 需要 `EV-EXTERNAL-RESULT`。
- `I4` 对账不可得时升级人工，不得默认为成功或失败。

## 验证

```bash
./target/debug/abe validate --ir examples/durable-toolcall/canonical-ir.json
cargo test -p abe-cli --test example_packs
```

`example_packs` 断言：`retry_class = unknown_outcome`、契约中的
`retry_and_timeout_policies` 同值、`success` 轨迹 `CONFORMANT`、
`unknown-outcome` 轨迹只能 `PARTIAL`（缺 `EV-EXTERNAL-RESULT`，`ABE-CONF-010`），
且该轨迹里只有一次外部调用派发（没有自动重试）。

## 持久化与恢复（ABE-REV-019 / Issue #114）

`abe-storage::execution_store::ExecutionStore`（SQLite）提供持久化的尝试日志，
`abe-conformance::durable_execution::DurableEngine` 提供崩溃恢复语义。崩溃窗口的
唯一事实来源是排序契约：

**持久化 intent 并提交 → 派发外部副作用 → 持久化结果并提交**

派发窗口由第二次持久化写入（`mark_dispatch_started`，清空 `effect_confirmed`）打开，
因此恢复可以区分两种崩溃：

| 崩溃位置 | 落盘事实 | 恢复结论 |
| --- | --- | --- |
| intent 写入之前 | 无记录 | 无副作用；未派发 |
| intent 写入之后、副作用之前 | `effect_confirmed = false` | 未派发；可用**同一幂等键**安全重试 |
| 副作用之后、结果写入之前 | `effect_confirmed = NULL` | `ReconciliationRequired`：需外部对账，禁止重派 |
| 结果写入之后 | 终态 | 无需恢复 |

幂等键由 `(instance_id, contract_id, tool_call_id)` 确定性派生，跨进程重启保持不变；
重试复用同一把键，`UNKNOWN_OUTCOME` 永不被降级为「无副作用」。

## 已知限制

- 不实现真实外部系统：恢复事件是手写轨迹，用于符合性检查。
- `prohibited_behaviors` 现在有 Runtime 强制执行点：当禁止项的 `ir_element_ref`
  显式指向某个动作时，参考 Runtime 拒绝派发该动作；自然语言 `description` 谓词仍不求值。
- `retry_and_timeout_policies` 现在对 `unknown_outcome` 分类有强制执行点：上一次结果
  未知时，参考 Runtime 拒绝再次派发该动作（`RejectionReason::UnknownOutcomeNotRetryable`），
  必须先显式对账（`ReferenceRuntime::reconcile_action_outcome`）才能再次派发。
  其余 retry class（`safe` / `idempotent_only` / `never`）暂不做强制。
- 本目录的轨迹 fixtures 与 `ExecutionStore` 是两条独立路径：fixtures 用于符合性检查，
  `ExecutionStore` 用于崩溃一致性验证。
