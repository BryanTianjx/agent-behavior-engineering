---
文档类型：工作包证据说明
工作包：P1 · Evidence Trust
任务：ABE-TD-006 ~ 009
建立日期：2026-12-26
状态：空（尚无任务级证据）
---

# P1 · Evidence Trust · 证据区

本目录是 ABE-TD-006 ~ 009 的**实施侧证据**归档区。规范见
[`../README.md`](../README.md)（可复跑 / 可校验 / 不粉饰 三条硬规则）与
[`../../ABE-REMEDIATION-PLAN-R1.md`](../../ABE-REMEDIATION-PLAN-R1.md) §8。

## 预期产物

- `ABE-EVIDENCE-TRUST-REVIEW-R1.0.md` — 独立复核报告（另需归档进 `docs/reviews/`）
- `crypto-path-run.md` — TD-006 六条链路（锚点缺失 / 轮换 / 撤销 / 过期 / kind 绑定 / 收据私有）复跑输出
- `tamper-matrix.md` — TD-007 四类变异（篡改 / 删除 / 截断 / 重排）用例与 mutation 敏感性实测
- `assertion-vs-verification.md` — TD-008 绑定层与核验层结论分离表
- `privilege-escalation-matrix.md` — TD-009 六类越权场景（越权被拒 + 合法通过的成对证据）

## 当前状态

| 项 | 值 |
| --- | --- |
| 已归档任务数 | 0 |
| 已产出 `manifest.json` | 否 |
| 独立复核报告 | 未开始（复核产物归档 `docs/reviews/`，不在本目录） |

> 独立复核方**不得**把实施侧证据当作复核结论；复核结论必须落在
> `docs/reviews/` 并登记进 `docs/reviews/README.md` 清单。
