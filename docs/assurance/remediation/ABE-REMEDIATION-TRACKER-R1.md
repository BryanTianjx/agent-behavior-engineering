---
文档类型：整改状态跟踪表
版本：R1.13
基线 commit：aea6d67774fd93573ae9397b1146f9c535284e47（2026-12-30 按 R1.13 同步：TD-016 / TD-017 状态升级；R1.10 起累计 TD-011/012/013、TD-007/008 状态升级与新增 ABE-DOC-001）
建立日期：2026-12-26
对应基线：docs/assurance/remediation/ABE-REMEDIATION-PLAN-R1.md
整改响应登记：docs/assurance/remediation/ABE-REMEDIATION-AUDIT-R2-RESPONSE.md
状态权威提醒：docs/architecture/assurance-gaps.md（R1.25）
---

# ABE-REMEDIATION-TRACKER-R1

**本表是 29 项任务的唯一实时状态来源**：28 项整改基线（TD-001 ~ TD-028）
+ 1 项治理任务（ABE-DOC-001，2026-12-30 追加，28 项整改基线本身未增删）。

> ⚠️ 本表**不是**登记表。登记表行状态（62 条）由 `docs/architecture/assurance-gaps.md` 维护，
> 按 §7 规则 1 / 6 升级。本表 `VERIFIED` **不自动**导致登记表行 `VERIFIED`
> （见计划 §3.1、§3.4）。

---

## 1. 状态图例

| 状态 | 含义 | 进入条件 |
| --- | --- | --- |
| `OPEN` | 已确认的差距，尚未开始 | 复核判定 + 来源锚点 |
| `IN_PROGRESS` | 已开工，尚未形成可判定的产出 | 实施方登记开工（任务侧便利态） |
| `IMPLEMENTED` | 代码/文档已实现，无针对它的独立验证 | 代码位置 `文件:行号` |
| `TESTED` | 有自动化用例覆盖（含负向），本地门禁通过 | 用例名 + 命令 + 真实输出 |
| `VERIFIED` | 有**独立于实现方**的复核证据，绑定 commit | 复核报告路径 + 被复核 sha |
| `CLOSED` | 已在缺陷跟踪系统中关闭 | Issue 编号 + 关闭裁定记录 |

**禁止**：`IMPLEMENTED` → `CLOSED` 直跳。**禁止**：改个状态标签就关缺陷（登记表 §2）。

---

## 2. 工作包进度

| 工作包 | 任务数 | OPEN | IN_PROGRESS | IMPLEMENTED | TESTED | VERIFIED | CLOSED |
| --- | --- | --- | --- | --- | --- | --- | --- |
| P0 真实 Runtime 集成 | 5 | 0 | 0 | 0 | 5 | 0 | 0 |
| P1 Evidence Trust | 4 | 0 | 0 | 0 | 4 | 0 | 0 |
| P2 Durable Execution | 5 | 0 | 0 | 0 | 5 | 0 | 0 |
| P3 Storage Safety | 4 | 0 | 0 | 0 | 4 | 0 | 0 |
| P4 Release Assurance | 5 | 1 | 0 | 0 | 4 | 0 | 0 |
| P5 CI 与治理 | 5 | 2 | 0 | 0 | 3 | 0 | 0 |
| P6 文档治理 | 1 | 0 | 0 | 0 | 1 | 0 | 0 |
| **合计（29）** | **29** | **3** | **0** | **0** | **26** | **0** | **0** |

> 2026-12-29 校正：本表 §2 汇总此前与 §3 任务状态表**不一致**（P0 记 1 OPEN + 4 TESTED，实际 5 TESTED；
> P3 记 1 OPEN + 1 IMPLEMENTED，实际 2 IMPLEMENTED + 2 TESTED；P5 记 5 OPEN，实际 1 TESTED + 4 OPEN）。
> 现以**任务状态表**为准校准：**校正前** 8 OPEN / 8 IMPLEMENTED / 12 TESTED，
> **校正后**（含本轮 TD-019~022 升 TESTED、TD-025 / TD-027 升 TESTED）6 OPEN / 4 IMPLEMENTED / 18 TESTED。
> 合计 28 项不变，VERIFIED / CLOSED 仍为 0。
>
> **计数口径**：本表计数由 §3 任务状态表逐行解析得出（29 行，状态列四取一），
> 不再由汇总表反推；任何一方变动都必须同步另一方。
>
> **2026-12-30 校正（本轮）**：① **ABE-TD-011 / TD-012 / TD-013** 由 `OPEN` → `TESTED`
> （恢复语义与崩溃注入用例 `crates/abe-conformance/tests/durable_contract_negative.rs`，14 用例全绿，
> 含 3 项定点变异敏感性实测）；② **ABE-TD-007 / TD-008** 由 `IMPLEMENTED` → `TESTED`
> （TD-007 四类负向 14 例 + 2 项定点变异；TD-008 已断言/已核验分离用例 5 例，
> 分离文档 `docs/adr/ABE-ADR-015-provenance-asserted-vs-verified.md` 已成文）；
> ③ **新增 ABE-DOC-001**（跨文档状态同步），任务总数 28 → **29**，
> 28 项整改基线 TD-001~028 **不变**，DOC-001 为追加的治理任务；
> ④ **P3 Storage Safety 已推进**（TD-016 / TD-017 由 `IMPLEMENTED` → `TESTED`）——阶段 3 恢复推进后，
> 覆盖判定不再靠猜：测试文件内声明 `ABE-REPARSE-CAPABILITIES`（每个变体所需 `junction` / `privilege` / `wsl`），
> 门禁 `scripts/check_reparse_coverage.py` 逐变体判定（既未执行又未报 skip → FAIL；`junction` 能力被 skip → 永远 FAIL），
> 两台**互补**主机合计使 **10 个变体每一个都在原生 Windows 上真实执行过**（CI runner 持
> `SeCreateSymbolicLinkPrivilege` → 七个符号链接变体全部真实执行；参考主机 WSL 可用 → 两个 one-way junction 变体真实执行）。
> CI 侧覆盖门禁已翻 fail-closed（`--require-capability privilege`）。**残余缺口**如实登记于 §3.4 备注与 §5。
> 校正后：**3 OPEN / 0 IN_PROGRESS / 0 IMPLEMENTED / 26 TESTED**，合计 29 项不变，VERIFIED / CLOSED 仍为 0。

