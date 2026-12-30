---
文档类型：阶段闭环报告骨架
版本：R1.4（骨架，未裁定）
基线 commit：a808e9caa16bd91263b484af10e6f89a95f4f92a
建立日期：2026-12-26
对应基线：docs/assurance/remediation/ABE-REMEDIATION-PLAN-R1.md
---

# ABE-ASSURANCE-CLOSURE-REPORT

**ABE Assurance Remediation & Closure Phase · 闭环报告**

> ⚠️ **本文件当前是骨架，不是结论。**
> 本阶段尚未开始执行，**没有任何一项 G 判据被裁定**。
> 所有「当前判定」列一律为 `NOT ASSESSED`——留空比写「PASS」更诚实。
>
> 本报告在**全部 G1–G8 满足**、且**至少一位未参与实现的独立复核方签署**后,
> 才可升为正式结论并触发登记表升级申请。

---

## 1. 阶段标识

| 项 | 值 |
| --- | --- |
| 阶段 | ABE Assurance Remediation & Closure Phase（保障整改与闭环阶段） |
| 起点基线 | `790022045a7a4330e2965c537dc136fd714e4d5a` / tree `9438b5121217e3b4b003d8a7b3ec197c913fbe83` |
| 上位复核 | `docs/reviews/ABE-REV-019-INDEPENDENT-REVIEW_R1.0.md`（NOT READY / Engineering Preview 维持） |
| 任务基线 | `docs/assurance/remediation/ABE-REMEDIATION-PLAN-R1.md`（28 项整改基线 TD-001~028）+ ABE-DOC-001（跨文档状态同步，2026-12-30 追加）＝ 29 项 |
| 状态跟踪 | `docs/assurance/remediation/ABE-REMEDIATION-TRACKER-R1.md` |
| 登记表 | `docs/architecture/assurance-gaps.md`（R1.25） |

---

## 2. G1–G8 逐项裁定

| 验收项 | 完成条件 | 证据产出 | 当前判定 | 裁定人 | 裁定日期 |
| --- | --- | --- | --- | --- | --- |
| **G1 Runtime Integration** | 真实 Hermes E2E 套件存在且连续 3 次结论一致；事件含真实 `session_id` / `tool_call_id`；无 mock 替身 | ABE-RUNTIME-INTEGRATION-E2E-REPORT | `NOT ASSESSED` | — | — |
| **G2 Evidence Trust** | 密码学路径独立复核 PASS；篡改/删除/截断/重排四类负向全部被拒；无 P0/P1/P2 遗留 | ABE-EVIDENCE-TRUST-REVIEW-R1 | `NOT ASSESSED` | — | — |
| **G3 Durable Execution** | 崩溃恢复 / 重复恢复幂等 / 部分完成恢复三项复核通过；exactly-once 限定措辞已写入规范 | ABE-DURABLE-EXECUTION-VERIFICATION-REPORT | `NOT ASSESSED` | — | — |
| **G4 Storage Safety** | Windows 原生 junction / reparse / symlink-swap 负向全部被拒；行为差异已显式登记 | ABE-WINDOWS-STORAGE-SAFETY-REPORT | `NOT ASSESSED` | — | — |
| **G5 Provenance** | 真实执行 → Provenance 8 阶段链 → Evidence → Consumer 全链路闭合 | E2E 报告 §Provenance | `NOT ASSESSED` | — | — |
| **G6 Release Assurance** | 发布清单三件套逐项可复现；独立复核 PASS | ABE-RELEASE-ASSURANCE-REPORT | `NOT ASSESSED` | — | — |
| **G7 CI & Governance** | 必要 CI 全绿；main 分支保护已生效并留证；双仓库关键 ref 一致 | ABE-CI-REPO-GOVERNANCE-REPORT | `NOT ASSESSED` | — | — |
| **G8 Documentation** | 全部报告 / 证据清单 / 复核结论归档进仓；登记表同步完成；本报告签署 | 本报告 | `NOT ASSESSED` | — | — |

**判定词表**：`NOT ASSESSED` / `PASS` / `PASS WITH LIMITATIONS` / `FAIL` / `BLOCKED`。
「PASS WITH LIMITATIONS」必须写明限制范围，且**不得**用于替代未覆盖的必测项。

---

## 2.1 实施进度快照（2026-12-30 刷新 · **不是裁定**）

> 本节只记录**实施侧**已完成的动作与实测数字。
> **它不构成 G1–G8 的任何判定**——判定列仍一律为 `NOT ASSESSED`，
> 因为独立复核 `ABE-REV-020` 已发起但**尚未返回裁定**。

