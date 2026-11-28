# Durable ToolCall 示例（PoC 场景 C）

对应 ABE-IMPL-001 §3 场景 C：调用外部系统后进程崩溃，恢复时识别
`UNKNOWN_OUTCOME` 并对账。

**状态：未实现**（R1.0 首期 PoC 只冻结场景 A 与 C 的语义）。

核心性质（ABE-IMPL-001 §15）：

- `P4`：`UNKNOWN_OUTCOME` **不得**被自动重试 —— 需对账、幂等确认或人工处理。
- 恢复进入对账流程，而不是盲目重试。

实现要点：

- 重试分类必须使用 `RetryClass::UnknownOutcome`，不得复用 `Safe`。
- Runtime Contract 的 `retry_and_timeout_policies` 必须把该分类传给 Runtime。
- 符合性检查对「结果未知」的轨迹只能给出 `PARTIAL` / `INCONCLUSIVE`，
  不得判定为完全符合。
