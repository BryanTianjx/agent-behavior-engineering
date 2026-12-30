---
文档类型：未完成任务统一计划
版本：R1.2
基线 commit：`a808e9caa16bd91263b484af10e6f89a95f4f92a`（与 `ABE-REMEDIATION-PLAN-R1.md` 一致）
建立日期：2026-12-27
最近校正：2026-12-30（§2 完成度表、§3 逐任务状态、§4 验收项状态全部改为**从 Tracker §3 重算**；新增 `scripts/check_status_sync.py` 门禁，见 ABE-DOC-001；同日阶段 3 恢复推进后 TD-016 / TD-017 由 `IMPLEMENTED` 升 `TESTED`，§2 / §3.3 / §4 已同步）
上位依据：`docs/assurance/remediation/ABE-REMEDIATION-PLAN-R1.md`（28 项整改任务基线）、`docs/assurance/remediation/ABE-REMEDIATION-TRACKER-R1.md`（状态跟踪表）
状态权威：`docs/architecture/assurance-gaps.md`（登记表 R1.25）

---

## 1. 目的与范围

本文档统一汇总 **29 项任务中尚未完成的全部任务**（OPEN / IN_PROGRESS / IMPLEMENTED），按阶段分组，给出每项任务的来源 finding、风险等级、依赖关系、所需证据和可判定的验收条件。

> **口径**：29 项 = 28 项整改基线（TD-001 ~ TD-028）+ 1 项治理任务（ABE-DOC-001，2026-12-30 追加）。整改基线本身未增删。

本文档**不替代** `ABE-REMEDIATION-PLAN-R1.md` 的任务基线，也不修改登记表 `docs/architecture/assurance-gaps.md`。本文档仅作为实施侧的执行清单；任务状态的正式升级（IMPLEMENTED → TESTED → VERIFIED → CLOSED）仍须遵循登记表 §7 规则 1/6，并由独立复核方裁定。

> **本文档的状态列不得手写。** §2 完成度表、§3 逐任务状态、§4 验收项状态单元均由
> `scripts/check_status_sync.py` 以 `ABE-REMEDIATION-TRACKER-R1.md` §3 为唯一权威**重算比对**，
> 任何不一致即门禁失败（exit 1）。

## 2. 总览：29 项任务完成度

|| 阶段 | 任务数 | OPEN | IN_PROGRESS | IMPLEMENTED | TESTED | VERIFIED | CLOSED | 完成度 ||
||---|---|---|---|---|---|---|---|---|
|| P0 阶段 A · 真实 Runtime 集成 | 5 (TD-001~005) | 0 | 0 | 0 | 5 | 0 | 0 | 100% ||
|| P1 阶段 B-1 · Evidence Trust | 4 (TD-006~009) | 0 | 0 | 0 | 4 | 0 | 0 | 100% ||
|| P2 阶段 B-2 · Durable Execution | 5 (TD-010~014) | 0 | 0 | 0 | 5 | 0 | 0 | 100% ||
|| P3 阶段 B-3 · Storage Safety | 4 (TD-015~018) | 0 | 0 | 0 | 4 | 0 | 0 | 100% ||
|| P4 阶段 C · Release Assurance | 5 (TD-019~023) | 1 | 0 | 0 | 4 | 0 | 0 | 80% ||
|| P5 阶段 D · CI 与治理 | 5 (TD-024~028) | 2 | 0 | 0 | 3 | 0 | 0 | 60% ||
|| P6 阶段 E · 文档治理 | 1 (DOC-001) | 0 | 0 | 0 | 1 | 0 | 0 | 100% ||
|| **合计（29）** | **29** | **3** | **0** | **0** | **26** | **0** | **0** | **~90%** ||

G 验收项（G1–G8）：全部 `NOT ASSESSED`（见第 4 节）。**完成度 = TESTED / 任务数**；`VERIFIED` / `CLOSED` 仍为 0，因为独立复核（TD-023）尚未返回裁定。

## 3. 未完成任务详情（按阶段分组）

### 3.1 P1 阶段 B-1 · Evidence Trust（4 项 TESTED）

| ID | 任务 | 来源 finding | 风险 | 依赖 | 状态 | 所需证据 | 验收条件 |
|---|---|---|---|---|---|---|---|
| TD-007 | Evidence 完整性（负向） | ABE-001 / ABE-AUD-002-F01 / AUD3-F04 | P0 | TD-006 | TESTED | 篡改 / 删除 / 截断 / 重排四类负向测试，全部被拒 | 同一录制输入下判定一致；篡改证据不得被判 CONFORMANT |
| TD-008 | Provenance 可信性 | AUD4-F08 / ABE-008（P3-4 限制） | P0 | TD-006, TD-004 | TESTED | Provenance 8 阶段链对真实事件闭合；非测试构造事件 | “已断言”与“已核验”的结论分离；consumer 端验证 |
| TD-009 | Trust 边界 | AUD3-F05 / AUD5-F04 | P0 | TD-006, TD-007 | TESTED | 越权场景六类；producer 自述不得提权 | 生产者自称等级不得超过消费者侧确立等级 |

