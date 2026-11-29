# Research Agent 示例（PoC 场景 B）

对应 ABE-IMPL-001 §3 场景 B：分解研究任务、并行检索、汇总、处理冲突。

**状态：已落地**（Canonical IR、需求集与轨迹样例；不含 HTN/PDDL 规划器）。

## 目录

| 路径 | 内容 |
| --- | --- |
| `canonical-ir.json` | Canonical IR（唯一权威行为语义来源） |
| `requirements/requirements.yaml` | 需求集与不变量（id 与 IR 一一对应） |
| `fixtures/success/` | 双来源一致、发布成功的轨迹 |
| `fixtures/conflict/` | 双来源冲突、经人工决议后发布的轨迹 |
| `fixtures/unknown-outcome/` | 一条检索分支结果未知（`UNKNOWN_OUTCOME`）、结论标记未核实的轨迹 |

每个 fixture 目录含 `events.json`、`evidence.json` 与 `payloads/`；证据信封的
`integrity_digest` 是 `payloads/` 下对应文件字节的 sha256（可用 `sha256sum` 复核）。

## 行为结构

- 必需模型（ABE-IMPL-001 §3）：HTN、BPMN、MSC、SDL、Petri Net；形式化重点是
  Petri Net 并发分析 —— 研究 Agent 涉及**并行检索**与**冲突处理**，因此 Petri 网
  投影（并发与同步）是必需模型而非推荐模型。
- 状态机骨架：
  `CREATED → DECOMPOSING → {SEARCHING_PRIMARY, SEARCHING_SECONDARY} → AGGREGATING
   → {PUBLISHING, CONFLICT_REVIEW} → REPORTED`，失败走 `ABORTED`。
- `AGGREGATING` 检出冲突时进入等待态 `CONFLICT_REVIEW`，必须由人工
  （`EV-CONFLICT`：`human_approval`，生产者 `analyst`）作出显式决议后才允许发布。
- 两条检索分支各有独立证据要求（`EV-SOURCES-PRIMARY` 绑定 `source-index`，
  `EV-SOURCES-SECONDARY` 绑定 `archive`），单来源无法填满两条要求。

## 不变量

- `I1` 先分解、后检索。
- `I2` `REPORTED` 需要两条检索分支的证据，或显式标记未核实。
- `I3` 冲突必须经过 `CONFLICT_REVIEW` 才能发布。
- `I4` 结果未知的分支不得自动重试，也不计入交叉核实。

## 验证

```bash
./target/debug/abe validate --ir examples/research-agent/canonical-ir.json
cargo test -p abe-cli --test example_packs
```

`example_packs` 会用本示例 IR 编译出 Runtime Contract，再对三个轨迹 fixture 做
符合性检查：`success` / `conflict` → `CONFORMANT`；`unknown-outcome` → `PARTIAL`
（缺 `EV-SOURCES-SECONDARY`，`ABE-CONF-010`），不会因为「发布了报告」就判为完整符合。

## 已知限制

- 不含 HTN/PDDL 规划器：`tasks.subtask_refs` 只是声明，分解过程由动作描述承载
  （规划器属后续阶段）。
- 轨迹 fixture 是手写的合法轨迹，用于符合性检查，不是参考 Runtime 的执行产物。
