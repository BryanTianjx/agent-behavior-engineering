# Runtime 动态视图 fixture（ABE-VIS-001 §9 Phase 3）

本目录存放 **Runtime 执行事件** 样例，供 `abe_conformance::trace` 的
时间线重建与 `abe trace` 视图验收使用。

| 文件 | 场景 | 用途 |
| --- | --- | --- |
| `recovery-events.json` | Durable Execution：`attempt-1` 执行到工具调用后中断，`attempt-2` 重新进入工具等待并完成 | 验证 `recovery` 视图只在 `attempt_id` 变化处显示恢复边界，`tool_trace` 视图把重复动作标为重试 |
| `rejection-before-call-events.json` | 拒绝（10:00:01）先于工具调用（10:00:05） | 验证 `tool_trace` 按发生时间单遍渲染，跨类顺序不被分组重排 |

约定：

- 事件的发生时间来自 `observed_at`（RFC 3339 UTC），**不是**采集时间；
  采集时间由 Collector 在运行时打戳。
- `fixtures/conformance/` 下的负向 fixture 由 `negative_trajectories` 测试
  按目录一一绑定，**不要**把本目录的样例放进那里；乱序 / 缺失 / 时钟偏差的
  复用测试直接引用 `fixtures/conformance/` 的既有 fixture。
- 本目录的事件不构成「行为模型事实」：它们只是可复核的运行时输入样本。