### 3.2 P2 阶段 B-2 · Durable Execution（5 项 TESTED）

| ID | 任务 | 来源 finding | 风险 | 依赖 | 状态 | 所需证据 | 验收条件 |
|---|---|---|---|---|---|---|---|
| TD-010 | 崩溃一致性 | ABE-007 / ABE-AUD-002-F06 | P0 | — | TESTED | 崩溃点矩阵 | 崩溃点覆盖；恢复后状态一致 |
| TD-011 | 幂等恢复 | ABE-007 | P0 | TD-010 | TESTED | 幂等键消费后拒绝重复提交 | 同一 IdempotencyKey 不得重复执行 |
| TD-012 | 部分完成恢复 | AUD3-F06 / ABE-007 | P0 | TD-010 | TESTED | 部分完成记为 PARTIAL，带诊断码 | 部分完成不降级为成功；不盲体重试 |
| TD-013 | 外部副作用幂等保障 | ABE-007 / AUD3-F06 | P0 | TD-011 | TESTED | exactly-once 限定措辞成文 | 外部副作用不确定时不得盲目重试 |
| TD-014 | Indeterminate 状态处理 | AUD3-F06 / ABE-007 | P0 | TD-010 | TESTED | UNKNOWN / RECONCILIATION_REQUIRED | Indeterminate 进入对账；归结为 SUCCEEDED 或 FAILED_WITH_EFFECT |

### 3.3 P3 阶段 B-3 · Storage Safety（4 项 TESTED）

| ID | 任务 | 来源 finding | 风险 | 依赖 | 状态 | 所需证据 | 验收条件 |
|---|---|---|---|---|---|---|---|
| TD-016 | Windows Reparse Point 验证 | AUD3-F12 / AUD4-F06 | P1 | TD-015 | TESTED | `crates/abe-storage/tests/windows_reparse_boundaries.rs`（10 例 + `ABE-REPARSE-CAPABILITIES` 能力声明）+ `scripts/check_reparse_coverage.py`（覆盖门禁，12 条用例）+ `docs/assurance/remediation/evidence/storage-safety/manifest.json` | 非 junction 的 reparse point 被拒绝；**10 个变体每一个都在原生 Windows 上真实执行过**（两台互补主机合计） |
| TD-017 | Symlink Swap 竞态验证 | AUD3-F12 / AUD4-F06 | P1 | TD-015 | TESTED | 同 TD-016 的套件 + 覆盖门禁；CI 原生 Windows runner 上**六个符号链接竞态/负向用例全部真实执行**（含正向对照，证明未受约束写入确实会逃逸） | 竞态下符号链接不被跟随 |
| TD-018 | 跨平台行为一致性 | AUD3-F11 / AUD4-F05 | P1 | TD-015 ~ TD-017 | TESTED | Linux 909/0 与原生 Windows 873/0 双平台基线；逐项差异归因 | 差异逐项登记为已知限制 |

TD-016 / TD-017 已于 2026-12-30（阶段 3 恢复推进）由 `IMPLEMENTED` 升 `TESTED`：覆盖判定改为**可判定**——测试文件声明每个变体所需能力（`ABE-REPARSE-CAPABILITIES`），门禁 `scripts/check_reparse_coverage.py` 逐变体判定（既未执行又未报 skip → FAIL；`junction` 能力被 skip → 永远 FAIL；`privilege` / `wsl` 被 skip → 报告并附原因，仅 `--require-capability` 指定时才 FAIL）。**两台互补主机**合计使 10 个变体每一个都在原生 Windows 上真实执行过：CI 原生 Windows runner（持 `SeCreateSymbolicLinkPrivilege`、无 WSL）覆盖 7 个符号链接变体 + 1 个 junction 竞态，参考主机（WSL 可用、无符号链接权限）覆盖 2 个 one-way junction 变体。CI 侧覆盖门禁已翻 fail-closed（`--require-capability privilege`）。

**残余缺口（如实登记，不因升级而抹去）**：① 自定义 reparse tag / cloud placeholder / volume mount point 未覆盖；② 已覆盖变体只验证**拒绝路径**，不验证「跟随后逃逸」路径；③ 竞态与路径分量用例断言的是安全属性而非特定诊断码，对逐项与组合 mutation **均不敏感**（拒绝会迁移到另一层），故「不被跟随」属性在本模块未被单独证伪；④ 真实交换次数仅个位数到十位数（`mklink /J` 为进程启动）。

