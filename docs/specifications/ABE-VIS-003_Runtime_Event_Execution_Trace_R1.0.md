# ABE-VIS-003 — ABE Runtime Event、Execution Trace 与动态可视化数据规范 R1.0

- 规范编号：ABE-VIS-003
- 标题：ABE Runtime Event、Execution Trace 与动态可视化数据规范 R1.0
- 状态：设计基线（本文）
- 上位依据：ABE-VIS-001 §3.3、§9 Phase 3、§7.1；ABE-ADR-011 决策 1/4/8/9；ABE-ENG-001 §7.2/§7.3
- 实现落点：`crates/abe-conformance/src/trace.rs`、`trace_view.rs`、`events.rs`；`crates/abe-storage/src/confined.rs`（TraceStore）；`crates/abe-cli/src/main.rs`（`run_trace`）
- 关联 ADR：ABE-ADR-011（可视化为派生视图）

## 1. 范围与目的

本规范定义 ABE 运行时事件采集、执行轨迹（Execution Trace）持久化、动态可视化视图生成的数据契约。涵盖：

- 运行时事件模型（`RuntimeEvent`、`RuntimeEventKind`）
- 事件采集器（`RuntimeEventCollector`）：去重、到达序号、采集时间戳
- 执行时间线（`ExecutionTimeline`、`TimelineEntry`）：按发生时序排序
- 动态可视化视图（`RuntimeViewKind`）：Timeline / Sequence / AgentState / ToolTrace / Recovery
- 轨迹存储（`TraceStore`）：幂等追加，不改变事件内容
- `abe trace` CLI 行为

所有动态视图均为**派生视图**：由 `ExecutionTimeline` 投影而来，携带源轨迹摘要（`source_trace_digest`）与非空语义损失列表，既不能替代运行时事件作为事实来源，也不能回馈到符合性裁决（ABE-ENG-001 §7.2、§7.3）。

## 2. 规范引用

- ABE-VIS-001《可视化子系统总体设计方案 R1.0》
- ABE-ADR-011《原生格式与派生可视化》（Accepted）
- ABE-ENG-001《独立项目架构技术工程规范 R1.0》§7.2（结论不被过度解读）、§7.3
- Runtime Contract（`abe_conformance::RuntimeContract`）
- Conformance Engine 四态裁决（`abe_conformance::report::ConformanceEngine`）

## 3. 运行时事件模型

### 3.1 `RuntimeEvent`

运行时事件是单次观测的最小单元，包含发生时间（`observed_at`，事件自身携带）与采集时间（`collected_at`，由采集器戳记，两者独立记录，ABE-VIS-001 §3.3）：

```text
RuntimeEvent {
    execution_id: String,         // 执行实例标识
    event_id: String,             // 事件在执行内的标识
    kind: RuntimeEventKind,       // 事件种类
    observed_at: String,          // 事件发生时刻（RFC 3339，事件自身携带）
    payload: Value,               // 事件载荷（JSON，种类相关）
}
```

### 3.2 `RuntimeEventKind`

事件种类枚举，区分不同的运行时观测点：

| 种类 | 含义 |
|------|------|
| `ToolCall` | 工具调用 |
| `ToolResult` | 工具调用结果 |
| `StateTransition` | 状态转换 |
| `ActionDispatch` | 动作分发 |
| `DurableRecovery` | 持久化执行恢复 |
| `Emit` | 事件发射 |
| `Other` | 其他 |

## 4. 事件采集器：`RuntimeEventCollector`

### 4.1 职责

`RuntimeEventCollector` 负责增量采集运行时事件：

1. 为每个事件戳记采集时间与到达序号；
2. 按 `(execution_id, event_id)` 幂等去重（同一执行内仅保留首个重复 ID，后续重复被忽略）；
3. 记录重复事件诊断（`ABE-CONF-012` 家族：幂等重复 ID 忽略）；
4. 支持注入确定性时钟（`with_clock`），将“发生时间”与“采集时间”解耦，便于测试。

默认时钟为系统 UTC 时间；时钟不可用时降级为 `1970-01-01T00:00:00Z`（`ClockUnavailable` 的 far-future 处理，`unwrap_or` 语义）。

### 4.2 采集批次：`CollectionBatch`

```text
CollectionBatch {
    accepted: usize,     // 本批次接受的事件数（去重后）
    duplicates: usize,   // 本批次幂等忽略的重复数
    collected_at: String, // 本批次最后一枚采集时间戳（无事件时为空字符串）
}
```

### 4.3 事件源：`RuntimeEventSource`

`RuntimeEventSource` trait 定义增量事件源，`drain()` 仅返回自上次调用以来的新事件：

- `Vec<RuntimeEvent>`：一次性取走全部事件；
- `ReferenceRuntimeSource`：基于游标的引用运行时事件流适配器，每批仅交付新事件。

