# Petri Net 分析 fixtures（POC-014）

本目录提供 ABE-ENG-001 §12.4 **POC-014「Petri Net 并发分析：至少一个死锁/可达性
用例」** 的可复跑输入。

| 文件 | 类型 | 覆盖的方向 | 期望结论 |
| --- | --- | --- | --- |
| `mutual-wait.petri.json` | 直接给出的 P/T 网 | 死锁 | A/B 互等资源：`{a_hold, b_hold}` 是**可达**且无迁移使能的标记 ⇒ **死锁**（同时 A 先完成、B 先完成两条路径存在，6 个可达标记、2 个终态标记） |
| `stuck-state.ir.json` | Canonical IR | 死锁（经投影） | `CREATED → STUCK`，`STUCK` 非终态且无出边 ⇒ **死锁** |
| `reachable-flow.ir.json` | Canonical IR | 可达性（正向） | `CREATED → DONE`（终态）：全部位置可达、可正常结束、**无死锁** |
| `unreachable-state.ir.json` | Canonical IR | 可达性（负向） | `ORPHAN` 无入边 ⇒ **不可达**；终态 `DONE` 无出边但**不是**死锁 |

## 为什么两种输入形式都存在

- **P/T 网直给**：IR v0.1 的状态转换是单源单目标，投影结果是 1-safe 状态机，
  无法表达「两个进程各自持有资源再互相等待」这类真正的并发死锁。因此死锁分析器
  必须能接受**独立于 IR 的网结构**输入，否则「死锁分析」只是在检查「有没有
  非终态死路」。
- **IR 投影**：验证 `project_to_petri_net` 与投影语义（初始标记、终态位置、
  省略维度声明）确实能被分析器消费。

## 判读规则（与 `abe-analysis-petri` 一致）

- **可达性**：标记图上从初始标记出发能到达的位置。
- **死锁**：可达标记中没有任何迁移使能，**且**该标记不是终态标记
  （没有标记为 `final_marking` 的位置持有 token）。
  终态位置持有 token 而无出边属于**正常结束**，不是死锁。
- **有界探索**：标记数有上限（默认 10 000）。一旦截断，结论即为 `UNKNOWN`，
  不得把「没找到死锁」当成「无死锁」（ABE-ENG-001 §8.3）。

## 已知事实：`examples/tool-agent/canonical-ir.json` 的 `CANCELLED` 不可达

用 `examples/tool-agent/canonical-ir.json` 跑可达性分析时，唯一不可达的位置是
`place_CANCELLED`：该 IR 中没有任何 `transition.target_state == "CANCELLED"`，
因此该状态在投影后既没有入边也没有出边。这是**示例模型本身的缺口**
（ABE-ENG-001 §12.2 要求「Any permitted state -> FAILED / CANCELLED」，但示例
IR 只实现了到 `FAILED` 的转换），不是分析器缺陷。本卡按「发现缺陷先记录、不擅自
扩大范围」处理：不修改该示例 IR，只把事实固化为测试断言
（`tool_agent_ir_deadlocks_nowhere_and_only_cancelled_is_unreachable`）。

## 复跑

```bash
cargo test -p abe-analysis-petri
# 通过 CLI 观察结论（进程内分析，无外部工具依赖）
./target/debug/abe verify --ir fixtures/petri/stuck-state.ir.json --verifier petri
./target/debug/abe verify --ir fixtures/petri/reachable-flow.ir.json --verifier petri --property deadlock
./target/debug/abe verify --ir fixtures/petri/reachable-flow.ir.json --verifier petri --property reachability
```
