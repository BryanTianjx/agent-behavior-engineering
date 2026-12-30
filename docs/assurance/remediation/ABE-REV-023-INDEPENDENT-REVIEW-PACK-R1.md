---
文档类型：独立复核执行包（实施侧准备的复核说明与命令清单）
版本：R1.1
基线 commit：de2b0754ace036b4fe80f68c532571dc85f28554（本包初版绑定 aea6d677，其后 main 又推进 6 个提交，基线随之更新；增量按性质列于 §1.1。复核方执行前务必 `git rev-parse HEAD` 核对并记录实际 sha）
建立日期：2026-12-30
关联任务：ABE-TD-023（发布独立复核）
关联文档：docs/reviews/ABE-REV-019-INDEPENDENT-REVIEW_R1.0.md（冻结基线 `52dc1c4`）、docs/assurance/remediation/ABE-REMEDIATION-TRACKER-R1.md（状态来源）
---

# ABE-REV-023 独立复核执行包（TD-023）

> **本文件不是独立复核报告。**
> 按 `docs/reviews/README.md` 规则 1，**由实施方撰写、实施方提供日志、实施方口径的文档不得归入 `docs/reviews/`**。
> 本包是**实施侧为独立复核方准备的执行说明与命令清单**，放在 `docs/assurance/remediation/` 下。
> 复核方执行后产出的**复核结论**才归档进 `docs/reviews/`，并按规则 6 命名为
> `<主题>-INDEPENDENT-REVIEW-<轮次>_R<版>.md`。
>
> 本包**不得**作为 `VERIFIED` 的证据；复核方未参与 T1–T4 是 TD-023 的前置条件。

## 1. 复核对象与基线

| 项 | 值 |
|---|---|
| 仓库 | `BryanTianjx/agent-behavior-engineering` |
| 被复核基线 | `main @ de2b0754ace036b4fe80f68c532571dc85f28554`（复核方执行前用 `git rev-parse HEAD` 核对；自初版基线 `aea6d677` 起的增量见 §1.1） |
| 冻结参考 | `docs/reviews/ABE-REV-019-INDEPENDENT-REVIEW_R1.0.md`（冻结基线 `52dc1c4`） |
| 复核性质 | **独立复核**：复核方须**未参与** T1–T4（TD-001~TD-028）的任何代码实现、文档撰写或 Tracker 状态登记 |
| 复核方权限 | 复核方**只记录证据并签署结论**；不得自行把 Tracker 条目升 `VERIFIED` / `CLOSED`——升级按登记表 §7 规则 1/6 另行申请 |


### 1.1 自 `aea6d677` 起的增量（复核范围界定）

本包初版绑定基线 `aea6d677`；此后 main 又推进 6 个提交，复核基线随之更新为
`de2b0754ace036b4fe80f68c532571dc85f28554`。为免复核方误判哪些代码属新增、哪些属既有实现，增量按**性质**分列如下
（复核方应自行用 `git diff` 复核，不要只信本表）：

| 类别 | 路径 | 自 `aea6d677` 起的改动 | 对复核的意义 |
| --- | --- | --- | --- |
| **生产代码** | `crates/*/src` | **零改动**——`git diff --stat aea6d677..de2b0754` 的输出里 `crates/…/src` 一栏为空 | TD-001~TD-028 的实现部分与初版基线完全一致，复核对象未变 |
| 测试文件 | `crates/abe-storage/tests/windows_reparse_boundaries.rs` | +74 行，**纯增量**（`ABE-REPARSE-CAPABILITIES` 能力声明 + 1 个打印该声明的测试；0 行删除、无断言改动） | TD-016 / TD-017 的用例集扩大，覆盖判定改为可判定 |
| 门禁脚本 | `scripts/check_reparse_coverage.py`（新增）、`scripts/check_status_sync.py`（扩展）、`scripts/tests/test_check_reparse_coverage.py`（新增）、`scripts/tests/test_check_status_sync.py`（扩展） | +478 行 / -2 行 | 新增 fail-closed 覆盖门禁与跨文档状态同步门禁 |
| 文档与 CI | 整改 Tracker、未完成任务计划、闭环报告、storage-safety 证据清单、`.github/workflows/ci.yml`、本包 | 状态与措辞同步（TD-016 / TD-017 升 `TESTED`） | G8 相关；**未改动任何判定列**（G1–G8 仍全部 `NOT ASSESSED`） |