| 验收项 | Tracker §3 状态 | 实施侧进度（非裁定） | 仍缺 |
| --- | --- | --- | --- |
| G1 Runtime Integration | TD-001~005: 5 TESTED | Hermes 适配器 + 采集器 + E2E 已落地；**live 路径实跑通过**（真实 `hermes` 进程，17.05s，真实 `session_id`，provenance 链 `Verified`）；**TD-003 异常恢复已实施**（`crates/abe-cli/tests/hermes_exception_recovery.rs`，6 用例 6 passed / 0 failed）；**TD-005 第三方 Runtime 兼容性边界已实施**（5 个集成目录能力对照表，三态齐全，Hermes 0 enforced，codex 保留 `Not logged in` 事实）；全量测试 897 → **909 passed / 0 failed** | live 用例受 `ABE_HERMES_LIVE=1` 门控，CI 不自动跑；Codex 仍被认证阻塞；TD-003 / TD-005 独立复核 ABE-REV-020 裁定未返回 |
| G2 Evidence Trust | TD-006~009: 4 TESTED | **密码学路径复核 TD-006 已实施**（`cargo test -p abe-evidence` → 70 passed / 0 failed；6 链路全部通过；失败路径全部 fail-closed；REV-019 §2.1 与代码逐条对照，REM-R1-F02 无不符处；本地密钥失陷残余限制已界定）；**TD-007 四类负向已实施**（`crates/abe-conformance/tests/evidence_integrity_negative.rs`，14 用例，逐条断言**具体诊断码**，含 2 项定点变异敏感性实测）；**TD-008 已断言/已核验分离已实施**（`provenance_claimed_vs_verified.rs` 5 用例 + ADR-015 成文）；**TD-009 Trust 边界已实施** | 独立复核 ABE-REV-020 裁定未返回（TD-006~009 全部待复核） |
| G3 Durable Execution | TD-010~014: 5 TESTED | **TD-010 崩溃一致性已实施**（SQLite 持久化 ReplayGuard + 生产入口 fail-closed 装配）；**TD-011 幂等恢复 / TD-012 部分完成恢复 / TD-013 外部副作用验证已实施**（`crates/abe-conformance/tests/durable_contract_negative.rs`，14 用例；崩溃注入矩阵按**单次失效** journal 重写，使三个持久化故障点各自对应一个真实执行的用例；含 3 项定点变异敏感性实测）；**TD-014 Indeterminate 状态处理已实施**（时钟不可用不伪造 epoch） | 独立复核 ABE-REV-020 裁定未返回 |
| G4 Storage Safety | TD-015~018: 4 TESTED | **原生 Windows 11 实跑**：junction 负向 **5/5**（read / write / delete / rename + 经词法遍历的 junction 文件）；全量 workspace **873 passed / 0 failed**（exit 0）；**TD-016 / TD-017 已升 TESTED**——覆盖判定已可判定化（测试文件声明 `ABE-REPARSE-CAPABILITIES`，门禁 `scripts/check_reparse_coverage.py` 逐变体判定：既未执行又未报 skip → FAIL；`junction` 能力 skip → 永远 FAIL）；CI 原生 Windows runner（持 `SeCreateSymbolicLinkPrivilege`）上**七个符号链接变体全部真实执行**，参考主机（WSL 可用）上**两个 one-way junction 变体真实执行**——两台互补主机合计，**10 个变体每一个都在原生 Windows 上真实执行过**；CI 侧覆盖门禁已翻 fail-closed（`--require-capability privilege`） | 独立复核未返回；残余缺口如实登记（自定义 reparse tag / cloud placeholder / volume mount point 未覆盖；只验证拒绝路径不验证跟随后逃逸；竞态与路径分量用例对 mutation 不敏感） |
| G5 Provenance | TD-008: 1 TESTED | 真实事件的 8 阶段链闭合为 `Verified`，消费端重算摘要 `VERIFIED`；**已断言 vs 已核验的分离已成文**（ADR-015，状态 `Proposed`） | ADR-015 未签署；绑定层与核验层的结论分离尚未由独立复核裁定 |
| G6 Release Assurance | TD-019~023: 4 TESTED, 1 OPEN | **TD-019 制品摘要 / TD-020 工具链固化 / TD-021 策略决策 / TD-022 发布证据完整性已实施**（证据清单 + 摘要自检门禁，fail-closed 失败路径已实测） | TD-023 发布独立复核——复核方须未参与 T1–T4，裁定未返回 |
| G7 CI & Governance | TD-024~028: 3 TESTED, 2 OPEN | **两项真实 CI 失败已修**：`cargo fmt --all`（Linux 门禁自测 1 FAIL → **85 项全绿**）与 `windows-clippy` 回归（原生 Windows clippy **exit 101 → 0**，T3 引入的 `unused variable` / 死代码）；**TD-025 已实施**（远端 run `52535949089`，main @ `65c3776a`，20/20 job 全绿，runner_id / steps 均 > 0）；**TD-027 已实施**（双远端 refs 逐字节核对一致，均只剩 `refs/heads/main`） | TD-026 分支保护需维护者授权（外部能力阻塞）；TD-028 最终工作区检查待 TD-023 闭环 |
| G8 Documentation | DOC-001: 1 TESTED | 本目录 + 整改基线 + 跟踪表 + 证据清单 + 实施报告已归档；**跨文档状态同步已实施**（`scripts/check_status_sync.py` 门禁；本文 §2.1 与「未完成整改任务统一计划」§2/§3/§4 的状态单元均改为**可重算**形式） | 独立复核报告归档、登记表升级申请与登记轮次、闭环报告签署 |