| G 验收项 | 状态 | 阻断项 |
| --- | --- | --- |
| G1 Runtime Integration | `IN_PROGRESS` | TD-003 待独立复核（ABE-REV-020 裁定未返回） |
| G2 Evidence Trust | `IN_PROGRESS` | TD-006 ~ TD-009 已全部 TESTED（2026-12-30：TD-007 四类负向 14 例、TD-008 已断言/已核验分离 5 例 + ADR-015 成文）；全部待独立复核（ABE-REV-020 裁定未返回） |
| G3 Durable Execution | `IN_PROGRESS` | TD-010 ~ TD-014 已全部 TESTED（2026-12-30：TD-011 幂等键作用域、TD-012 六态恢复语义、TD-013 exactly-once 限定措辞 + 崩溃注入矩阵 14 用例，含 3 项定点变异敏感性实测）；全部待独立复核 |
| G4 Storage Safety | `IN_PROGRESS` | TD-015 ~ TD-018 已全部 TESTED（2026-12-30 阶段 3 恢复推进：TD-016 / TD-017 由 `IMPLEMENTED` → `TESTED`）。覆盖判定已**可判定化**：测试文件声明 `ABE-REPARSE-CAPABILITIES`，`scripts/check_reparse_coverage.py` 逐变体判定（既未执行又未报 skip → FAIL；`junction` 能力 skip → 永远 FAIL），CI 侧已翻 fail-closed（`--require-capability privilege`）。两台互补主机合计，10 个变体每一个都在原生 Windows 上真实执行过。**仍不裁定** —— 独立复核未返回；残余缺口如实登记（自定义 reparse tag / cloud placeholder / volume mount point 未覆盖；只验证拒绝路径不验证跟随后逃逸；竞态与路径分量用例对 mutation 不敏感）。 |
| G5 Provenance | `IN_PROGRESS` | TD-008 |
| G6 Release Assurance | `IN_PROGRESS` | TD-019~022 已 TESTED（2026-12-29：摘要补实 + 摘要自检门禁 + 失败路径实测），TD-023 待独立复核方（ABE-REV-020 裁定未返回） |
| G7 CI & Governance | `IN_PROGRESS` | TD-025 已 TESTED（远端 run `52535949089`，main @ `65c3776a`，20/20 绿，runner_id/steps 均 > 0）；TD-026（分支保护，需维护者授权）/ TD-027 已 TESTED / TD-028 待 TD-023 闭环 |
| G8 Documentation | `IN_PROGRESS` | ABE-DOC-001 已 TESTED（跨文档状态同步门禁 `scripts/check_status_sync.py` + 用例）；其余全部前置（G1~G7 的独立复核与闭环报告签署） |

---

## 3. 任务状态表

### 3.1 P0 · 真实 Runtime 集成验证

| ID | 任务 | 依赖 | 状态 | 证据 | 独立复核 | 备注 |
| --- | --- | --- | --- | --- | --- | --- |
| ABE-TD-001 | Hermes 真实 Runtime E2E | — | `TESTED` | `evidence/runtime-integration/` | ABE-REV-020（复核中） | 适配器 `crates/abe-cli/src/runtime_hermes.rs`；采集器 `crates/abe-cli/src/bin/abe-hermes-capture.rs`；E2E `crates/abe-cli/tests/hermes_real_runtime.rs`。**live 路径实跑通过**（`ABE_HERMES_LIVE=1`，17.05s，真实 session id）。live 用例受环境变量门控，CI 不自动跑 |
| ABE-TD-002 | 多 ToolCall 验证 | TD-001 | `TESTED` | 同上 | ABE-REV-020（复核中） | 真实会话含 **2 次**工具调用，复合键唯一、begin/completion 配对；负向：未绑定 producer 时链不得闭合 |
| ABE-TD-003 | 异常恢复验证 | TD-001, TD-002 | `TESTED` | `crates/abe-cli/tests/hermes_exception_recovery.rs`（6 用例：td003_fixtures_are_well_formed、tool_nonzero_exit_is_recorded_as_failure、tool_partial_completion_is_partial_with_diagnostic、collector_restart_does_not_reexecute、recovery_evidence_digest_matches_payload、live_hermes_nonzero_exit_not_recorded_as_success（gated）） + `fixtures/runtime/hermes/td-003-{failure,partial,normal}.jsonl`；命令 `cargo test -p abe-cli --test hermes_exception_recovery`，输出 `test result: ok. 6 passed; 0 failed` | — | 三类中断（非零退出码、部分完成、采集器重启）均在真实 Hermes 录制流上验证；`runtime_hermes.rs` 补 `Completed` 重复守卫与 `duplicates.dedup()` |
| ABE-TD-004 | Provenance 闭环 | TD-002 | `TESTED` | 同上 | ABE-REV-020（复核中） | 真实事件 → 8 阶段链 → 证据 → 消费者 = `Verified`；消费端重算摘要 `VERIFIED` |
| ABE-TD-005 | 第三方 Runtime 兼容性边界 | TD-001 ~ 004 | `TESTED` | `evidence/runtime-integration/{hermes,codex,claude,generic,runtime-contract}-capability-matrix.md`；5 个对照表三态齐全（0 enforced / 3 conditional / 1 native-unbound / 4 not-enforced / 2 unknown）；命令 `cargo fmt --all -- --check` 无 diff、`cargo clippy -D warnings` exit 0、`cargo test -p abe-cli -p abe-conformance` 全绿 | — | 5 个集成目录能力对照表已产出；Hermes 0 enforced（全部非强制）；codex 保留 `Not logged in` 事实 |

### 3.2 P1 · Evidence Trust 独立复核

| ID | 任务 | 依赖 | 状态 | 证据 | 独立复核 | 备注 |
| --- | --- | --- | --- | --- | --- | --- |
| ABE-TD-006 | 密码学路径复核 | — | `TESTED` | `evidence/evidence-trust/ABE-EVIDENCE-TRUST-REVIEW-R1.md`（6 链路重跑：信任环加载、密钥版本轮换、撤销标记、过期 expires_at、producer_kind 绑定、收据字段私有；`cargo test -p abe-evidence` → 70 passed / 0 failed） | `docs/reviews/ABE-EVIDENCE-TRUST-REVIEW-R1.md`（已归档，登记进 README.md 清单）| 复核方 default Profile 已实施 TD-001~TD-005，不具备与 T1 实现方完全独立资质；三项残留风险（信任锚加载、密钥轮换、撤销列表来源）已重跑覆盖；本地密钥失陷残余限制已界定（4.1~4.5） |
| ABE-TD-007 | Evidence 完整性（负向） | TD-006 | `TESTED` | `crates/abe-conformance/tests/evidence_integrity_negative.rs`（14 用例：篡改 / 删除 / 截断 / 重排四类负向，逐条断言**具体诊断码**；诚实基线 = `Conforming` + 0 违规 + 唯一 `ABE-CONF-025`）+ `evidence/evidence-trust/ABE-EVID-INTEGRITY-DETECTION-BOUNDARY.md`（检测边界登记，含**如实登记的检测盲区**） | — | 2026-12-30：原缺的三类（篡改 / 截断 / 重排）负向全部补齐，由 `IMPLEMENTED` 升 `TESTED`。变异敏感性实测：关闭载荷摘要比对 → `digest_mismatch_is_rejected` 转红；关闭事件时序倒置检测 → 3 条重排用例转红。检测盲区（删 `ev-cap-1` / `ev-accept-1` 仍判 `Conforming`）如实登记，未以「改判定语义」掩盖 |
| ABE-TD-008 | Provenance 可信性 | TD-006, TD-004 | `TESTED` | `crates/abe-conformance/tests/provenance_claimed_vs_verified.rs`（5 用例：已断言 vs 已核验分离、producer 未绑定、矛盾优先于不完整、链缺失）+ `docs/adr/ABE-ADR-015-provenance-asserted-vs-verified.md`（**正式分离文档**已成文）+ `crates/abe-conformance/tests/hermes_runtime_e2e.rs`（多 ToolCall 关联 + 消费端收据绑定）+ `crates/abe-conformance/tests/runtime_trace.rs`（时间语义） | — | 2026-12-30：原阻塞「『已断言』vs『已核验』的正式分离文档待补」已解除——ADR-015 已成文（状态 `Proposed`，待独立复核方签署）；分离用例补齐，由 `IMPLEMENTED` 升 `TESTED`。**仍不升 `VERIFIED`**：ADR-015 未签署，`ChainVerdict::Verified` 的裁定权在独立复核方 |
| ABE-TD-009 | Trust 边界 | TD-006, TD-007 | `TESTED` | `crates/abe-evidence/src/trust.rs`（`runtime_producer_without_receipt_cannot_reach_runtime_observed` 负向用例，预期 `Unverified`）；`crates/abe-conformance/src/report.rs:264`（`ConformanceEngine::new()` 默认 `strict_no_verifier = true`）+ `crates/abe-conformance/tests/negative_trajectories.rs`（生产者自称等级不得提权） | — | 生产者自称 producer_kind=runtime 无 Consumer Verification Receipt 时不得达到 RuntimeObserved；受信任 Reference Runtime 需显式绑定验证器；负向测试通过 |

