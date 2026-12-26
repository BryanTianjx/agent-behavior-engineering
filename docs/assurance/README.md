---
文档类型：治理目录说明
基线：main @ 7900220（2026-12-26）
建立日期：2026-12-26
---

# ABE 保障与整改追踪目录

本目录是 **ABE Assurance Remediation & Closure Phase（保障整改与闭环阶段）** 的统一追踪根目录。
它承接 `docs/reviews/ABE-REV-019-INDEPENDENT-REVIEW_R1.0.md` 的复核结论，把 28 项整改任务
转化为**可执行、可验收、可审计**的任务基线。

本目录**不替代**既有治理文档，只做聚合与推进：

| 本目录内容 | 与既有文档的关系 |
| --- | --- |
| `REV-019/findings.md` | 从 REV-019 复核报告派生的**结构化发现表**（逐条落到登记表行与 Issue） |
| `remediation/ABE-REMEDIATION-PLAN-R1.md` | 28 项任务的**执行基线**：依赖、验收条件、证据要求 |
| `remediation/ABE-REMEDIATION-TRACKER-R1.md` | 任务**状态跟踪表**（唯一实时状态来源） |
| `remediation/evidence/` | 各工作包的**证据归档区**（按工作包分目录） |
| `closure/ABE-ASSURANCE-CLOSURE-REPORT.md` | 阶段**闭环报告**骨架（G1–G8 逐项裁定） |

## 1. 权威性边界（重要）

本目录是**推进视图**，不是状态权威来源。状态权威仍在既有治理链上：

1. **发现是否成立** → `docs/reviews/ABE-REV-019-INDEPENDENT-REVIEW_R1.0.md`（独立复核报告，冻结基线 `52dc1c4`）
2. **每条 finding 的当前状态与归属** → `docs/architecture/assurance-gaps.md`（登记表，当前 R1.25）
3. **状态升级的合法性** → 登记表 §7 规则 1（必须有复核产物 + 被复核 commit sha）与 §7 规则 6（`已闭环` 仅可用于 `VERIFIED`）
4. **复核产物的写法与独立性要求** → `docs/reviews/README.md`（6 条规则）
5. **阶段门禁定义（Gate A–D）** → `docs/roadmaps/ABE-ROADMAP-002_Engineering-Assurance-Closure_R1.0.md` §3

因此本目录中的任何状态标记**都不能**单独把登记表某行从 `待重新验证` 升为 `已闭环`。
任务状态与登记表行状态是两套状态，必须分别维护（见计划 §3）。

## 2. 目录结构

```plaintext
docs/assurance/
├── README.md                              # 本文件
├── REV-019/
│   ├── review-report.md                   # 指向权威副本的索引（不是副本）
│   └── findings.md                        # 结构化发现表
├── remediation/
│   ├── ABE-REMEDIATION-PLAN-R1.md         # 执行基线
│   ├── ABE-REMEDIATION-TRACKER-R1.md      # 状态跟踪表
│   └── evidence/
│       ├── README.md                      # 证据归档规范
│       ├── runtime-integration/           # P0
│       ├── evidence-trust/                # P1
│       ├── durable-execution/             # P2
│       ├── storage-safety/                # P3
│       ├── release-assurance/             # P4
│       └── ci-governance/                 # P5
└── closure/
    └── ABE-ASSURANCE-CLOSURE-REPORT.md    # 闭环报告骨架
```

## 3. 两条必须遵守的约束

1. **不得把 REV-019 报告搬进本目录。** 权威副本在
   `docs/reviews/ABE-REV-019-INDEPENDENT-REVIEW_R1.0.md`；登记表 R1.25 §8 与
   `docs/reviews/README.md` 清单都以该路径为证据锚点。移动会打断这两处锚点。
   本目录的 `REV-019/review-report.md` 只是**索引**，明确指向权威副本。
2. **不得在本目录内改写审计结论。** 本目录只能新增「发现→任务」的映射与推进记录；
   若复核结论本身有误，须由独立复核方出具新轮次复核报告（`docs/reviews/` 命名规则：`R2` / `R3` 保留各轮）。

## 4. 变更记录

| 版本 | 日期 | 变更 | 依据 |
| --- | --- | --- | --- |
| R1.1 | 2026-12-26 | 目录进入**实施**状态：ABE-TD-001 / 002 / 004 / 015 / 024 达到 `TESTED`，ABE-TD-018 `IN_PROGRESS`；三份证据清单与一份实施报告已归档；独立复核 `ABE-REV-020` 已发起（裁定未返回） | `docs/assurance/remediation/ABE-REMEDIATION-TRACKER-R1.md` R1.2；`evidence/*/manifest.json` |
| R1.0 | 2026-12-26 | 建立保障与整改追踪目录；建立执行基线、跟踪表、证据区与闭环报告骨架 | `docs/reviews/ABE-REV-019-INDEPENDENT-REVIEW_R1.0.md`；`docs/architecture/assurance-gaps.md` R1.25 |