### 3.4 P4 阶段 C · Release Assurance（4 项 TESTED，1 项 OPEN）

| ID | 任务 | 来源 finding | 风险 | 依赖 | 状态 | 所需证据 | 验收条件 |
|---|---|---|---|---|---|---|---|
| TD-019 | Artifact Digest 复核 | ABE-010 / ABE-AUD-002-F10 / AUD5-F06 | P1 | — | TESTED | 发布清单（artifact digest + toolchain 版本 + policy decision）逐项可复现 | SBOM / binary digest 与源码一致 |
| TD-020 | Toolchain 证据固化 | AUD5-F09 | P1 | — | TESTED | 工具链版本与 checksum 锁定 | 外部工具（TLC / Alloy）版本固定并校验和验证 |
| TD-021 | Policy Decision 证据 | ABE-012 / AUD5-F10 | P1 | TD-019, TD-020 | TESTED | 1 条例外覆盖 83 条证据引用，到期须重新核验 | 策略决策证据完整且可复核 |
| TD-022 | Release Evidence 完整性 | ABE-012 / ABE-AUD-002-F10 | P1 | TD-019 ~ TD-021 | TESTED | 发布证据清单完整 | 发布产物与源码一一对应 |
| TD-023 | 发布独立复核 | Issue #116 | P1 | TD-022 | OPEN | 复核方未参与实施；复核报告绑定 commit | 独立复核方签署 |

### 3.5 P5 阶段 D · CI 与治理（3 项 TESTED，2 项 OPEN）

| ID | 任务 | 来源 finding | 风险 | 依赖 | 状态 | 所需证据 | 验收条件 |
|---|---|---|---|---|---|---|---|
| TD-025 | CI 可复现性 | AUD3-F02 / AUD5-F02 | P2 | TD-024 | TESTED | 远端 GitHub Actions run `52535949089`（main @ `65c3776a`，20/20 job 全绿，runner_id / steps 均 > 0） | CI 在远端可复现运行 |
| TD-026 | main 分支保护 | AUD5-F01 | P2 | TD-024 | OPEN（外部能力阻塞） | 维护者配置并留拒绝操作证据 | 分支保护已生效；13 项 Required Status Checks |
| TD-027 | 双仓库状态核对 | 仓库治理（无独立登记行） | P2 | TD-024 | TESTED | `git ls-remote --heads github` 与 `--heads forgejo`：均只剩 `refs/heads/main` | 双仓库状态一致 |
| TD-028 | 最终工作区检查 | 仓库治理（无独立登记行） | P2 | TD-023 ~ TD-027 | OPEN | 工作区干净；绑定闭环提交 sha | 工作区干净；所有任务 CLOSED |

### 3.6 P6 阶段 E · 文档治理（1 项 TESTED）

| ID | 任务 | 来源 finding | 风险 | 依赖 | 状态 | 所需证据 | 验收条件 |
|---|---|---|---|---|---|---|---|
| DOC-001 | 跨文档状态同步 | 本轮路线图阶段 4 | P1 | — | TESTED | `scripts/check_status_sync.py` + 用例；本文档 §2/§3/§4 与闭环报告 §2.1 均改为可重算状态单元 | 三处文档的状态与 Tracker §3 逐项一致，且不一致即门禁失败 |

## 4. G 验收项状态（全部 NOT ASSESSED）