**新增发现（本轮实测，登记在计划 §10）**：REM-R1-F05（ABE-ENG-001 §5 冻结 22 crate，
无第三方 Runtime 适配器槽位——适配器因此落在 `abe-cli` L7，未改任何冻结常量）；
REM-R1-F06（`windows-clippy` 作业因 T3 回归而红，已修）。

---

## 3. 任务级汇总

| 状态 | 数量 | 说明 |
| --- | --- | --- |
| `CLOSED` | 0 / 29 | 已关闭（Issue 编号 + 关闭裁定） |
| `VERIFIED` | 0 / 29 | 有独立复核证据且绑定 commit |
| `TESTED` | 26 / 29 | 有自动化用例覆盖（含负向），本地门禁通过 |
| `IMPLEMENTED` | 0 / 29 | — |
| `IN_PROGRESS` | 0 / 29 | — |
| `OPEN` | 3 / 29 | 未开始：TD-023（待独立复核方签署）、TD-026（main 分支保护，维护者本轮决定不处理）、TD-028（最终工作区检查，待 TD-023 闭环） |

> 详细逐项状态以 `ABE-REMEDIATION-TRACKER-R1.md` 为准，本节为汇总快照。

---

## 4. 登记表升级申请（**由本报告发起，不由本报告执行**）

闭环报告通过后，向登记表提出的**申请项**。每项须写明：登记表行号、被复核 commit sha、复核报告路径。

| 登记表行 | 申请目标状态 | 申请依据（复核报告 + sha） | 独立复核方 |
| --- | --- | --- | --- |
| （待填） | （待填） | （待填） | （待填） |

**纪律**：

1. 申请必须由**未参与该项实现**的复核方提出（登记表 §2：`VERIFIED` 要求独立复核证据）。
2. 登记表升级由**登记轮次**执行，并按 §7 规则 1（锚点必须变更）与 §7 规则 6（`已闭环` 仅可用于 `VERIFIED`）。
3. §5「全表当前口径」的归属分布必须随行状态变化**同步重算**（§7 规则 7）。
4. **不得**在本报告内直接改写登记表。

---

## 5. 已知限制与未覆盖范围

闭环报告必须**逐条**列出未覆盖范围；「空表」不等于「无限制」。