提交链（`git log --oneline aea6d677..de2b0754`）：

```
de2b0754 ci(storage): make the reparse coverage gate fail-closed (TD-016 / TD-017)
38c757ec test(storage): make the Windows reparse coverage decidable (TD-016 / TD-017)
128e8a3f docs(tracker): record the round remote CI runs (20/20 green, mutation gate 97.1%)
1abe64da docs(assurance): add the TD-028 closure procedure to the TD-023 review pack
22c2e073 feat(gov): extend the status-sync gate to the closure report task summary (ABE-DOC-001)
acd09757 docs(assurance): bind the TD-023 review pack and the tracker to the reviewed commit
```
## 2. 独立性声明（复核方签署）

> 我声明：未参与本仓库 T1–T4（TD-001~TD-028）以及 ABE-DOC-001 的任何代码实现、文档撰写或 Tracker 状态登记；
> 本复核仅基于本包所列命令在基线 `de2b0754ace036b4fe80f68c532571dc85f28554` 上的**实时输出**；
> 我了解：按登记表 §7 规则 1/6，本包复核结论不等同于登记表行升级，升级需另行申请。

复核方姓名 / 资质：__________  
签署日期：__________  
被复核 commit sha：__________（执行前务必 `git rev-parse HEAD` 核对）

## 3. 环境前提（复核前核对）

```bash
cd /home/bryan/agent-behavior-engineering
git status --short            # 期望：无输出（工作区干净）
git rev-parse HEAD            # 期望：与上方"被复核基线"一致
git branch --show-current     # 期望：main

cargo --version               # 期望：1.98.1（rust-toolchain.toml 锁定）
rustc --version
cargo clippy --version
cargo fmt --version
python3 --version

# 远端一致（TD-027 相关）
git ls-remote --heads github   # 期望：仅 refs/heads/main
git ls-remote --heads forgejo  # 期望：仅 refs/heads/main
```

## 4. 可直接执行的命令清单

> 每项：复核方逐条执行，把真实输出（含退出码）填入「实测输出」栏；按「通过判据」判定 pass/fail。

### 4.1 全量构建与测试门禁（对应 TD-024 / TD-025）

| # | 命令 | 通过判据 | 实测输出（填入） | 结果 |
|---|---|---|---|---|
| 4.1-1 | `cargo fmt --all -- --check` | 无 diff，exit 0 | | □ pass / □ fail |
| 4.1-2 | `cargo clippy --workspace --all-targets -- -D warnings` | 0 诊断，exit 0 | | □ pass / □ fail |
| 4.1-3 | `cargo test --workspace --locked` | 全绿，exit 0；记录 passed/failed 数 | | □ pass / □ fail |
| 4.1-4 | `cargo test -p abe-conformance --test evidence_integrity_negative` | 14 passed / 0 failed（TD-007 负向用例） | | □ pass / □ fail |
| 4.1-5 | `cargo test -p abe-conformance --test durable_contract_negative` | 14 passed / 0 failed（TD-011/012/013 崩溃注入用例） | | □ pass / □ fail |
| 4.1-6 | `cargo test -p abe-conformance --test provenance_claimed_vs_verified` | 5 passed / 0 failed（TD-008 已断言/已核验分离） | | □ pass / □ fail |

### 4.2 Evidence Trust 独立复核（对应 TD-006 / TD-007 / TD-008，ABE-REV-019 §2.1）

| # | 命令 | 通过判据 | 实测输出（填入） | 结果 |
|---|---|---|---|---|
| 4.2-1 | `cargo test -p abe-evidence` | 全绿，exit 0（6 链路重跑） | | □ pass / □ fail |
| 4.2-2 | `cargo test -p abe-conformance --test negative_trajectories` | 全绿；每条负向场景非 CONFORMANT | | □ pass / □ fail |
| 4.2-3 | `python3 scripts/check_evidence_manifest.py` | PASS，fail-closed，exit 0 | | □ pass / □ fail |
| 4.2-4 | `python3 -m unittest scripts.tests.test_check_evidence_manifest` | 全绿 | | □ pass / □ fail |