## 5. 执行时间线：`ExecutionTimeline`

`ExecutionTimeline` 将采集到的事件按**发生时序（occurrence time）**排序，产出 `TimelineEntry` 序列。时间线按发生时间排序，采集时间仅用于标记迟到与采集滞后，不参与排序。

```text
TimelineEntry {
    execution_id: String,
    event_id: String,
    kind: RuntimeEventKind,
    occurred_at: String,   // 事件自身的 observed_at
    collected_at: String,  // 采集器戳记的采集时间
    arrival_seq: u64,      // 到达序号
    payload: Value,
}
```

时间线不自行裁决乱序 / 缺失事件——该裁决属于 `ConformanceEngine`，时间线仅携带结论。

## 6. 动态可视化视图：`RuntimeViewKind`

R1.0 支持 5 种运行时动态视图：

| 视图 | 值 | 含义 |
|------|-----|------|
| 执行时间线 | `timeline` | 事件发生顺序 + 偏移 + 持续时间 |
| 运行时序列图 | `sequence` | Runtime / Agent / Policy / Tool 交互 |
| Agent 状态监视器 | `agent_state` | 状态转换轨迹 |
| 工具调用追踪 | `tool_trace` | 调用、拒绝、重试 |
| 持久化执行恢复 | `recovery` | 尝试边界 |

每个视图均从 `ExecutionTimeline` 投影，携带 `source_trace_digest` 与非空 `known_semantic_losses`，不重新裁决符合性。

## 7. 轨迹存储：`TraceStore`

`TraceStore`（`abe_storage::TraceStore`）提供轨迹的幂等追加持久化：

- 打开 / 创建 SQLite 轨迹存储；
- `append(collected_events)`：幂等写入，不改变事件内容；
- 返回插入条数；
- 存储路径由用户指定（`abe trace --store <path>`），不与项目存储混用。

## 8. CLI：`abe trace`

```
abe trace --events <events.json> --contract <contract.json> [--evidence <evidence.json>] [--payload-root <dir>] [--view <kind>...] [--store <path>] [--out-dir <dir>] [--json]
```

- `--events`：运行时事件文件（JSON 数组），事件的发生时间取自 `observed_at`；
- `--contract`：运行时契约文件，复用既有符合性裁决；
- `--evidence`：可选证据文件（JSON 数组）；
- `--payload-root`：证据载荷根目录，给定时重新计算 `integrity_digest`（`ABE-CONF-016`）；
- `--view`：`timeline` / `sequence` / `agent_state` / `tool_trace` / `recovery` / `all`，未给定时渲染全部视图；
- `--store`：可选轨迹存储路径，给定时将采集事件幂等写入；
- `--out-dir`：可选视图输出目录，未给定时打印到标准输出；
- `--json`：输出摘要与视图内容为 JSON。

未知视图名称直接失败，不进行静默回退。

## 9. 发生时间与采集时间语义

| 概念 | 来源 | 用途 |
|------|------|------|
| 发生时间（occurrence time） | 事件自身的 `observed_at` | 时间线排序、行为还原 |
| 采集时间（collection time） | 采集器戳记 | 标记迟到、采集滞后，不参与排序 |

两者独立记录，互不覆盖。时钟不可用时，采集时间降级为 Unix 纪元，不构造虚假的 epoch 0 时间戳。

## 10. 规范符合性要求

1. **派生视图**：每个动态视图必须携带 `source_trace_digest` 与非空 `known_semantic_losses`。
2. **不回馈符合性**：动态视图不得重新裁决符合性，不得进入 Conformance 四态裁决。
3. **幂等去重**：按 `(execution_id, event_id)` 去重，同一执行内仅保留首个重复 ID。
4. **发生时间优先**：时间线排序仅由发生时间决定，采集时间仅用于滞后标记。
5. **未知视图失败**：未知视图名称必须直接报错。
6. **TraceStore 幂等**：追加操作必须幂等，不改变事件内容。

## 11. 实施状态

| 项 | 状态 | 落点 |
|-----|------|------|
| `RuntimeEvent` / `RuntimeEventKind` | 已实现 | `crates/abe-conformance/src/events.rs` |
| `RuntimeEventCollector` / `CollectionBatch` | 已实现 | `crates/abe-conformance/src/trace.rs` |
| `ExecutionTimeline` / `TimelineEntry` | 已实现 | `crates/abe-conformance/src/trace.rs` |
| `RuntimeViewKind`（5 视图） | 已实现 | `crates/abe-conformance/src/trace_view.rs` |
| TraceStore（幂等追加） | 已实现 | `crates/abe-storage/src/confined.rs` |
| `abe trace` CLI | 已实现 | `crates/abe-cli/src/main.rs:724` `run_trace` |

---\n本规范由 ABE-VIS-001 §12 第 3 份配套规范生成。