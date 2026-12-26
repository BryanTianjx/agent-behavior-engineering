---
文档类型：工作包证据说明
工作包：P3 · Storage Safety 与 Windows 原生验证
任务：ABE-TD-015 ~ 018
建立日期：2026-12-26
状态：空（尚无任务级证据）
---

# P3 · Storage Safety 与 Windows 原生验证 · 证据区

本目录是 ABE-TD-015 ~ 018 的**实施侧证据**归档区。规范见
[`../README.md`](../README.md)（可复跑 / 可校验 / 不粉饰 三条硬规则）与
[`../../ABE-REMEDIATION-PLAN-R1.md`](../../ABE-REMEDIATION-PLAN-R1.md) §8。

## 预期产物

- `ABE-TD-015-junction-windows.out` — Windows **原生**执行输出（非 Linux 侧）
- `windows-env-fingerprint.md` — OS / cargo / 工具链版本指纹
- `reparse-matrix.md` — TD-016 reparse 变体矩阵（junction 之外）
- `symlink-swap-runs.md` — TD-017 竞态重复执行统计
- `cross-platform-diff.md` — TD-018 双平台逐条对照与差异约束
- `ABE-WINDOWS-STORAGE-SAFETY-REPORT-R1.0.md` — 工作包报告

## 当前状态

| 项 | 值 |
| --- | --- |
| 已归档任务数 | **1**（TD-015；TD-018 基线已取，任务为 `IN_PROGRESS`） |
| 已产出 `manifest.json` | **是**（原生 Windows 11，cmd.exe 调用 `D:\\abe-td015`） |
| 实测结果 | junction 负向 **5/5 通过**；`cargo test --workspace` **873 passed / 0 failed**（exit 0）；clippy **0 诊断** |
| 独立复核报告 | **未开始** —— 本目录是**实施侧**执行，按登记表 §7 规则 1 / 6 **不能**自行关闭任何行 |

> 独立复核方**不得**把实施侧证据当作复核结论；复核结论必须落在
> `docs/reviews/` 并登记进 `docs/reviews/README.md` 清单。
