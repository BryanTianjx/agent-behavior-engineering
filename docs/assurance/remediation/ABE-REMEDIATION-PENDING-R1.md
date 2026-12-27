# ABE-REMEDIATION-PENDING-R1 — 未完成整改任务统一计划

文档类型：未完成任务统一计划
版本：R1.0
基线 commit：`a808e9caa16bd91263b484af10e6f89a95f4f92a`（与 `ABE-REMEDIATION-PLAN-R1.md` 一致）
建立日期：2026-12-27
上位依据：`docs/assurance/remediation/ABE-REMEDIATION-PLAN-R1.md`（28 项任务基线）、`docs/assurance/remediation/ABE-REMEDIATION-TRACKER-R1.md`（状态跟踪表）
状态权威：`docs/architecture/assurance-gaps.md`（登记表 R1.25）

## 1. 目的与范围

本文档统一汇总 **28 项整改任务中尚未完成的全部任务**（OPEN / IN_PROGRESS），按阶段分组，给出每项任务的来源 finding、风险等级、依赖关系、所需证据和可判定的验收条件。

本文档**不替代** `ABE-REMEDIATION-PLAN-R1.md` 的任务基线，也不修改登记表 `docs/architecture/assurance-gaps.md`。本文档仅作为实施侧的执行清单；任务状态的正式升级（IMPLEMENTED → TESTED → VERIFIED → CLOSED）仍须遵循登记表 §7 规则 1/6，并由独立复核方裁定。

## 2. 总览：28 项任务完成度

|| 阶段 | 任务数 | TESTED | IN_PROGRESS | OPEN | 完成度 ||
||---|---|---|---|---|---|---|
|| P0 阶段 A · 真实 Runtime 集成 | 5 (TD-001~005) | 4 | 0 | 1 | 80% ||
|| P1 阶段 B-1 · Evidence Trust | 4 (TD-006~009) | 2 | 0 | 0 | 50% ||
|| P2 阶段 B-2 · Durable Execution | 5 (TD-010~014) | 2 | 0 | 3 | 40% ||
|| P3 阶段 B-3 · Storage Safety | 4 (TD-015~018) | 2 | 0 | 1 | 50% ||
|| P4 阶段 C · Release Assurance | 5 (TD-019~023) | 0 | 0 | 5 | 0% ||
|| P5 阶段 D · CI 与治理 | 5 (TD-024~028) | 0 | 0 | 5 | 0% ||
|| **合计（28）** | **28** | **10** | **0** | **15** | **~36%** ||

G 验收项（G1–G8）：全部 `NOT ASSESSED`（见第 4 节）。

## 3. 未完成任务详情（按阶段分组）

### 3.1 P1 阶段 B-1 · Evidence Trust（2 项 IMPLEMENTED，1 项 TESTED）

| ID | 任务 | 来源 finding | 风险 | 依赖 | 状态 | 所需证据 | 验收条件 |
|---|---|---|---|---|---|---|---|
| TD-007 | Evidence 完整性（负向） | ABE-001 / ABE-AUD-002-F01 / AUD3-F04 | P0 | TD-006 | IMPLEMENTED | 篡改 / 删除 / 截断 / 重排四类负向测试，全部被拒 | 同一录制输入下判定一致；篡改证据不得被判 CONFORMANT |
| TD-008 | Provenance 可信性 | AUD4-F08 / ABE-008（P3-4 限制） | P0 | TD-006, TD-004 | IMPLEMENTED | Provenance 8 阶段链对真实事件闭合；非测试构造事件 | “已断言”与“已核验”的结论分离；consumer 端验证 |
| TD-009 | Trust 边界 | AUD3-F05 / AUD5-F04 | P0 | TD-006, TD-007 | TESTED | 越权场景六类；producer 自述不得提权 | 生产者自称等级不得超过消费者侧确立等级 |

### 3.2 P2 阶段 B-2 · Durable Execution（2 项 TESTED，3 项 OPEN）

| ID | 任务 | 来源 finding | 风险 | 依赖 | 状态 | 所需证据 | 验收条件 |
|---|---|---|---|---|---|---|---|
| TD-010 | 崩溃一致性 | ABE-007 / ABE-AUD-002-F06 | P0 | — | TESTED | 崩溃点矩阵 | 崩溃点覆盖；恢复后状态一致 |
| TD-011 | 幂等恢复 | ABE-007 | P0 | TD-010 | OPEN | 幂等键消费后拒绝重复提交 | 同一 IdempotencyKey 不得重复执行 |
| TD-012 | 部分完成恢复 | AUD3-F06 / ABE-007 | P0 | TD-010 | OPEN | 部分完成记为 PARTIAL，带诊断码 | 部分完成不降级为成功；不盲体重试 |
| TD-013 | 外部副作用幂等保障 | ABE-007 / AUD3-F06 | P0 | TD-011 | OPEN | exactly-once 限定措辞成文 | 外部副作用不确定时不得盲目重试 |
| TD-014 | Indeterminate 状态处理 | AUD3-F06 / ABE-007 | P0 | TD-010 | TESTED | UNKNOWN / RECONCILIATION_REQUIRED | Indeterminate 进入对账；归结为 SUCCEEDED 或 FAILED_WITH_EFFECT |