| 项 | 内容 | 影响 |
| --- | --- | --- |
| TD-016 / TD-017 · Windows reparse 变体覆盖残余缺口 | **主覆盖已达成**（2026-12-30 阶段 3 恢复推进）：10 个变体每一个都在原生 Windows 上真实执行过（CI runner 持符号链接权限覆盖 7 个符号链接变体；WSL 可用的参考主机覆盖 2 个 one-way junction 变体）。**仍缺**：① 自定义 reparse tag / cloud placeholder / volume mount point 未覆盖；② 已覆盖变体只验证**拒绝路径**，不验证「跟随后逃逸」路径；③ 竞态与路径分量用例断言的是安全属性而非特定诊断码，对逐项与组合 mutation 均不敏感，「不被跟随」属性在本模块未被单独证伪。 | G4 仍不可据此裁定 PASS——缺口未覆盖，且独立复核未返回 |
| SKIP 的可见性 | 用例在无法创建夹具时打印标记并**提前返回**，而提前返回仍报「ok」；Rust 测试框架对通过的用例捕获 stdout，因此未加 `--nocapture` 的运行会**隐藏该标记**。此前那份整体套件输出即在无 `--nocapture` 下运行，报出「10 passed / 0 ignored」而其中 7 条断言已被静默移除。**该陷阱已处置**：CI 侧以 `--nocapture` 运行并把输出落盘，再由 `scripts/check_reparse_coverage.py` 逐变体判定（既未执行又未报 skip → FAIL；`junction` 能力 skip → 永远 FAIL；`privilege` 能力 skip → 失败）。 | 「0 ignored」不等于「全部执行」这一教训保留：任何消费旧证据的人仍须数 SKIP 数，而非看退出码 |
| 独立复核未返回 | ABE-REV-020 / TD-023 的裁定未返回。复核包 `docs/assurance/remediation/ABE-REV-023-INDEPENDENT-REVIEW-PACK-R1.md` 已按基线 `aea6d677` 备好（命令清单 + 通过判据 + 证据归档要求 + 独立声明），待**未参与 T1–T4** 的复核方执行并签署。 | 全表无 `VERIFIED` / `CLOSED`；G1–G8 判定列全部保持 `NOT ASSESSED` |
| main 分支保护未生效 | `gh api .../branches/main/protection` 返回 404。2026-12-30 已就 TD-026 向维护者提出，**维护者决定本轮不处理**。 | TD-026 保持 `OPEN`（外部能力阻塞）；CI 通过不构成合并授权 |
| 真实第三方 Runtime E2E | Codex 未登录（用户专属步骤），真实第三方 Runtime 的 ToolCall 生命周期无端到端证据。 | #113 为唯一未关闭 P0，ABE-REV-019 判 INSUFFICIENT EVIDENCE |
| ADR 证据例外 | 1 条例外覆盖 83 条证据引用，需在 2027-06-30 前重新核验。 | TD-021 的残余风险 |
| 文档元数据门禁未接入 CI | `scripts/check_doc_metadata.py` 在 92 份文档上因缺 front-matter 失败，且未接入 CI 作业。 | 文档元数据规范未被强制执行；本轮未纳入范围 |

---

## 6. 签署

| 角色 | 姓名 / 标识 | 结论 | 日期 | 签署范围 |
| --- | --- | --- | --- | --- |
| 实施方负责人 | — | — | — | 交付完整性 |
| **独立复核方**（未参与实现） | — | — | — | **G1–G8 判定** |
| 维护者 | — | — | — | 合并 / 发布授权 |

> 按 CONTRIBUTING §8：CI 通过、任务标记完成或 PR 就绪**均不构成**合并授权；
> 推送、合并与发布需要维护者显式授权。

---

## 7. 关闭后的后续

- [ ] 全部 G 项 `PASS`（或明确接受 `PASS WITH LIMITATIONS` 的范围）
- [ ] 登记表升级申请已受理并完成登记轮次
- [ ] 全部复核报告已归档 `docs/reviews/` 并登记进 `docs/reviews/README.md`
- [ ] 全部任务在跟踪表中为 `CLOSED` 且带 Issue 关闭裁定
- [ ] 工作区干净（TD-028），绑定闭环提交 sha
- [ ] **可申请启动 REV-020**（下一轮独立架构复核）

---

## 8. 变更记录