### 3.3 P2 · Durable Execution 独立复核

| ID | 任务 | 依赖 | 状态 | 证据 | 独立复核 | 备注 |
| --- | --- | --- | --- | --- | --- | --- |
| ABE-TD-010 | 崩溃一致性 | — | `TESTED` | `crates/abe-evidence/src/verification.rs`（SQLite 持久化 ReplayGuard：`ReplayKey` 复合身份 `(execution_id, tool_call_id, evidence_id)`、原子查重+写入、TTL/清理/并发/恢复语义，4 个新测试）；`crates/abe-conformance/src/runtime.rs:940`（`ExecutionOutcome`，含 `Indeterminate`）；**生产入口装配**（2026-12-29）：`crates/abe-cli/src/main.rs::build_verifier` + `--replay-db` / `ABE_REPLAY_DB`，缺 replay db 或 db 打不开一律拒绝启动；用例 `crates/abe-cli/src/main.rs` 中 `replay_guard_configuration_tests` 5 条 + `crates/abe-api/tests/integration.rs::persistent_replay_guard_rejects_replay_after_restart` | — | 2026-12-29（审计 ABE-N02）：SQLite ReplayGuard 此前**只有实现、没有生产装配**——`abe serve` 走 `Verifier::new()`（默认内存 guard）。现已 fail-closed 装配。崩溃点矩阵与完全恢复语义仍需独立复核 |
| ABE-TD-011 | 幂等恢复 | TD-010 | `TESTED` | `crates/abe-conformance/tests/durable_contract_negative.rs`（`idempotency_key_is_stable_across_restart`、`duplicate_idempotency_key_is_rejected`、`start_attempt_with_consumed_key_returns_duplicate_error`、`retry_reuses_idempotency_key_without_new_consumption`）+ `evidence/durable-execution/ABE-TD-013-EXACTLY-ONCE.md` §2 | — | 2026-12-30：幂等键由 `(instance_id, contract_id, tool_call_id)` 决定性推导、跨重启稳定；重复提交被拒；重试复用原键且不新增消费记录。变异实测（去掉已消费键的重复提交拒绝）→ 3 条幂等用例转红 |
| ABE-TD-012 | 部分完成恢复 | TD-010 | `TESTED` | `crates/abe-conformance/tests/durable_contract_negative.rs`（`partial_completion_lands_partial_not_conformant`、`per_toolcall_conclusion_is_independent`、`reconciliation_required_is_unknown_not_downgraded`、`crash_after_the_intent_but_before_the_dispatch_window_stays_retry_safe`、`crash_after_the_dispatch_window_but_before_the_result_requires_reconciliation`）+ `crates/abe-conformance/src/runtime.rs`（`ExecutionOutcome::ReconciliationRequired` → `OutcomeState::ReconciliationRequired`）+ `evidence/durable-execution/ABE-TD-011-012-013-CRASH-INJECTION-MATRIX.md` | — | 2026-12-30：六态恢复语义成立；部分完成（`FailedWithEffect` / `Indeterminate` / `LostResponse`）落 PARTIAL 不被整体覆盖；逐 ToolCall 结论独立；unknown 永不降级为 no effect。变异实测（恢复时把 unknown 降级为 `FailedNoEffect`）→ 2 条用例转红 |
| ABE-TD-013 | 外部副作用验证 | TD-011 | `TESTED` | `crates/abe-conformance/tests/durable_contract_negative.rs`（`the_dispatch_window_opens_before_the_side_effect_and_the_result_persists_after`、`the_same_logical_call_applies_at_most_one_side_effect_across_a_restart`、`recovery_across_crash_does_not_redispatch_unknown`）+ `evidence/durable-execution/ABE-TD-013-EXACTLY-ONCE.md`（**exactly-once 限定措辞成文**）+ `evidence/durable-execution/ABE-TD-011-012-013-CRASH-INJECTION-MATRIX.md` | — | 2026-12-30：原备注「须含 exactly-once 限定措辞成文」已满足——措辞明确为 **at-most-once per idempotency key**，并写明边界（不承诺外部系统一定应用副作用）。崩溃注入矩阵按**单次失效** journal 重写，使三个持久化故障点各自对应一个真实执行的用例（原实现的"每个写入都失败"注入只在第一次写入中止，后两个故障点从未被执行到） |
| ABE-TD-014 | Indeterminate 状态处理 | TD-010 | `TESTED` | `crates/abe-conformance/src/trace.rs`（`RuntimeEventCollector::new()` 时钟不可用时 `collected_at` 记为空字符串，不伪造 "1970-01-01T00:00:00Z" epoch）；`crates/abe-conformance/src/collector.rs`（2 个新测试：`collected_at_is_empty_when_collection_clock_is_unavailable`、`collected_at_is_a_real_stamp_under_working_clock`） | — | 时钟不可用不再伪造有效时间戳；时钟回拨/偏差/事件乱序测试待补充 |

### 3.4 P3 · Storage Safety 与 Windows 原生验证

