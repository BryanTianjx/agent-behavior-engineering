---
文档类型：工作包证据说明
工作包：P2 · Durable Execution
任务：ABE-TD-010 ~ 014
建立日期：2026-12-26
状态：空（尚无任务级证据）
---

# P2 · Durable Execution · 证据区

本目录是 ABE-TD-010 ~ 014 的**实施侧证据**归档区。规范见
[`../README.md`](../README.md)（可复跑 / 可校验 / 不粉饰 三条硬规则）与
[`../../ABE-REMEDIATION-PLAN-R1.md`](../../ABE-REMEDIATION-PLAN-R1.md) §8。

## 预期产物

- `crash-point-matrix.md` — TD-010 崩溃点矩阵与恢复结论
- `idempotency-scope.md` — TD-011 幂等键作用域与重复执行观测
- `partial-completion.md` — TD-012 部分完成轨迹与逐 ToolCall 结论
- `side-effect-consistency.md` — TD-013 外部副作用一致性论证
- `indeterminate-matrix.md` — TD-014 不确定来源 × 状态落点矩阵
- `ABE-DURABLE-EXECUTION-VERIFICATION-REPORT-R1.0.md` — 工作包报告（含 exactly-once 限定措辞成文引用）

## 当前状态

| 项 | 值 |
| --- | --- |
| 已归档任务数 | 0 |
| 已产出 `manifest.json` | 否 |
| 独立复核报告 | 未开始（复核产物归档 `docs/reviews/`，不在本目录） |

> 独立复核方**不得**把实施侧证据当作复核结论；复核结论必须落在
> `docs/reviews/` 并登记进 `docs/reviews/README.md` 清单。