| 验收项 | 完成条件 | 当前判定 | Tracker §3 状态 | 仍缺 |
|---|---|---|---|---|
| G1 Runtime Integration | 真实 Hermes E2E 套件存在且连续 3 次执行结论一致；事件含真实 session_id / tool_call_id；无 mock 替身 | NOT ASSESSED | TD-001~005: 5 TESTED | 独立复核 ABE-REV-020 裁定未返回；live 用例受 `ABE_HERMES_LIVE=1` 门控 |
| G2 Evidence Trust | 密码学路径独立复核 PASS；篡改/删除/截断/重排四类负向测试全部被拒；无 P0/P1/P2 遗留 | NOT ASSESSED | TD-006~009: 4 TESTED | 独立复核 ABE-REV-020 裁定未返回 |
| G3 Durable Execution | 崩溃注入恢复、重复恢复幂等、部分完成恢复三项独立复核通过；exactly-once 限定措辞已写入规范 | NOT ASSESSED | TD-010~014: 5 TESTED | 独立复核 ABE-REV-020 裁定未返回 |
| G4 Storage Safety | Windows 原生 junction / reparse / symlink-swap 负向测试全部被拒；行为差异已显式登记 | NOT ASSESSED | TD-015~018: 4 TESTED | 独立复核未返回；残余缺口（自定义 reparse tag / cloud placeholder / volume mount point 未覆盖；只验证拒绝路径）见 §3.3 |
| G5 Provenance | 真实执行 → Provenance 8 阶段链 → Evidence → Consumer 全链路闭合 | NOT ASSESSED | TD-008: 1 TESTED | ADR-015 未签署；独立复核未返回 |
| G6 Release Assurance | 发布清单逐项可复现；独立复核 PASS | NOT ASSESSED | TD-019~023: 4 TESTED, 1 OPEN | TD-023 独立复核方未返回 |
| G7 CI & Governance | 必要 CI 作业全绿；main 分支保护已生效并留证；GitHub / Forgejo 关键 ref 一致 | NOT ASSESSED | TD-024~028: 3 TESTED, 2 OPEN | TD-026 需维护者授权；TD-028 待 TD-023 闭环 |
| G8 Documentation | 本阶段全部报告、证据清单、复核结论归档进仓；登记表同步完成；闭环报告签署 | NOT ASSESSED | DOC-001: 1 TESTED | 独立复核报告归档、登记表升级申请与登记轮次、闭环报告签署 |

**G1–G8 全部满足，才可申请启动 REV-020。**

## 5. 阻塞登记

| 阻塞项 | 类型 | 影响 | 解除条件 | 负责人 |
|---|---|---|---|---|
| Codex `Not logged in` | 用户专属步骤 | TD-005 部分（第三方 Runtime 兼容性） | 用户完成 `codex login` | 用户 |
| main 分支保护未生效 | 外部能力阻塞 | TD-026 | 维护者配置并留拒绝操作证据。2026-12-30 已向维护者提出，**维护者决定本轮不处理** | 维护者 |
| 独立复核裁定未返回 | 外部能力阻塞 | TD-023 / TD-028 | 未参与 T1–T4 的复核方按 `ABE-REV-023-INDEPENDENT-REVIEW-PACK-R1.md` 执行并签署。2026-12-30 维护者决定由其本人执行 | 复核方 |
| Windows 缺 `SeCreateSymbolicLinkPrivilege` | **已解除** | TD-016 / TD-017 | 2026-12-30 阶段 3 恢复推进：覆盖判定可判定化（`ABE-REPARSE-CAPABILITIES` + `scripts/check_reparse_coverage.py`），CI runner 持该权限 → 七个符号链接变体全部真实执行；WSL 夹具的两个变体改由 WSL 可用的参考主机覆盖——10 个变体无一未被验证 | 实施方 |
| Windows reparse 变体覆盖残余缺口 | 覆盖缺口 | TD-016 / TD-017 | 补测自定义 reparse tag / cloud placeholder / volume mount point；验证「跟随后逃逸」路径；为竞态与路径分量用例补可被变异杀死的断言 | 实施方 |
| Windows `/proc/self/fd` 缺失 | 平台限制 | TD-018 | 显式登记为已知限制并写入正式文档 | 实施方 + 复核方 |
| ADR 证据例外（1 条例外覆盖 83 条引用）待核验 | 待核验 | TD-021 | 到期（2027-06-30）前重新核验 | 实施方 |

> 2026-12-30 校正：删除「远端 CI run 证据缺失」阻塞项——TD-025 已由远端 run `52535949089` 满足解除条件并升 `TESTED`；「ADR 证据例外 83 条待核验」订正为「1 条例外覆盖 83 条引用」。

## 6. 后续执行顺序建议

按优先级从高到低：

1. **独立复核（TD-023）**：G1–G8 的裁定权在未参与实现的独立复核方，是其余所有验收项的前置。
2. **P3 Storage Safety 残余缺口**（TD-016, TD-017）：主覆盖已达成（10 个变体全部在原生 Windows 上真实执行过）；剩余为自定义 reparse tag / cloud placeholder / volume mount point、「跟随后逃逸」路径，以及竞态与路径分量用例的可变异断言。
3. **P5 CI 与治理 剩余**（TD-026, TD-028）：TD-026 需维护者授权；TD-028 绑定闭环提交 sha。
4. **P6 文档治理**（DOC-001）：已 TESTED，门禁随每次提交复跑。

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
| `docs/assurance/remediation/ABE-REMEDIATION-PLAN-R1.md` | 28 项整改任务基线 |
| `docs/assurance/remediation/ABE-REMEDIATION-TRACKER-R1.md` | 状态跟踪表，**唯一实时状态来源**（29 项） |
| `docs/assurance/closure/ABE-ASSURANCE-CLOSURE-REPORT.md` | G1–G8 闭环报告骨架，待独立复核方签署 |