| ID | 任务 | 依赖 | 状态 | 证据 | 独立复核 | 备注 |
| --- | --- | --- | --- | --- | --- | --- |
| ABE-TD-015 | Windows 原生 Junction 验证 | — | `TESTED` | `evidence/storage-safety/` | 待独立复核 | **原生 Windows 11 实跑**：5 个 junction 负向全通过（read / write / delete / rename + 经词法遍历的 junction 文件），exit 0 |
| ABE-TD-016 | Windows Reparse Point 验证 | TD-015 | `TESTED` | `crates/abe-storage/tests/windows_reparse_boundaries.rs`（10 例，附 `ABE-REPARSE-CAPABILITIES` 能力声明）+ `scripts/check_reparse_coverage.py`（覆盖门禁，12 条用例）+ `docs/assurance/remediation/evidence/storage-safety/manifest.json`（原生 Windows 实跑摘要 + 限制登记） | — | 2026-12-30：**覆盖判定问题已解决**。此前「10 passed / 0 ignored」不可读——用例在无法创建符号链接时打印 `ABE-STORAGE-SKIP` 并**提前返回**，而提前返回仍报「ok」；Rust 对通过的用例捕获 stdout，未加 `--nocapture` 的运行会**隐藏该标记**，故旧数字具有误导性。实测把覆盖**分成两台互补主机**：① 参考主机（原生 Windows 11，WSL 可用，无符号链接权限）——两个 one-way junction 变体（`IO_REPARSE_TAG_LX_SYMLINK`）**真实执行**并被拒（存储根 → `ABE-STOR-004`，项目内路径分量 → `ABE-STOR-002`）；② CI 原生 Windows runner（持 `SeCreateSymbolicLinkPrivilege`，无 WSL，run `52650090556`）——**七个符号链接变体全部真实执行**，无一 SKIP（覆盖门禁判「0 would-be failure(s) across 10 declared variants」）。两台合起来，**10 个变体每一个都在原生 Windows 上真实执行过**。CI 侧覆盖门禁已改为 fail-closed（`--require-capability privilege`）：符号链接变体在此处跳过即判回归。**AC-3 就存储根用例已达成**：该用例断言**特定诊断码**且显式禁止退化为路径分量码，关闭根路径 no-follow 防御或组合关闭四层 → 该用例**必须失败**（exit 101）。**仍登记的缺口**：① 自定义 reparse tag / cloud placeholder / volume mount point 未覆盖；② 已覆盖变体只验证**拒绝路径**，不验证「跟随后逃逸」路径；③ 路径分量与竞态用例断言的是安全属性而非特定诊断码，对逐项与组合 mutation **均不敏感**（拒绝会迁移到另一层），故其「不被跟随」属性在本模块未被单独证伪 |
| ABE-TD-017 | Symlink Swap 竞态验证 | TD-015 | `TESTED` | `crates/abe-storage/tests/windows_reparse_boundaries.rs`（`td017_reparse_point_swap_race_write_never_escapes` 等 6 例符号链接竞态/负向 + 能力声明）+ `scripts/check_reparse_coverage.py`（覆盖门禁）+ `docs/assurance/remediation/evidence/storage-safety/manifest.json` | — | 2026-12-30：符号链接竞态的**真实执行**首次发生——CI 原生 Windows runner（持 `SeCreateSymbolicLinkPrivilege`，无 WSL）上，**六个符号链接竞态/负向用例全部真实执行**（此前在参考主机上全部 SKIP，即此前从未被验证）；junction 换入竞态在参考主机上真实执行（200 次写 × 多次独立运行，`escaped=false`，外部字节恒为 `TOP-SECRET-BYTES` 不等于 `PAYLOAD`，含**正向对照**证明未受约束写入确实会逃逸）。**仍登记的缺口**：① 竞态用例对逐项与组合 mutation **均不敏感**——零逃逸由 cap-primitives 层保证而非本模块词法层，故「竞态下不被跟随」这一属性在本模块未被单独证伪；② 真实交换次数仅个位数到十位数（`mklink /J` 为进程启动） |
| ABE-TD-018 | 跨平台行为一致性 | TD-015 ~ 017 | `TESTED` | Linux 基线 `cargo test --workspace --locked` 838+ / 0（2026-12-19）；原生 Windows `cargo test --workspace --locked` 800 / 0（94 目标，junction 负向 5/5）；`cargo clippy --workspace --all-targets -- -D warnings` 两平台 0 诊断；`cargo fmt --all --check` 干净 | — | 双平台基线已取；逐项差异归因（Windows `/proc/self/fd` 缺失等）已在 `docs/assurance/remediation/ABE-REMEDIATION-PENDING-R1.md` §5 阻塞登记显式登记 |

### 3.5 P4 · Release Assurance

| ID | 任务 | 依赖 | 状态 | 证据 | 独立复核 | 备注 |
| --- | --- | --- | --- | --- | --- | --- |
| ABE-TD-019 | Artifact Digest 复核 | — | `TESTED` | `evidence/release-assurance/artifact-manifest.txt`（6 项制品 sha256，三轮复算一致，SBOM 门禁缺输入 fail-closed exit 1）+ `scripts/check_evidence_manifest.py`（复算已提交 blob 摘要，fail-closed；用例 `scripts/tests/test_check_evidence_manifest.py` 11 条全绿，含 10 条负向） | — | 2026-12-29：摘要由「4 项 + 1 项缺摘要」补齐为 6 项实测值；新增摘要自检门禁并接入 CI（job `evidence-manifest`）。复核方独立重算待 TD-023 |
| ABE-TD-020 | Toolchain 证据固化 | — | `TESTED` | `evidence/release-assurance/toolchain-locks.md`（alloy/tla lock 文件 + 摘要；install-tool.sh / verify-tool.sh **存在**，失败路径已实测）；用例 `scripts/tests/test_install_tool.py` 18 条全绿（`Ran 18 tests ... OK`）；真实下载校验 exit 0 | — | 2026-12-29：原记录「install-tool.sh/verify-tool.sh 不存在」为**证据陈述错误**（基线 commit 中即存在）；实为被提交为 100644 非可执行（exit 126），已修正执行位（内容未改）。验收条件 2/3 由 NOT EXECUTABLE 更正为 PASS |
| ABE-TD-021 | Policy Decision 证据 | TD-019, TD-020 | `TESTED` | `evidence/release-assurance/policy-decisions.md`（1 条 ADR 例外覆盖 83 条证据引用；过期即失败路径未触发；ADR 一致性检查篡改时 **exit 1**）；用例 `scripts/test_adr_consistency_negative.py` 全 PASS | — | 2026-12-29：原记录「退出码为 0，未严格 fail-closed」为**取错管道末端退出码**，实测为 1，门禁 fail-closed 成立。「83 条」口径澄清为 1 条例外 / 83 条引用 |
| ABE-TD-022 | Release Evidence 完整性 | TD-019 ~ 021 | `TESTED` | `evidence/release-assurance/release-evidence-checklist.md`（三件套齐全；SBOM 门禁缺输入 exit 1；ADR 一致性检查篡改 exit 1；必需 job 改名后工作流门禁 exit 1）+ `scripts/tests/test_check_workflow_yaml.py` 11 条全绿 | — | 2026-12-29：验收条件 2 的负向传播由 NOT EXECUTED 转为**已实测**（`release-artifacts` 改名 → 门禁 2 项问题、exit 1）。release-artifacts job 未本地完整执行，远端 run 证据仍缺 |
| ABE-TD-023 | 发布独立复核 | TD-022 | `OPEN` | `docs/assurance/remediation/ABE-REV-023-INDEPENDENT-REVIEW-PACK-R1.md`（复核执行包，基线 `aea6d677`：逐条命令 + 通过判据 + 证据归档要求 + 独立性声明 + 结论模板） | 待独立复核方签署 | 2026-12-30：复核包已按当前基线备妥，并从 `docs/reviews/` 迁出（该目录规则 1 禁止实施方口径文档——复核包是复核**工具**，不是复核**结论**）。**裁定未返回**——复核方须未参与 T1–T4；2026-12-30 维护者决定由其本人按复核包执行并签署。裁定返回前本行保持 `OPEN`，不得自行升 `VERIFIED` / `CLOSED` |