### 3.3 P3 阶段 B-3 · Storage Safety（1 项 IMPLEMENTED，1 项 TESTED，1 项 OPEN）

| ID | 任务 | 来源 finding | 风险 | 依赖 | 状态 | 所需证据 | 验收条件 |
|---|---|---|---|---|---|---|---|
| TD-016 | Windows Reparse Point 验证 | AUD3-F12 / AUD4-F06 | P1 | TD-015 | IMPLEMENTED | Windows 原生 reparse point 负向测试 | 非 junction 的 reparse point 被拒绝 |
| TD-017 | Symlink Swap 竞态验证 | AUD3-F12 / AUD4-F06 | P1 | TD-015 | OPEN | 符号链接竞态场景负向测试 | 竞态下符号链接不被跟随 |
| TD-018 | 跨平台行为一致性 | AUD3-F11 / AUD4-F05 | P1 | TD-015 ~ TD-017 | TESTED | Linux 909/0 与原生 Windows 873/0 双平台基线；逐项差异归因 | 差异逐项登记为已知限制 |

TD-018 当前状态为 TESTED（双平台基线已取，逐项差异归因已登记为已知限制）。

### 3.4 P4 阶段 C · Release Assurance（5 项 OPEN）

| ID | 任务 | 来源 finding | 风险 | 依赖 | 状态 | 所需证据 | 验收条件 |
|---|---|---|---|---|---|---|---|
| TD-019 | Artifact Digest 复核 | ABE-010 / ABE-AUD-002-F10 / AUD5-F06 | P1 | — | OPEN | 发布清单（artifact digest + toolchain 版本 + policy decision）逐项可复现 | SBOM / binary digest 与源码一致 |
| TD-020 | Toolchain 证据固化 | AUD5-F09 | P1 | — | OPEN | 工具链版本与 checksum 锁定 | 外部工具（TLC / Alloy）版本固定并校验和验证 |
| TD-021 | Policy Decision 证据 | ABE-012 / AUD5-F10 | P1 | TD-019, TD-020 | OPEN | 83 条例外须重新核验 | 策略决策证据完整且可复核 |
| TD-022 | Release Evidence 完整性 | ABE-012 / ABE-AUD-002-F10 | P1 | TD-019 ~ TD-021 | OPEN | 发布证据清单完整 | 发布产物与源码一一对应 |
| TD-023 | 发布独立复核 | Issue #116 | P1 | TD-022 | OPEN | 复核方未参与实施；复核报告绑定 commit | 独立复核方签署 |

### 3.5 P5 阶段 D · CI 与治理（1 项 TESTED TD-024，4 项 OPEN）

| ID | 任务 | 来源 finding | 风险 | 依赖 | 状态 | 所需证据 | 验收条件 |
|---|---|---|---|---|---|---|---|
| TD-025 | CI 可复现性 | AUD3-F02 / AUD5-F02 | P2 | TD-024 | OPEN | 远端 GitHub Actions run 的 `runner_id > 0` / `steps > 0` | CI 在远端可复现运行 |
| TD-026 | main 分支保护 | AUD5-F01 | P2 | TD-024 | OPEN（外部能力阻塞） | 维护者配置并留拒绝操作证据 | 分支保护已生效；13 项 Required Status Checks |
| TD-027 | 双仓库状态核对 | 仓库治理（无独立登记行） | P2 | TD-024 | OPEN | GitHub / Forgejo / Forgejo LAN 关键 ref 一致 | 双仓库状态一致 |
| TD-028 | 最终工作区检查 | 仓库治理（无独立登记行） | P2 | TD-023 ~ TD-027 | OPEN | 工作区干净；绑定闭环提交 sha | 工作区干净；所有任务 CLOSED |

## 4. G 验收项状态（全部 NOT ASSESSED）