### 4.3 持久化执行（Durable Execution，对应 TD-010 ~ TD-014，ABE-REV-019 §2.2 / Issue #114）

| # | 命令 | 通过判据 | 实测输出（填入） | 结果 |
|---|---|---|---|---|
| 4.3-1 | `cargo test -p abe-conformance --test durable_runtime_policy` | 运行时策略负向全绿 | | □ pass / □ fail |
| 4.3-2 | `cargo test -p abe-conformance --test runtime_outcome` | ExecutionOutcome 状态机用例全绿 | | □ pass / □ fail |
| 4.3-3 | `cargo test -p abe-storage --test durable_recovery` | 存储恢复崩溃窗口用例全绿 | | □ pass / □ fail |
| 4.3-4 | `cargo test -p abe-conformance --test durable_idempotency_probe` | 幂等键重试探针全绿 | | □ pass / □ fail |

> **4.3 补充（变异敏感性）**：`evidence/durable-execution/ABE-TD-011-012-013-CRASH-INJECTION-MATRIX.md` §5 与
> `evidence/evidence-trust/ABE-EVID-INTEGRITY-DETECTION-BOUNDARY.md` §5 记录了 5 项定点变异实测
> （M1 顺序契约、M2 恢复降级 unknown、M3 幂等键去重、M4 摘要比对、M5 事件时序）。
> 复核方**应至少复现其中一项**：按该文档所述位置临时改坏 → 重跑 → 确认用例转红 → 恢复源码，
> 并在证据中记录改动与转红输出。若复核方认为变异点描述有误，请在此处记录。

### 4.4 存储安全（对应 TD-015 ~ TD-018，ABE-REV-019 §2.3）

| # | 命令 | 通过判据 | 实测输出（填入） | 结果 |
|---|---|---|---|---|
| 4.4-1 | `cargo test -p abe-storage` | 存储安全套件全绿 | | □ pass / □ fail |
| 4.4-2 | `cargo clippy -p abe-storage -- -D warnings` | 0 诊断，exit 0 | | □ pass / □ fail |

> **范围限制（必须随结论同处）**：Windows 原生的符号链接变体（TD-016 / TD-017）因缺
> `SeCreateSymbolicLinkPrivilege` 无法在无权限主机上执行。用例在无法创建符号链接时打印
> `ABE-STORAGE-SKIP` 并**提前返回**，而提前返回仍报 "ok"——因此**未加 `--nocapture` 的运行会隐藏该标记**，
> "10 passed / 0 ignored" 具有误导性。
> 复核方若在 Windows 侧复跑，**必须**使用 `-- --nocapture` 并核对输出中**没有** `ABE-STORAGE-SKIP`；
> 任何一条 SKIP 都意味着该变体**未被验证**，不得计入 pass。

### 4.5 发布门禁（对应 TD-019 ~ TD-022，ABE-REV-019 §2.4 / Issue #116）

| # | 命令 | 通过判据 | 实测输出（填入） | 结果 |
|---|---|---|---|---|
| 4.5-1 | `python3 scripts/check_evidence_manifest.py` | 制品摘要复算一致；缺输入时 fail-closed exit 1 | | □ pass / □ fail |
| 4.5-2 | `python3 scripts/check_adr_consistency.py` | 篡改时 exit 1（fail-closed） | | □ pass / □ fail |
| 4.5-3 | `python3 -m unittest scripts.tests.test_check_workflow_yaml` | 全绿；工作流门禁 exit 1 | | □ pass / □ fail |
| 4.5-4 | `python3 -m unittest scripts.tests.test_install_tool` | 全绿；install-tool.sh / verify-tool.sh 存在且可执行 | | □ pass / □ fail |

### 4.6 文档治理与状态一致性（对应 ABE-DOC-001）