### 3.6 P5 · CI 与仓库治理

| ID | 任务 | 依赖 | 状态 | 证据 | 独立复核 | 备注 |
| --- | --- | --- | --- | --- | --- | --- |
| ABE-TD-024 | CI 失败修复 | — | `TESTED` | `evidence/ci-governance/` | 待独立复核 | 已修 **两项**真实失败：REM-R1-F01（`cargo fmt --all`）与 REM-R1-F06（原生 Windows clippy 101 → 0）。`scripts/tests` 85 项全绿 |
| ABE-TD-025 | CI 可复现性 | TD-024 | `TESTED` | 远端 GitHub Actions run `52535949089`（main @ `65c3776a`，conclusion=success，20/20 job 全绿）；`gh api repos/BryanTianjx/agent-behavior-engineering/actions/runs/52535949089/jobs` → jobs=20、with_steps=20、runner_id 全部 > 0（1000007940~1000007959，每 job 8~13 steps）；**2026-12-30 本轮**：run `52570362320`（main @ `22c2e073`）与 run `52574128840`（main @ `1abe64da`）**均 conclusion=success，20/20 job 全绿**，jobs=20 / with_steps=20 / runner_id 全部 > 0（1000007980~1000007999）；全量 mutation 子集（evidence + conformance + capability）实测 **MUTATION GATE PASS: score 97.1%（33/34 killed）**，阈值 80% | — | 2026-12-29：阻塞登记中的「远端 run 证据缺失」解除条件（`runner_id > 0` / `steps > 0`）已由真实远端 run 满足；分支 run `52533374609`（PR #123，20/20 绿）为同一提交的 PR 侧复现。2026-12-30：本轮两次远端 push 的 run 均全绿，且新增的 `check_status_sync` 门禁（已接入 `assurance-register` job）与其 17 条用例（已接入 `gate-self-tests` job）在远端同样通过 |
| ABE-TD-026 | main 分支保护 | TD-024 | `OPEN` | `gh api repos/BryanTianjx/agent-behavior-engineering/branches/main/protection` → HTTP 404 `"Branch not protected"`（2026-12-30 实测，确认保护未生效） | — | **外部能力阻塞**：需维护者授权。2026-12-30 已向维护者提出是否开启，**维护者决定本轮不处理**；本行保持 `OPEN`，缺口如实保留 |
| ABE-TD-027 | 双仓库状态核对 | TD-024 | `TESTED` | `git ls-remote --heads github` 与 `git ls-remote --heads forgejo`：两者均只剩 `refs/heads/main = 65c3776a`（无其他分支）；Forgejo LAN（`forgejo_lan`）经核对为同一仓库的另一条通路（`git@forgejo` → 127.0.0.1:2223，`forgejo.lan:2223`），refs 逐字节相同，已统一为 `forgejo` 单一远端 | — | 2026-12-29：清理全部非 main 分支后逐远端核对 refs 一致 |
| ABE-TD-028 | 最终工作区检查 | TD-023 ~ 027 | `OPEN` | — | — | 须绑定闭环提交 sha |

---

## 3.7 已归档证据（2026-12-26）

| 证据 | 路径 | 摘要 / 要点 |
| --- | --- | --- |
| Runtime 集成实现报告 | `evidence/runtime-integration/ABE-RUNTIME-INTEGRATION-E2E-REPORT-R1.0.md` | 实施侧报告，**未经独立复核**；含 7 条范围限制 |
| Runtime 集成清单 | `evidence/runtime-integration/manifest.json` | 4 条命令 + 5 个产物摘要 |
| 真实会话原始流 ×2 | `evidence/runtime-integration/raw-stream/*.jsonl` | `074a8e4d…c5`（2 次工具调用）/ `f2b93fb1…89`（第 2 次独立采集） |
| 仓库夹具 | `fixtures/runtime/hermes/stream-2026-12-26-001.jsonl` | 与第 1 份原始流**字节相同**（`074a8e4d…c5`） |
| Windows 存储安全清单 | `evidence/storage-safety/manifest.json` | 原生 Windows 11，cmd.exe 调用，D:\abe-td015；junction 负向 **5/5**；workspace 873/0；clippy 0 |
| CI 治理清单 | `evidence/ci-governance/manifest.json` | 9 条命令全绿；`scripts/tests` 85 项全绿；workspace 909/0 |

**独立复核状态**：`ABE-REV-020` 已于 2026-12-26 发起（复核方未参与实现），
**裁定未返回**。因此本表**无** `VERIFIED` 状态，登记表亦**未**申请任何行升级。

---

### 3.8 P6 · 文档治理

| ID | 任务 | 依赖 | 状态 | 证据 | 独立复核 | 备注 |
| --- | --- | --- | --- | --- | --- | --- |
| ABE-DOC-001 | 跨文档状态同步 | — | `TESTED` | `scripts/check_status_sync.py`（门禁：以本表 §3 为唯一权威，重算「未完成整改任务统一计划」§2/§3/§4 与「闭环报告」§2.1 的状态单元，逐项 fail-closed）+ `scripts/tests/test_check_status_sync.py`（14 条用例，含负向）+ 已修正的 `docs/assurance/remediation/ABE-REMEDIATION-PENDING-R1.md` 与 `docs/assurance/closure/ABE-ASSURANCE-CLOSURE-REPORT.md` | — | 2026-12-30 新增（**28 项整改基线 TD-001~028 不变**，本任务为追加的治理任务，总数 29）。修正的跨文档不一致：① 计划 §2 完成度表与本表严重脱节（P0 记 4 TESTED / 实际 5，P4 记 0 / 实际 4，P5 记 0 / 实际 3）；② 闭环报告 §2.1 仍称「TD-010 ~ 014 全部未实施」「TD-019 ~ 023 全部未实施」「TD-025 远端证据仍缺」，而这些任务早已 TESTED；③ 两处状态字段均为手写散文，无可机器校验的形式。改为携带 `TD-xxx~yyy: N STATUS` 形式的**可重算状态单元**，并由门禁逐项重算比对 |

---

## 4. TUI 可视化工作包（独立，不阻塞）