| 版本 | 日期 | 变更 | 依据 |
| --- | --- | --- | --- |
| R1.4 | 2026-12-30 | **§2.1 G4 行与 §3 任务级汇总随 TD-016 / TD-017 升 `TESTED` 而校正**：① §2.1 G4 行状态单元由 `TD-015~018: 2 TESTED, 2 IMPLEMENTED` 改为 `TD-015~018: 4 TESTED`，并改写实施侧进度（覆盖判定已可判定化 + 两台互补主机合计使 10 个变体每一个都在原生 Windows 上真实执行过 + CI 覆盖门禁翻 fail-closed）与「仍缺」列；② §3「任务级汇总」`TESTED` 24 → **26**，`IMPLEMENTED` 2 → **0**（原注记的 TD-016 / TD-017 已全部升 `TESTED`）；③ §5 两条限制改写——「Windows 符号链接变体 SKIP」改为「**主覆盖已达成 + 残余缺口如实登记**」，「SKIP 的可见性」补记 **CI 侧 `--nocapture` + 逐变体判定门禁已落地**（原记「尚未落地」已过时）。**G1–G8 判定列仍全部保持 `NOT ASSESSED`**——TD-023 独立复核的裁定未返回，判定权不在实施侧 | `python3 scripts/check_status_sync.py`（PASS）；`python3 scripts/check_remediation_tracker.py`（PASS，29 行 7 包，OPEN=3 / IN_PROGRESS=0 / IMPLEMENTED=0 / TESTED=26）；`gh api repos/BryanTianjx/agent-behavior-engineering/actions/runs/52650090556/jobs`（Windows job `162932964267`：七个符号链接变体无 `ABE-STORAGE-SKIP`） |
| R1.3 | 2026-12-30 | **§3 任务级汇总校正 + §5 已知限制填充 + 状态单元门禁扩展（ABE-DOC-001）**：① §3「任务级汇总」原为 2026-12-26 快照（TESTED 8/28、OPEN 19/28、IN_PROGRESS 1/28），与整改 Tracker 严重脱节——已校正为 TESTED 24/29、OPEN 3/29、IMPLEMENTED 2/29、IN_PROGRESS 0/29，分母由 28 改为 29；§1「任务基线」同步注明 28 项整改基线 + ABE-DOC-001 = 29 项；② §5「已知限制与未覆盖范围」原为空表（`（待填）`），已逐条填写 7 项真实限制，含 TD-016 / TD-017 的符号链接变体 SKIP 与「SKIP 在未加 `--nocapture` 的运行中被隐藏」这一证据读取陷阱；③ 门禁 `scripts/check_status_sync.py` 扩展至本报告 §3，逐状态计数与分母都必须等于 Tracker 的任务行（用例 14 → 17 条）。**G1–G8 判定列仍全部保持 `NOT ASSESSED`**——TD-023 独立复核的裁定未返回，判定权不在实施侧 | `python3 scripts/check_status_sync.py`（PASS）；`python3 scripts/tests/test_check_status_sync.py`（17 passed）；`docs/assurance/remediation/ABE-REMEDIATION-TRACKER-R1.md` R1.11 |
| R1.2 | 2026-12-30 | **§2.1 实施进度快照刷新 + 状态单元可重算化（ABE-DOC-001）**：① §2.1 各 G 项新增 `Tracker §3 状态` 列，形式为 `TD-xxx~yyy: N STATUS`（混合状态写 `N TESTED, N IMPLEMENTED`），由 `scripts/check_status_sync.py` 以整改 Tracker §3 为唯一权威**逐项重算比对**，不一致即门禁失败；② 订正 §2.1 中与 Tracker 脱节的历史陈述——「TD-007 ~ 009 全部未实施」→ TD-006~009 全部 TESTED；「TD-010 ~ 014 全部未实施」→ 全部 TESTED；「TD-019 ~ 023 全部未实施」→ TD-019~022 TESTED；「TD-025 远端 run 证据仍缺」→ 已由远端 run `52535949089` 满足；③ G4 行如实登记 TD-016 / TD-017 的 **SKIP 实况**（符号链接变体因缺 `SeCreateSymbolicLinkPrivilege` 以 `ABE-STORAGE-SKIP` 显式跳过，未加 `--nocapture` 的运行会隐藏该标记，"10 passed / 0 ignored" 具有误导性），**阶段 3 本轮推迟**。**G1–G8 判定列仍全部保持 `NOT ASSESSED`**——独立复核 `ABE-REV-020` / TD-023 尚未返回裁定，判定权不在实施侧 | `python3 scripts/check_status_sync.py`（PASS）；`python3 scripts/tests/test_check_status_sync.py`（14 passed）；`docs/assurance/remediation/ABE-REMEDIATION-TRACKER-R1.md` R1.10 |
| R1.1 | 2026-12-26 | 新增 §2.1「实施进度快照（不是裁定）」：记录首轮实施侧的实测结果（live Hermes E2E 通过、原生 Windows junction 5/5 与 workspace 873/0、两项 CI 失败已修、全量 909/0）与各 G 项仍缺项。**G1–G8 判定列全部保持 `NOT ASSESSED`**——独立复核 `ABE-REV-020` 尚未返回裁定。任务汇总同步为 22 OPEN / 1 IN_PROGRESS / 5 TESTED | `docs/assurance/remediation/ABE-REMEDIATION-TRACKER-R1.md` R1.2；`evidence/*/manifest.json` |
| R1.0 | 2026-12-26 | 建立闭环报告骨架：G1–G8 裁定表、任务汇总、登记表升级申请栏、已知限制栏、签署栏、关闭后 checklist。**当前全部判定为 `NOT ASSESSED`** | `docs/assurance/remediation/ABE-REMEDIATION-PLAN-R1.md` §2.2；`docs/reviews/ABE-REV-019-INDEPENDENT-REVIEW_R1.0.md` §8 |
