---
文档类型：证据归档规范
版本：R1.0
建立日期：2026-12-26
---

# 证据归档区

本目录存放 **ABE Assurance Remediation & Closure Phase** 各工作包的**任务级证据**。
它与 `docs/reviews/`（**独立复核产物**）是两类东西，不可混淆：

| 目录 | 放什么 | 谁写 | 规则 |
| --- | --- | --- | --- |
| `docs/assurance/remediation/evidence/`（本目录） | **实施侧**证据：原始输出、夹具、复跑日志、证据清单 | 实施方 | 计划 §8 规范 |
| `docs/reviews/` | **复核侧**结论：独立复核报告 | 独立复核方 | `docs/reviews/README.md` 六条规则 |

复核方在复核时**引用**本目录的证据，但不把实施侧证据当作复核结论。

## 目录

| 目录 | 工作包 | 任务 |
| --- | --- | --- |
| `runtime-integration/` | P0 真实 Runtime 集成 | ABE-TD-001 ~ 005 |
| `evidence-trust/` | P1 Evidence Trust | ABE-TD-006 ~ 009 |
| `durable-execution/` | P2 Durable Execution | ABE-TD-010 ~ 014 |
| `storage-safety/` | P3 Storage Safety | ABE-TD-015 ~ 018 |
| `release-assurance/` | P4 Release Assurance | ABE-TD-019 ~ 023 |
| `ci-governance/` | P5 CI 与治理 | ABE-TD-024 ~ 028 |

## 每目录必备

```plaintext
<work-package>/
├── README.md        # 该工作包的证据说明与当前状态
├── manifest.json    # 机器可读清单（必需，见计划 §8.2）
└── <产物>
```

## 三条硬规则（详见计划 §8.3）

1. **可复跑**：每条命令第三方可独立执行；不可复跑的必须写明原因。
2. **可校验**：每个产物给 sha256；报告里的每个数字都能追到某条命令输出。
3. **不粉饰**：`limitations` 必须列出未覆盖范围——**空数组不等于「无限制」**。