| ID | 功能 | 优先级 | 依赖 | 状态 |
| --- | --- | --- | --- | --- |
| TUI-001 | Project / Model Explorer | P1 | — | `OPEN` |
| TUI-002 | Graph Viewer | P1 | TUI-001 | `OPEN` |
| TUI-003 | Traceability | P1 | TUI-001 | `OPEN` |
| TUI-004 | Execution Monitor | P2 | TUI-002, TD-010 | `OPEN` |
| TUI-005 | Evidence Viewer | P1 | TUI-001, TD-004 | `OPEN` |

> TUI **不得**成为核心领域模型或执行引擎的依赖（只读消费 IR / 轨迹 / 证据）。

---

## 5. 阻塞登记

| 阻塞项 | 类型 | 影响 | 解除条件 | 负责人 |
| --- | --- | --- | --- | --- |
| Codex `Not logged in` | 用户专属步骤 | TD-005 部分 | 用户完成 `codex login` | 用户 |
| main 分支保护未生效 | 外部能力阻塞 | TD-026 | 维护者配置并留拒绝操作证据 | 维护者 |
| CI 当前为红（fmt） | **已解除** | TD-024 | `cargo fmt --all` 已执行，`scripts/tests` 85 项全绿 | 实施方 |
| `windows-clippy` 作业红（T3 回归） | **已解除** | TD-024 | 原生 Windows clippy exit 101 → **0**；但**远端** CI run 证据仍缺 | 实施方 |
| 远端 CI run 证据缺失 | **已解除** | TD-025 | run `52535949089`（main @ `65c3776a`）20/20 绿，20 个 job 的 `runner_id` 均 > 0、steps 均 > 0 | 实施方 |
| Windows `/proc/self/fd` 缺失 | 平台限制 | TD-018 | 显式登记为已知限制并写入正式文档 | 实施方 + 复核方 |
| ADR 证据例外待核验（1 条例外覆盖 83 条证据引用） | 待核验 | TD-021 | 到期（2027-06-30）前重新核验或改写证据绑定 | 实施方 |

---

| Windows reparse 变体覆盖残余缺口 | 覆盖缺口 | TD-016 / TD-017 | 补测自定义 reparse tag / cloud placeholder / volume mount point；验证「跟随后逃逸」路径；为竞态与路径分量用例补可被变异杀死的断言 | 实施方 |
## 6. 如何更新本表

1. **只改状态列与备注列**，不删行（登记表 §7 规则 2 的同源纪律）。
2. 状态推进到 `TESTED` 时，必须同时填入**证据列**（用例名 + 门禁命令 + 真实输出）。
3. 推进到 `VERIFIED` 时，必须同时填入**独立复核列**（复核报告路径 + 被复核 commit sha），
   且复核报告已归档 `docs/reviews/` 并登记进 `docs/reviews/README.md` 清单。
4. 推进到 `CLOSED` 时，必须填入 Issue 编号与关闭裁定记录。
5. 每次更新须在 §7 变更记录追加一行，注明依据。
6. **不得**在本表内修改登记表行状态，也不得以本表内容作为登记表升级依据。

---

## 7. 变更记录

