---
文档类型：工作包证据说明
工作包：P4 · Release Assurance
任务：ABE-TD-019 ~ 023
建立日期：2026-12-26
状态：实施侧证据已产出并复校 (TD-019~022 TESTED，2026-12-29)，TD-023 待独立复核
---
# P4 · Release Assurance · 证据区

本目录是 ABE-TD-019 ~ 023 的**实施侧证据**归档区。规范见
[`../README.md`](../README.md)（可复跑 / 可校验 / 不粉饰 三条硬规则）与
[`../../ABE-REMEDIATION-PLAN-R1.md`](../../ABE-REMEDIATION-PLAN-R1.md) §8。

## 预期产物

- `artifact-manifest.txt` + 摘要复算记录 — TD-019
- `toolchain-locks.md` — TD-020 工具链版本与摘要证据
- `policy-decisions.md` — TD-021 策略决策表与篡改负向输出
- `release-evidence-checklist.md` — TD-022 发布证据三件套核对
- `ABE-RELEASE-ASSURANCE-REPORT-R1.0.md` — 工作包报告（复核结论另见 `docs/reviews/`）

## 当前状态

| 项 | 值 |
|---|---|
| 已归档任务数 | 4 (TD-019 ~ 022 实施侧证据已产出并复校，状态 TESTED) |
| 已产出 `manifest.json` | 是（四项制品摘要均为实测值，非占位符） |
| 摘要自检门禁 | `python3 scripts/check_evidence_manifest.py`（fail-closed；CI job `evidence-manifest`） |
| 独立复核报告 | 未开始（TD-023 需独立复核方，产物归档 `docs/reviews/`，不在本目录） |

实施侧证据已就绪，可供独立复核方复核。TD-023 发布独立复核须由**未参与 TD-019~022 任何实现**的独立复核方完成，复核报告归档 `docs/reviews/` 并登记进 `docs/reviews/README.md` 清单。

> 独立复核方**不得**把实施侧证据当作复核结论；复核结论必须落在
> `docs/reviews/` 并登记进 `docs/reviews/README.md` 清单。