| 验收项 | 完成条件 | 当前判定 | 仍缺 |
|---|---|---|---|
| G1 Runtime Integration | 真实 Hermes E2E 套件存在且连续 3 次执行结论一致；事件含真实 session_id / tool_call_id；无 mock 替身 | NOT ASSESSED | 独立复核 ABE-REV-020 裁定未返回；远端 CI 证据缺 |
| G2 Evidence Trust | 密码学路径独立复核 PASS；篡改/删除/截断/重排四类负向测试全部被拒；无 P0/P1/P2 遗留 | NOT ASSESSED | TD-007~009 未完成；TD-006 独立复核未返回 |
| G3 Durable Execution | 崩溃注入恢复、重复恢复幂等、部分完成恢复三项独立复核通过；exactly-once 限定措辞已写入规范 | NOT ASSESSED | TD-010~014 全部未实施 |
| G4 Storage Safety | Windows 原生 junction / reparse / symlink-swap 负向测试全部被拒；行为差异已显式登记 | NOT ASSESSED | TD-016~018 未完成 |
| G5 Provenance | 真实执行 → Provenance 8 阶段链 → Evidence → Consumer 全链路闭合 | NOT ASSESSED | TD-008 独立复核未返回 |
| G6 Release Assurance | 发布清单逐项可复现；独立复核 PASS | NOT ASSESSED | TD-019~023 全部未实施 |
| G7 CI & Governance | 必要 CI 作业全绿；main 分支保护已生效并留证；GitHub / Forgejo 关键 ref 一致 | NOT ASSESSED | TD-025~028 未完成；远端 run 证据缺 |
| G8 Documentation | 本阶段全部报告、证据清单、复核结论归档进仓；登记表同步完成；闭环报告签署 | NOT ASSESSED | 全部前置 |

**G1–G8 全部满足，才可申请启动 REV-020。**

## 5. 阻塞登记

| 阻塞项 | 类型 | 影响 | 解除条件 | 负责人 |
|---|---|---|---|---|
| Codex `Not logged in` | 用户专属步骤 | TD-005 部分（第三方 Runtime 兼容性） | 用户完成 `codex login` | 用户 |
| main 分支保护未生效 | 外部能力阻塞 | TD-026 | 维护者配置并留拒绝操作证据 | 维护者 |
| 远端 CI run 证据缺失 | 外部能力 | TD-025 | GitHub Actions run 产出 `runner_id > 0` / `steps > 0` | 维护者 |
| Windows `/proc/self/fd` 缺失 | 平台限制 | TD-018 | 显式登记为已知限制并写入正式文档 | 实施方 + 复核方 |
| ADR 证据例外 83 条待核验 | 待核验 | TD-021 | 到期（2027-06-30）前重新核验 | 实施方 |

## 6. 后续执行顺序建议

按优先级从高到低：

1. **P1 Evidence Trust 补齐**（TD-007, TD-008, TD-009）：与 P0 核心信任链紧密相关，应优先完成。
2. **P2 Durable Execution 全部**（TD-010~TD-014）：5 项均为 OPEN，属 P0 阻断项，崩溃恢复和幂等恢复是可信执行的核心。
3. **P3 Storage Safety 剩余**（TD-016, TD-017）：TD-018 已 IN_PROGRESS，可同步推进差异归因。
4. **P4 Release Assurance 全部**（TD-019~TD-023）：发布独立复核依赖前面所有项。
5. **P5 CI 与治理 剩余**（TD-025~TD-028）：TD-026 需维护者操作，TD-025 需远端 CI 证据。

## 7. 已归档的计划文档

以下计划文档已标记 `[ARCHIVED 已归档]`，不再作为行动依据：

| 文档 | 归档原因 |
|---|---|
| `docs/plans/remediation-20261227.md` | 16 项任务（T1–T16）均已完成，见 git log 76179e9b…e09ac08e |
| `docs/plans/ABE-PLAN-001-hardening-implementation-plan-r1.0.md` | 已被 ABE-AUD-002 取代，仅保留用于追溯 Issue #4–#15 的原始拆分依据 |
| `docs/assurance/remediation/ABE-TD-003-PLAN-R1.md` | T1–T7 已全部实施，ABE-TD-003 状态：TESTED |

## 8. 仍在使用的文档（不归档）

| 文档 | 角色 |
|---|---|
| `docs/assurance/remediation/ABE-REMEDIATION-PLAN-R1.md` | 28 项任务基线，当前状态权威来源 |
| `docs/assurance/remediation/ABE-REMEDIATION-TRACKER-R1.md` | 状态跟踪表，唯一实时状态来源 |
| `docs/assurance/closure/ABE-ASSURANCE-CLOSURE-REPORT.md` | G1–G8 闭环报告骨架，待独立复核方签署 |
