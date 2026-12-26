---
文档类型：工作包证据说明
工作包：P0 · 真实 Runtime 集成
任务：ABE-TD-001 ~ 005
建立日期：2026-12-26
状态：空（尚无任务级证据）
---

# P0 · 真实 Runtime 集成 · 证据区

本目录是 ABE-TD-001 ~ 005 的**实施侧证据**归档区。规范见
[`../README.md`](../README.md)（可复跑 / 可校验 / 不粉饰 三条硬规则）与
[`../../ABE-REMEDIATION-PLAN-R1.md`](../../ABE-REMEDIATION-PLAN-R1.md) §8。

## 预期产物

- `raw-stream/*.jsonl` — 真实 `hermes chat --format stream-json` 的**未经修改**原始事件流
- `toolcall-binding.md` — TD-002 的 `(execution_id, tool_call_id)` 绑定对照表
- `recovery-cases.md` — TD-003 三类异常（失败 / 部分完成 / 进程重启）的恢复结论
- `provenance-chain.md` — TD-004 的 8 阶段链逐阶段取证
- `runtime-capability-matrix.md` — TD-005 的能力对照表（三态：实测成立 / 契约声明 / 未知）
- `ABE-RUNTIME-INTEGRATION-E2E-REPORT-R1.0.md` — 工作包报告

## 当前状态

| 项 | 值 |
| --- | --- |
| 已归档任务数 | **3**（TD-001 / TD-002 / TD-004） |
| 已产出 `manifest.json` | **是**（4 条命令 + 5 个产物摘要） |
| 原始捕获 | **2 份**真实 `hermes` 会话流（`074a8e4d…c5` / `f2b93fb1…89`） |
| 实施侧报告 | **是**（`ABE-RUNTIME-INTEGRATION-E2E-REPORT-R1.0.md`），含 7 条范围限制 |
| 独立复核报告 | **已发起**（`ABE-REV-020`，2026-12-26），**裁定未返回** → 本目录内容**不得**被引用为 `VERIFIED` |

> 独立复核方**不得**把实施侧证据当作复核结论；复核结论必须落在
> `docs/reviews/` 并登记进 `docs/reviews/README.md` 清单。