| # | 命令 | 通过判据 | 实测输出（填入） | 结果 |
|---|---|---|---|---|
| 4.6-1 | `python3 scripts/check_status_sync.py` | PASS，exit 0；输出 `29 tracker task rows agree` | | □ pass / □ fail |
| 4.6-2 | `python3 scripts/tests/test_check_status_sync.py` | 全绿（含负向用例） | | □ pass / □ fail |
| 4.6-3 | `python3 scripts/check_remediation_tracker.py` | PASS；29 行 7 包计数一致 | | □ pass / □ fail |
| 4.6-4 | `python3 scripts/check_assurance_register.py` | PASS（62 行，规则 6 一致性） | | □ pass / □ fail |

> **4.6 是本轮的新增门禁**。复核方应**故意篡改**一次跨文档状态（例如把「未完成整改任务统一计划」§2 的
> 某个 TESTED 计数改错），确认 `check_status_sync.py` **exit 1**，再恢复文件。
> 这是验证门禁本身 fail-closed 的唯一方式。

### 4.7 CI 可复现性与仓库治理（对应 TD-025 / TD-026 / TD-027 / TD-028）

| # | 命令 | 通过判据 | 实测输出（填入） | 结果 |
|---|---|---|---|---|
| 4.7-1 | `git ls-remote --heads github && git ls-remote --heads forgejo` | 两远端均仅 `main`，逐字节相同 | | □ pass / □ fail |
| 4.7-2 | `python3 -m unittest discover -s scripts/tests` | `scripts/tests` 全绿 | | □ pass / □ fail |
| 4.7-3 | `gh api repos/BryanTianjx/agent-behavior-engineering/branches/main/protection` | 分支保护**已生效**（TD-026）；未生效则该行记 fail | | □ pass / □ fail |

## 5. 证据归档要求（复核方必须完成）

每项 pass 的命令，复核方须将真实输出（含退出码、时间戳）归档为**仓内**证据：

```
docs/assurance/remediation/evidence/release-assurance/rev-023/
  cmd_4.1-1_cargo_fmt.out
  cmd_4.1-3_cargo_test_workspace.out
  cmd_4.3-1_durable_runtime_policy.out
  cmd_4.6-1_check_status_sync.out
  ...
```

并在该目录下的 `manifest.json` 中登记每份产物的 sha256（沿用
`docs/assurance/remediation/evidence/release-assurance/manifest.json` 的格式）。
`scripts/check_evidence_manifest.py` 会复算已登记的摘要，缺输入即 fail-closed。

证据摘要示例（复核方按实际填写）：

| 命令 | 退出码 | 关键输出行 | 判定 |
|---|---|---|---|
| `cargo test --workspace --locked` | 0 | `test result: ok. <N> passed; 0 failed` | pass |

## 6. 外部阻塞（复核方无法自行解决，需维护者介入）

| 条目 | 缺什么 | 影响 |
|---|---|---|
| TD-016 / TD-017 | 有 `SeCreateSymbolicLinkPrivilege` 的原生 Windows 环境 | Windows 符号链接负向无法在本机执行；须在具备权限的环境复跑并确认无 `ABE-STORAGE-SKIP` |
| TD-023 / ABE-REV-020 | 未参与实现的独立复核方裁定 | VERIFIED 仍为 0，登记表不得自行升级 |
| TD-026 | main 分支保护配置 + 拒绝操作证据 | 需维护者授权配置并留证 |
| 真实第三方 Runtime E2E | Codex / Hermes 真实 ToolCall 生命周期（Codex `Not logged in`，用户专属步骤） | #113 为唯一未关闭 P0，INSUFFICIENT EVIDENCE |

## 7. 复核结论模板（复核方签署后归档进 `docs/reviews/`）

| 判定项 | 结论 | 依据 |
|---|---|---|
| 全量门禁（4.1） | □ 全 pass / □ 有 fail | 第 4.1 列实测输出 |
| Evidence Trust（4.2） | □ 全 pass / □ 有 fail | 第 4.2 列实测输出 |
| 持久化执行（4.3） | □ 全 pass / □ 有 fail | 第 4.3 列实测输出 |
| 存储安全（4.4） | □ 全 pass / □ 有 fail（Linux） | 第 4.4 列实测输出 |
| 发布门禁（4.5） | □ 全 pass / □ 有 fail | 第 4.5 列实测输出 |
| 文档治理（4.6） | □ 全 pass / □ 有 fail | 第 4.6 列实测输出 |
| CI 与治理（4.7） | □ 全 pass / □ 有 fail | 第 4.7 列实测输出 |