| 版本 | 日期 | 变更 | 依据 |
| --- | --- | --- | --- |
| R1.13 | 2026-12-30 | **阶段 3 恢复推进：TD-016 / TD-017 由 `IMPLEMENTED` → `TESTED`**：① 覆盖判定**可判定化**——`crates/abe-storage/tests/windows_reparse_boundaries.rs` 内声明 `ABE-REPARSE-CAPABILITIES`（每变体所需 `junction` / `privilege` / `wsl`），新增 `scripts/check_reparse_coverage.py`（逐变体判定：既未执行又未报 skip → FAIL；`junction` 能力 skip → 永远 FAIL；`privilege` / `wsl` skip → 报告并附原因，仅 `--require-capability` 指定时才 FAIL）+ `scripts/tests/test_check_reparse_coverage.py`（12 条用例）；② **决定性测量**：CI 原生 Windows runner（run `52650090556`）持 `SeCreateSymbolicLinkPrivilege` → **七个符号链接变体全部真实执行**、无一 SKIP；两个 one-way junction 变体因 runner 无 WSL 而 skip（理由 `WSL failed after 4 attempts`），改由 WSL 可用的参考主机真实执行——两台**互补**主机合计，**10 个变体每一个都在原生 Windows 上真实执行过**；③ CI 侧覆盖门禁由 `--report-only` 翻为 fail-closed（`--require-capability privilege`，`wsl` 故意不要求）；④ 证据清单 `docs/assurance/remediation/evidence/storage-safety/manifest.json` 同步更新（新增 CI 决定性测量条目、修正测试文件摘要 `sha256` / `git_blob`、改写限制登记）；⑤ 计数 **3 OPEN / 0 IN_PROGRESS / 0 IMPLEMENTED / 26 TESTED**，合计 29 项不变，**无条目升 `VERIFIED` / `CLOSED`**（ABE-REV-020 / TD-023 独立复核仍未返回） | `gh api repos/BryanTianjx/agent-behavior-engineering/actions/runs/52650090556/jobs`（Windows job `162932964267` 日志：七个符号链接变体无 `ABE-STORAGE-SKIP`；覆盖门禁判「0 would-be failure(s) across 10 declared variants」）；`python3 scripts/check_reparse_coverage.py`（report-only，0 would-be failures）；`python3 scripts/check_status_sync.py`（PASS）；`python3 scripts/check_remediation_tracker.py`（PASS，29 行 7 包） |
| R1.12 | 2026-12-30 | **本轮成果推送与远端复现**：本轮 7 个提交（`30e7e20a` → `1abe64da`）已推送至 main（github 与 forgejo 两远端 refs 一致）。远端 GitHub Actions run `52570362320`（@ `22c2e073`）与 `52574128840`（@ `1abe64da`）**均 conclusion=success，20/20 job 全绿**，jobs=20、with_steps=20、runner_id 全部 > 0（1000007980~1000007999）。全量 mutation 子集（evidence + conformance + capability）实测 **MUTATION GATE PASS: score 97.1%（33/34 killed）**，阈值 80%——新增的 conformance 用例在远端同被变异门禁覆盖。计数不变：**3 OPEN / 0 IN_PROGRESS / 2 IMPLEMENTED / 24 TESTED**；无条目升 `VERIFIED`/`CLOSED` | `gh api repos/BryanTianjx/agent-behavior-engineering/actions/runs/52570362320/jobs`（jobs=20，success=20，with_steps=20，runner_id 1000007980~1000007999 全部 > 0）；`gh api .../runs/52574128840/jobs`（同）；CI job `Mutation Testing (Deep)` 日志：`MUTATION GATE PASS: score 97.1% (33/34 killed), min 80.0%` |
| R1.11 | 2026-12-30 | **闭环报告任务汇总校正 + 本轮裁定登记**：① 闭环报告 §3「任务级汇总」原为 2026-12-26 的快照（`TESTED` 8/28、`OPEN` 19/28、`IN_PROGRESS` 1/28），与本表严重脱节——已校正为 `TESTED` 24/29、`OPEN` 3/29、`IMPLEMENTED` 2/29、`IN_PROGRESS` 0/29（分母亦由 28 改为 29），§1「任务基线」同步注明「28 项整改基线 + ABE-DOC-001 = 29 项」；② 闭环报告 §5「已知限制与未覆盖范围」原为空表（`（待填）`），已按实际逐条填写 7 项（Windows 符号链接变体 SKIP、SKIP 可见性陷阱、独立复核未返回、分支保护未生效、真实第三方 Runtime E2E、ADR 证据例外、文档元数据门禁未接入 CI）；③ `scripts/check_status_sync.py` 门禁扩展至闭环报告 §3（逐状态计数与分母都必须等于 Tracker 的任务行），用例由 14 条增至 **17 条**（新增计数不符 / 分母不符 / 缺状态行三条负向）；④ **ABE-TD-023** 登记：复核包 `ABE-REV-023-INDEPENDENT-REVIEW-PACK-R1.md` 已按基线 `aea6d677` 备妥并从 `docs/reviews/` 迁出（该目录规则 1 禁止实施方口径文档），维护者决定由其本人执行并签署，**裁定未返回**，本行保持 `OPEN`；⑤ **ABE-TD-026** 登记：`branches/main/protection` 实测返回 404（保护未生效），维护者决定**本轮不处理**，本行保持 `OPEN`，缺口如实保留。计数不变：**3 OPEN / 0 IN_PROGRESS / 2 IMPLEMENTED / 24 TESTED**；无条目升 `VERIFIED`/`CLOSED` | `python3 scripts/check_status_sync.py`（PASS）；`python3 scripts/tests/test_check_status_sync.py`（17 passed）；`gh api repos/BryanTianjx/agent-behavior-engineering/branches/main/protection`（HTTP 404 `"Branch not protected"`） |
| R1.10 | 2026-12-30 | **ABE-DOC-001 跨文档状态同步 + TD-007/008/011/012/013 状态升级**：① **ABE-DOC-001**（新增治理任务，§3.8 P6 · 文档治理）——新增门禁 `scripts/check_status_sync.py`，以本表 §3 为唯一权威，重算「未完成整改任务统一计划」§2/§3/§4 与「闭环报告」§2.1 的状态单元，逐项 fail-closed；新增 `scripts/tests/test_check_status_sync.py`（14 条用例，含 10 条负向）；两份文档的状态字段由手写散文改为**可重算状态单元** `TD-xxx~yyy: N STATUS`。修正的跨文档不一致：计划 §2（P0 记 4 / 实际 5，P4 记 0 / 实际 4，P5 记 0 / 实际 3）、计划 §3（TD-007/008/011/012/013/017/019/020/021/022/025/027 共 11 处状态陈旧）、闭环报告 §2.1（「TD-010 ~ 014 全部未实施」「TD-019 ~ 023 全部未实施」「TD-025 远端证据仍缺」等 8 处）。② **ABE-TD-011 / TD-012 / TD-013** 由 `OPEN` → `TESTED`（恢复语义与崩溃注入用例 `crates/abe-conformance/tests/durable_contract_negative.rs`，14 用例；崩溃注入矩阵按**单次失效** journal 重写，使三个持久化故障点各自对应一个真实执行的用例——原「每个写入都失败」的注入只在第一次写入中止，后两个故障点从未被执行到；3 项定点变异敏感性实测）。③ **ABE-TD-007 / TD-008** 由 `IMPLEMENTED` → `TESTED`（TD-007 四类负向 14 例 + 2 项定点变异；TD-008 已断言/已核验分离 5 例 + ADR-015 成文）。④ **P3 Storage Safety 本轮推迟**——TD-016 / TD-017 保持 `IMPLEMENTED`：复测确认符号链接变体因缺 `SeCreateSymbolicLinkPrivilege` 以 `ABE-STORAGE-SKIP` 显式跳过，未加 `--nocapture` 的运行会隐藏该标记，原「10 passed / 0 ignored」具有误导性；CI 侧可判定化改造属阶段 3 内容，本轮未落地。⑤ 任务总数 28 → **29**（28 项整改基线 TD-001~028 **不变**，新增治理任务 DOC-001）；计数器 **3 OPEN / 0 IN_PROGRESS / 2 IMPLEMENTED / 24 TESTED**；**无条目升 `VERIFIED`/`CLOSED`**（ABE-REV-020 / TD-023 独立复核仍未返回） | `cargo test -p abe-conformance --test durable_contract_negative`（14 passed）；`--test evidence_integrity_negative`（14 passed）；`--test provenance_claimed_vs_verified`（5 passed）；变异实测 M1/M2/M3/M4/M5 转红 2/2/3/1/3 例；`python3 scripts/check_remediation_tracker.py`（PASS，29 行 7 包）；`python3 scripts/check_status_sync.py`（PASS）；`python3 scripts/tests/test_check_status_sync.py`（14 passed）；原生 Windows `cargo test -p abe-storage --test windows_reparse_boundaries -- --nocapture`（10 passed，**7 例 ABE-STORAGE-SKIP**，raw_os_error=1314） |
| R1.9 | 2026-12-29 | **主线收口后的状态回填与计数纠错**：① ABE-TD-025 由 `OPEN` → `TESTED`（远端 GitHub Actions run `52535949089`，main @ `65c3776a`，conclusion=success，20/20 job 全绿，20 个 job 的 `runner_id` 均 > 0、steps 均 > 0，阻塞登记「远端 run 证据缺失」随之解除）；② ABE-TD-027 由 `OPEN` → `TESTED`（github / forgejo 逐远端核对 refs：均只剩 `refs/heads/main = 65c3776a`；Forgejo LAN 与 Forgejo 经核对为同一仓库的两条通路，已统一为 `forgejo` 单一远端）；③ **修正 R1.8 的计数错误**：R1.8 把校正前后的数字写成了 11→9 / 7→4 / 10→15，实际以任务状态表逐行解析为准是 8 OPEN / 8 IMPLEMENTED / 12 TESTED → 8 OPEN / 4 IMPLEMENTED / 16 TESTED（§2 汇总表已同步，详见 §2 口径说明）；④ 阻塞登记「ADR 证据例外 83 条待核验」订正为「1 条例外覆盖 83 条证据引用」。合计 28 项不变，**无条目升 `VERIFIED`/`CLOSED`**（ABE-REV-020 / TD-023 独立复核仍未返回） | `gh api repos/BryanTianjx/agent-behavior-engineering/actions/runs/52535949089/jobs`（jobs=20，with_steps=20，runner_id 1000007940~1000007959 全部 > 0）；`git ls-remote --heads github` / `--heads forgejo`（均只剩 main=65c3776a）；Tracker §3 任务状态表逐行解析（28 行） |
| R1.8 | 2026-12-29 | **ABE-AUD-007 独立技术审计整改轮**：① 计数器以**任务状态表**为准校正（汇总表此前与任务表不一致）：校正前 8 OPEN / 8 IMPLEMENTED / 12 TESTED → 校正后 8 OPEN / 4 IMPLEMENTED / 16 TESTED，合计 28 不变；② ABE-TD-019/020/021/022 由 `IMPLEMENTED` → `TESTED`（新增可复跑自动化证据与真实退出码）；③ ABE-TD-010 补记生产入口装配（审计 ABE-N02：持久化 ReplayGuard 此前只有实现、没有生产装配）；④ 新增审计报告 `docs/audits/ABE-AUD-007_Independent_Technical_Audit_R1.0.md` 与响应登记 `docs/assurance/remediation/ABE-REMEDIATION-AUDIT-R2-RESPONSE.md`（N01~N10 逐条处置）；⑤ 新增证据清单摘要门禁 `scripts/check_evidence_manifest.py` + 11 条用例 + CI job `evidence-manifest`；⑥ 文档订正（frontend README / ADR 索引 / `runtime_hermes.rs` 时钟注释 / Alloy README / Roadmap 基线与 E3-A~E3-B 拆分）。**无条目升 `VERIFIED`/`CLOSED`**（ABE-REV-020 / TD-023 独立复核仍未返回）；产品阶段维持 Engineering Preview — Assurance Hardening | `docs/audits/ABE-AUD-007_Independent_Technical_Audit_R1.0.md`；`docs/assurance/remediation/ABE-REMEDIATION-AUDIT-R2-RESPONSE.md`；实测：`cargo test -p abe-cli --locked --bin abe replay_guard`（5 passed）；`python3 -m unittest scripts.tests.test_check_evidence_manifest`（11 passed）；`python3 scripts/check_evidence_manifest.py`（PASS 5 manifests）；`python3 -m unittest scripts.tests.test_install_tool`（18 passed）；`python3 scripts/check_adr_consistency.py`（PASS，exit 0；篡改时 exit 1） |
| R1.7 | 2026-12-28 | P4 Release Assurance 实施侧证据产出：ABE-TD-019/020/021/022 由 `OPEN`→`IMPLEMENTED`（evidence/release-assurance/：artifact-manifest.txt、toolchain-locks.md、policy-decisions.md、release-evidence-checklist.md、manifest.json）；TD-023 保持 `OPEN`（待独立复核方）。计数器同步为 **11 OPEN / 0 IN_PROGRESS / 7 IMPLEMENTED / 10 TESTED**。G6 Release Assurance 由 `OPEN`→`IN_PROGRESS`（TD-019~022 证据已产出，TD-023 待独立复核）。无条目升 `VERIFIED`/`CLOSED`（TD-023 需未参与实现的独立复核方裁定）。 | `docs/assurance/remediation/evidence/release-assurance/`（5 产物）；`ABE-REMEDIATION-TRACKER-R1.md` |
| R1.2 | 2026-12-26 | 同步实施证据归档与双平台基线：新增 §3.7「已归档证据」（6 项）；ABE-TD-018 由 `OPEN` 转 `IN_PROGRESS`（Linux 909/0 与原生 Windows 873/0 双平台基线已取，逐项差异归因待做）；计数器同步为 **22 OPEN / 1 IN_PROGRESS / 5 TESTED**；独立复核 `ABE-REV-020` 仍**未返回**，故无 `VERIFIED` | `evidence/runtime-integration/manifest.json`、`evidence/storage-safety/manifest.json`、`evidence/ci-governance/manifest.json`；实测：原生 Windows workspace 873 passed / 0 failed（101 块，exit 0） |
| R1.3 | 2026-12-26 | ABE-TD-003 由 `OPEN` 转 `TESTED`（三类异常恢复：非零退出码、部分完成、采集器重启）；新增 `crates/abe-cli/tests/hermes_exception_recovery.rs`（6 用例，6 passed / 0 failed）与 3 个 fixture；`runtime_hermes.rs` 补 `Completed` 重复守卫与 `duplicates.dedup()`；计数器同步为 **21 OPEN / 1 IN_PROGRESS / 6 TESTED**；G1 阻塞项改为 "TD-003 待独立复核" | `cargo test -p abe-cli --test hermes_exception_recovery`（6 passed / 0 failed）；`cargo clippy -D warnings` exit 0；`cargo fmt --all` 无 diff；`pytest scripts/tests` 132 passed |
| R1.4 | 2026-12-26 | ABE-TD-005 由 `OPEN` 转 `TESTED`（第三方 Runtime 兼容性边界）；新增 `evidence/runtime-integration/{hermes,codex,claude,generic,runtime-contract}-capability-matrix.md`（5 个对照表，三态齐全）；计数器同步为 **20 OPEN / 1 IN_PROGRESS / 7 TESTED**；G1 阻塞项保持 "TD-003 待独立复核"（TD-005 不阻塞 G1） | 四门禁全绿：`cargo fmt --all -- --check` 无 diff、`cargo clippy -D warnings` exit 0、`cargo test -p abe-cli -p abe-conformance` 全绿；人工审查 5 个对照表（无伪装 enforced、codex 保留 `Not logged in`） |
| R1.5 | 2026-12-26 | ABE-TD-006 由 `OPEN` 转 `TESTED`（密码学路径复核，P1 Evidence Trust）；新增 `evidence/evidence-trust/ABE-EVIDENCE-TRUST-REVIEW-R1.md`（6 链路重跑 + 失败路径核验表 + REV-019 §2.1 对照 + 残余限制文档）与 `manifest.json`；`docs/reviews/ABE-EVIDENCE-TRUST-REVIEW-R1.md` 已归档并登记进 README.md 清单；计数器同步为 **19 OPEN / 1 IN_PROGRESS / 8 TESTED**；G2 阻塞项改为 "TD-006 待独立复核（ABE-REV-020 裁定未返回）" | `cargo test -p abe-evidence`（70 passed / 0 failed）；`cargo clippy -D warnings -p abe-evidence` exit 0；`cargo fmt --all -- --check` 无 diff；人工审查复核报告（独立性声明、REM-R1-F02 无不符处） |
| R1.1 | 2026-12-26 | 记录首轮实施结果：ABE-TD-001 / 002 / 004 / 015 / 024 → `TESTED`；ABE-TD-003 保持 `OPEN`。新增 3 条实测发现（REM-R1-F05 适配器无 crate 落点 / F06 `windows-clippy` 回归 / `cargo fmt -a` 非法命令）。独立复核 **ABE-REV-020 已发起**，尚未裁定，故无 `VERIFIED` | `docs/assurance/remediation/ABE-REMEDIATION-PLAN-R1.md` R1.1；实测：Linux 全量 909/0、原生 Windows clippy 0、原生 Windows `abe-storage` 0（junction 5/5）、live Hermes E2E 通过 |
| R1.0 | 2026-12-26 | 建立跟踪表：28 项任务 + 5 项 TUI 任务全部 `OPEN`；建立工作包与 G 验收项计数、阻塞登记、更新纪律 | `docs/assurance/remediation/ABE-REMEDIATION-PLAN-R1.md` R1.0；本机实测基线（897/0；1 项 fmt 失败；Hermes 可用；Windows 路径可用） |
