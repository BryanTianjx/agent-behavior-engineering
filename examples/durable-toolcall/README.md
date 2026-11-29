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

## 已知限制

- 不实现真实外部系统、持久化日志或 checkpoint：恢复事件是手写轨迹，用于符合性检查。
- `prohibited_behaviors` 与 `retry_and_timeout_policies` 在契约里有字段，但
  `abe-conformance` 与参考 Runtime 没有对应强制执行点（见仓库 CHANGELOG「已知限制」），
  因此「P4 成立」的证据是 IR 分类 + 契约传播 + 轨迹断言，不是 Runtime 强制。