**总体裁定**：  
□ READY FOR PRODUCTION（全部 pass，无外部阻塞）  
□ NOT READY（有 fail 或外部阻塞未解除；Engineering Preview 维持）

复核方签名：__________   日期：__________   被复核 commit：__________

---

## 8. 签署后如何完成 TD-028（最终工作区检查）与本报告闭环

复核方签署后，实施侧按下列顺序收口；每一步的产出都须可复跑：

1. **归档复核结论**：把复核结论写入 `docs/reviews/ABE-REV-023-INDEPENDENT-REVIEW_R1.0.md`
   （命名按 `docs/reviews/README.md` 规则 6：`<主题>-INDEPENDENT-REVIEW-<轮次>_R<版>.md`），
   并登记进 `docs/reviews/README.md` 的清单——**复核对象 commit / tree、结论、范围限制**
   三项缺一不可，范围限制必须与结论同处（规则 3）。
2. **归档复核证据**：把 §5 要求的原始输出归档到
   `docs/assurance/remediation/evidence/release-assurance/rev-023/`，并在
   `docs/assurance/remediation/evidence/release-assurance/manifest.json` 登记每个产物的
   sha256。`python3 scripts/check_evidence_manifest.py` 必须 PASS——
   该门禁会对**工作区与 git index 三方**复算摘要，摘要不一致即 fail-closed。
3. **G1–G8 裁定**：把 `docs/assurance/closure/ABE-ASSURANCE-CLOSURE-REPORT.md` §2 的
   `NOT ASSESSED` 逐项改为复核方裁定的 `PASS` / `PASS WITH LIMITATIONS` / `FAIL` /
   `BLOCKED`，填入裁定人与日期。`PASS WITH LIMITATIONS` 必须写明限制范围，
   且**不得**用于替代未覆盖的必测项。
4. **登记表升级申请**：按闭环报告 §4 填写申请项（登记表行号、被复核 commit sha、
   复核报告路径、独立复核方）。**该申请必须由未参与该项实现的复核方提出**，
   实施侧不得代提；登记表升级由**登记轮次**执行。
5. **TD-028 最终工作区检查**：`git status --short` 须为空；把闭环提交 sha 写回
   `ABE-REMEDIATION-TRACKER-R1.md` 的 TD-028 行与 front-matter 的「基线 commit」。
6. **闭环**：全部 G 项满足后，闭环报告方可升为正式结论并触发登记表升级登记轮次；
   跟踪表各条目按登记表 §7 规则 1 / 6 逐条升 `VERIFIED` / `CLOSED`。

> **在第 3 步之前，任何文档都不得出现 `PASS` / `VERIFIED` / `CLOSED`。**
> 实施侧已完成的工作量不构成裁定依据——这正是本轮把 §3 汇总表改为**可重算状态单元**
> 的原因：状态的唯一来源是复核裁定，不是实施进度。

---

**关联文档**：
- `docs/reviews/ABE-REV-019-INDEPENDENT-REVIEW_R1.0.md`（冻结基线 `52dc1c4` 的 R1.0 独立复核报告）
- `docs/assurance/remediation/ABE-REMEDIATION-TRACKER-R1.md`（29 项任务状态来源）
- `docs/assurance/remediation/ABE-REMEDIATION-AUDIT-R2-RESPONSE.md`（N01~N10 逐条处置）
- `docs/assurance/closure/ABE-ASSURANCE-CLOSURE-REPORT.md`（G1–G8 闭环报告，判定列当前全为 `NOT ASSESSED`）
- `evidence/evidence-trust/ABE-EVID-INTEGRITY-DETECTION-BOUNDARY.md`（TD-007 检测边界登记）
- `evidence/durable-execution/ABE-TD-011-012-013-CRASH-INJECTION-MATRIX.md`（TD-011/012/013 崩溃注入矩阵与变异敏感性）
