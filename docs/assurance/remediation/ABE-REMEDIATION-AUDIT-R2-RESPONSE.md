---
文档类型：审计整改响应登记
版本：R1.0
建立日期：2026-12-29
对应审计：ABE-AUD-007 独立技术审计 R1.0（基线 main@31c9e130）
对应计划：docs/assurance/remediation/ABE-REMEDIATION-PLAN-R1.md
状态权威提醒：docs/assurance/remediation/ABE-REMEDIATION-TRACKER-R1.md
---

# ABE-REMEDIATION-AUDIT-R2-RESPONSE

本文件是 **ABE-AUD-007 的逐条整改响应登记**：每条审计发现记录「审计判定 → 本轮处置 →
可核验证据 → 仍未闭环的部分」。

**纪律**（沿用 Tracker §6）：

1. 处置状态只用四种：**已修复**（本轮有可复跑证据）／**部分修复**（有进展但仍有明确缺口）／
   **需外部条件**（需要维护者授权、专用环境或第三方账号）／**需独立复核**（实现已完成，
   但按治理规则必须由未参与实现的复核方裁定，本轮**不得**记为已闭环）。
2. 「已修复」必须附**用例名 + 门禁命令 + 真实输出**，否则不予登记。
3. 本文件**不**修改 Tracker 的任务状态列以外的内容，**不**代替 Tracker；两处结论冲突时以 Tracker 为准。
4. 本轮**没有**任何一条达到「已独立验收」——独立复核（ABE-REV-020 / TD-023）仍未返回。

---

## 0. 本轮处置总览

| 编号 | 发现 | 优先级 | 本轮处置 | 主要落点 |
| --- | --- | --- | --- | --- |
| ABE-N01 | 主线 CI 失败 | P0 | 已修复（待远端重跑验证） | `ABE-ADR-015` §5 提交哈希补齐；PR #123 内容已并入本分支 |
| ABE-N02 | 生产 ReplayGuard 未持久化 | P1 | 已修复 | `crates/abe-cli/src/main.rs`（`build_verifier`）、`crates/abe-cli/src/commands.rs`（`--replay-db`） |
| ABE-N03 | Windows Reparse / Symlink 覆盖不足 | P1 | 需外部条件 | 需要具备 `SeCreateSymbolicLinkPrivilege` 的 Windows 原生环境 |
| ABE-N04 | Durable Execution 恢复未闭环 | P1 | 部分修复 | 恢复语义已在文档中显式定义；TD-011 ~ 013 仍 OPEN |
| ABE-N05 | Release Assurance 缺独立复核 | P1 | 需独立复核 | TD-023 维持 OPEN |
| ABE-N06 | 分支保护未形成治理闭环 | P1 | 需外部条件 | 需维护者配置并留拒绝操作证据 |
| ABE-N07 | Runtime 强制执行能力不足 | P1 | 需外部条件（能力边界已登记） | 能力矩阵保持 0 enforced；不得对外宣称强制执行 |
| ABE-N08 | TUI 未实施 | P2 | 需外部条件 | TUI-001 ~ 005 仍 OPEN（不阻塞发布门禁） |
| ABE-N09 | Release Evidence 完整性 | P1 | 已修复 | 新增 `scripts/check_evidence_manifest.py`（fail-closed）+ 清单摘要补实 |
| ABE-N10 | 文档 / 计划 / Tracker 基线不同步 | P1 | 部分修复 | 本文件 + Tracker 计数器校正 + 文档订正 |

> **本轮结论**：P0 的代码侧阻断已解除；P1 中可在本机闭环的项（N02、N09）已闭环并有自动化证据；
> 其余 P1 依赖外部环境、第三方账号或独立复核，**不因本轮整改而降级**。
> 产品阶段维持 **Engineering Preview — Assurance Hardening**。

---

## 1. ABE-N01 · 主线 CI 失败（P0）

**审计判定**：Run #223 的 ADR Consistency Gate 失败；PR #123 / #122 未进入 main。

**处置**：已修复（代码侧）。

| 项 | 落点 | 证据 |
| --- | --- | --- |
| ADR-015 §5 三行证据的 commit 占位符 | `docs/adr/ABE-ADR-015-provenance-asserted-vs-verified.md` | `python3 scripts/check_adr_consistency.py` → 「ADR 一致性检查通过：17 个 ADR 文件均符合规范」，退出码 0 |
| Alloy 历史说明订正（PR #122） | `tools/alloy/README.md` | cherry-pick `6b9c10dc`；文中「sha256 未锁定 / value 为 null」改为历史说明 |
| ADR-015 负向敏感度 | `scripts/test_adr_consistency_negative.py` | 全部负向用例 PASS（含「伪造 commit 哈希必须被拒绝」exit 1） |

**仍未闭环**：远端 CI 未在本轮重跑；「全部 Job 成功」必须以**远端 run** 为准，本地退出码不等于远端结论。

---

## 2. ABE-N02 · 生产 ReplayGuard 未持久化（P1）

**审计判定**：`abe serve` 使用 `Verifier::new(ring)`（默认 `InMemoryReplayGuard`），
`new_persistent()` 无生产入口。

**处置**：已修复。

**改动**：

- `crates/abe-cli/src/commands.rs`：`ServeArgs` 新增 `--replay-db`（环境变量回退 `ABE_REPLAY_DB`）。
- `crates/abe-cli/src/main.rs`：新增 `build_verifier(trust_keys, replay_db)`，
  `run_serve` 改为经由该函数装配验证器。
  **fail-closed 语义**：
  - 未配置 trust ring 且未配置 replay db → 不装配验证器（验证端点保持不可用）；
  - 配置了 trust ring 但**没有** replay db → **拒绝启动**（不得静默降级为内存 guard）；
  - 配置了 replay db 但没有 trust ring → **拒绝启动**（避免无效配置被静默忽略）；
  - replay db 打不开 → **拒绝启动**。

**证据**：

```
$ cargo test -p abe-cli --locked --bin abe replay_guard
running 5 tests
test replay_guard_configuration_tests::no_trust_ring_means_no_verifier ... ok
test replay_guard_configuration_tests::replay_database_without_trust_ring_is_refused ... ok
test replay_guard_configuration_tests::unopenable_replay_database_is_refused ... ok
test replay_guard_configuration_tests::configured_service_uses_the_persistent_replay_guard ... ok
test replay_guard_configuration_tests::verification_service_without_replay_database_is_refused ... ok
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out
```

真实进程级验证（`abe serve`）：

```
$ ABE_TRUST_KEYS=/tmp/ring.json ./target/debug/abe serve --bind 127.0.0.1:0
error: the evidence verification service requires a persistent replay guard: pass --replay-db <path>
       (or set ABE_REPLAY_DB). The in-memory replay guard loses every replay decision on restart
       and is not shared between instances
EXIT=1

$ ABE_TRUST_KEYS=/tmp/ring.json ./target/debug/abe serve --bind 127.0.0.1:0 --replay-db /tmp/replay.db
ABE REST API listening on http://127.0.0.1:58312
$ ls -la /tmp/replay.db
-rw-r--r-- 1 bryan bryan 12288 ... /tmp/replay.db
```

跨重启拒绝重放的行为由既有 API 级测试固定：
`crates/abe-api/tests/integration.rs::persistent_replay_guard_rejects_replay_after_restart`。

**仍未闭环**：SQLite 文件权限、并发、多实例共享同一数据库、备份与恢复策略**尚未**形成证据；
「多实例共享数据库或集中式 ReplayGuard」仍需设计裁定。

---

## 3. ABE-N09 · Release Evidence 完整性（P1）

**审计判定**：四项制品的摘要字段仍是 `PLACEHOLDER_PENDING_GIT_BLOB_HASH`；
`toolchain-locks.md` 关于「脚本不存在」的陈述与事实不符。

**处置**：已修复（两层：数据补实 + 门禁强制）。

### 3.1 数据补实

| 文件 | 改动 |
| --- | --- |
| `docs/assurance/remediation/evidence/release-assurance/manifest.json` | 四项制品填入真实已提交 blob SHA-256；路径改为仓库根相对；新增 `digest_scope` / `digest_scope_note` 明确「内容摘要 ≠ git object id」；`limitations` 按实更正 |
| `.../release-assurance/artifact-manifest.txt` | 第 4 项制品（`scripts/check_sbom_licenses.py`）补齐真实摘要；新增第 5 / 6 项（安装与校验脚本） |
| `.../release-assurance/toolchain-locks.md` | 更正「脚本不存在」的错误陈述；补入真实下载校验与失败路径退出码 |
| `.../release-assurance/policy-decisions.md` | 更正「ADR 检查退出码为 0」的错误结论（实为 1）；澄清「83」= 1 条例外覆盖 83 条证据引用 |
| `.../release-assurance/release-evidence-checklist.md` | 更正「脚本不存在」；补入必需 job 改名的负向传播实测 |
| `docs/assurance/remediation/evidence/storage-safety/manifest.json` | 两项制品补 `sha256`（内容摘要），保留 `git_blob`（对象 id）并标注二者区别 |
| `docs/assurance/remediation/evidence/runtime-integration/manifest.json` | `runtime_hermes.rs` 摘要随本轮改动更新 |
| `evidence/evidence-trust/manifest.json` | `review_report_sha256` 由 `TBD` 填为真实摘要 |

### 3.2 门禁强制（新增）

`scripts/check_evidence_manifest.py`：复算每个证据清单声明的摘要，fail-closed。

- 占位摘要（`PLACEHOLDER_*` / `TBD` / `PENDING` / `—` …）→ 失败；
- 制品登记表（`products` / `artifacts`）条目缺摘要 → 失败；
- 路径在仓库中不存在 → 失败；
- 摘要与文件内容不符 → 失败；
- 摘要与**已提交 blob** 不符（工作区被改过）→ 失败；
- 摘要不是 64 位小写 hex → 失败。

证据：

```
$ python3 scripts/check_evidence_manifest.py
EVIDENCE-MANIFEST PASS: 5 manifest(s) verified
  docs/assurance/remediation/evidence/ci-governance/manifest.json
  docs/assurance/remediation/evidence/release-assurance/manifest.json
  docs/assurance/remediation/evidence/runtime-integration/manifest.json
  docs/assurance/remediation/evidence/storage-safety/manifest.json
  evidence/evidence-trust/manifest.json
EXIT=0

$ python3 -m unittest scripts.tests.test_check_evidence_manifest -v
Ran 11 tests in 1.046s
OK
```

11 条用例中 10 条是**负向**用例（占位摘要 / TBD / 非 hex / 缺摘要 / 摘要不符 / 提交后被改 /
路径缺失 / 清单非法 / 仓库无清单），用于证明门禁真的会拒绝而不是只会通过。

CI 已接入：新增 job `evidence-manifest`（`Evidence Manifest Gate`），
并在 `gate-self-tests` job 中运行本门禁自身的用例；
`--require-job` 清单与 `scripts/tests/test_check_workflow_yaml.py` 的完整 job 清单同步更新。

### 3.3 审计 §5.1 的复核结论（本轮实测）

`toolchain-locks.md` 原称「`tools/scripts/install-tool.sh` 与 `verify-tool.sh` 不存在」。
复核结论：**两个文件在基线 commit `465ccfb70e8677a1d096acbb857bda59dd52922a` 中即已存在**，
因此原记录是**证据陈述错误**，不是能力缺口。

复核同时发现原记录与审计都未指出的第二个事实：两个脚本被提交为 **100644（非可执行）**，
而同目录其余脚本均为 100755，使 README 记录的调用方式必然以退出码 126 失败。本轮已修正执行位
（`git update-index --chmod=+x`，脚本内容一字未改）。

实测（执行位修复后）：

```
$ tools/scripts/install-tool.sh alloy
OK: org.alloytools.alloy.dist.jar verified (sha256 6b8c1cb5...edb78d)      EXIT=0
$ tools/scripts/install-tool.sh tla
OK: tla2tools.jar verified (sha256 936a2620...50e88)                        EXIT=0
$ tools/scripts/verify-tool.sh alloy   -> EXIT=2（本机无 java launcher，报告不可用，绝不 PASS）
$ tools/scripts/verify-tool.sh tla     -> EXIT=2
$ tools/scripts/install-tool.sh bogus  -> EXIT=5
$ python3 -m unittest scripts.tests.test_install_tool -v
Ran 18 tests in 17.145s  OK
```

两个官方发布产物经真实下载后与 `tool.lock.json` 登记的 SHA-256 **逐字节一致**——
该结论是本轮实际下载得出的，不是转述锁文件的自述字段。

**仍未闭环**：TD-020 验收条件 4（复核方独立复跑）与 TD-023（发布独立复核）仍待独立复核方。

---

## 4. ABE-N10 · 文档 / 计划 / Tracker 基线不同步（P1）

**处置**：部分修复。

| 文件 | 改动 |
| --- | --- |
| `docs/audits/ABE-AUD-007_Independent_Technical_Audit_R1.0.md` | 新增：本轮审计登记入库，基线 `main@31c9e130` |
| `docs/audits/README.md` | 索引更新：ABE-AUD-006 改为历史基线，ABE-AUD-007 为最新审计 |
| `docs/roadmaps/ABE-Development-and-Release-Roadmap_R1.0.md` | 顶部加「历史基线」说明（ABE-AUD-003 / PR #58 为 2026-12-07 的历史基线）；E3 拆分为 E3-A / E3-B 并写明能力声明边界 |
| `frontend/visualization-workspace/README.md` | ADR-014 订正为 `Accepted`（TUI-only，Web UI 不属于当前阶段交付范围；本目录仅保留为历史 / 实验性资产） |
| `docs/adr/README.md` | ADR-014 描述订正为「TUI-only 可视化交互架构」；删除「ADR-014 尚未签署」的过期说明 |
| `crates/abe-cli/src/runtime_hermes.rs` | 模块注释订正：collector **不再**写 `clock_source="system"`；实际为 session 完成事件 `"hermes"`、适配器构造的工具调用事件不声明时钟来源 |
| `tools/alloy/README.md` | cherry-pick PR #122（历史说明） |
| `docs/assurance/remediation/ABE-REMEDIATION-TRACKER-R1.md` | 状态与计数器按**任务表**重新校准（见 §6） |

**仍未闭环**：`ABE-AUD-001 ~ 005` 等历史审计的正文基线按治理规则**不得改写**（审计治理规则 1），
因此「基线不同步」只能在索引与状态摘要层解决，历史正文保持原样。

---

## 5. 其余发现的处置

### ABE-N03 · Windows Reparse Point / Symlink 覆盖不足（P1）

**需外部条件。** 目录 / 文件符号链接变体、Symlink Swap 竞态需要具备
`SeCreateSymbolicLinkPrivilege` 的原生 Windows 环境；自定义 Reparse Tag、Cloud Placeholder、
Volume Mount Point 需要特定 Windows 特性环境。本轮**未**删除任何显式 SKIP 的边界用例
（删除会降低覆盖而不是提高覆盖），也**未**声称覆盖完成。

### ABE-N04 · Durable Execution 恢复未闭环（P1）

**部分修复。** 恢复语义已在 ABE-REMEDIATION-PLAN / 本登记中显式定义为
Not Started / Dispatching / Outcome Unknown / Completed / Failed / Reconciliation Required，
并明确 **Exactly-once 不能仅靠本地事件去重实现**。TD-011（幂等恢复）、TD-012（部分完成恢复）、
TD-013（外部副作用验证，含 exactly-once 限定措辞）**仍为 OPEN**，崩溃注入测试尚未建立。

### ABE-N05 · Release Assurance 缺独立复核（P1）

**需独立复核。** TD-023 维持 `OPEN`：复核方须未参与 TD-019 ~ 022 的任何实现，
复核报告归档 `docs/reviews/` 并登记进 `docs/reviews/README.md` 清单。
本轮把 TD-019 ~ 022 的**实施侧**证据补实到可被复核的程度，**不**代替复核裁定。

### ABE-N06 · 分支保护（P1）

**需外部条件。** 需维护者配置 Required Status Checks / PR 审批 / Force Push 限制 /
Branch Ruleset / 管理员绕过权限，并留存**拒绝操作**的证据。TD-026 维持 `OPEN`。

### ABE-N07 · Runtime 强制执行能力不足（P1）

**需外部条件（能力边界已登记）。** 第三方 Runtime 能力矩阵保持
`0 enforced / 3 conditional / 1 native-unbound / 4 not-enforced / 2 unknown`；
ABE 当前具备 Observation / Evidence / Verification / Conformance 四层基础，
**Enforcement**（在动作执行前阻止违规）尚未形成证明。文档口径已统一为「不具备强制执行能力」。

### ABE-N08 · TUI 未实施（P2）

**需外部条件。** TUI-001 ~ TUI-005 仍 `OPEN`；按 ADR-014 当前阶段 TUI-only，
但 TUI 不阻塞发布门禁。

---

## 6. Tracker 计数器校正

审计指出「多份文档状态数据互相冲突」。核对发现 **Tracker §2 工作包进度表与 §3 任务状态表本身
不一致**（P0 记 1 OPEN + 4 TESTED，实际 5 TESTED；P3 记 1 OPEN + 1 IMPLEMENTED，实际
2 IMPLEMENTED + 2 TESTED；P5 记 5 OPEN，实际 1 TESTED + 4 OPEN）。本轮以**任务状态表**为准校正汇总表。

> **口径**：所有计数均由 §3 任务状态表**逐行解析**得出（28 行，状态列四取一），不再由汇总表反推。
> 首版本登记曾把「审计时点汇总表」的数字误当作「任务表为准」的数字（11/7/10），已更正。

| 口径 | 审计时点汇总表（错） | 审计时点任务表（对） | 本轮后任务表 |
| --- | --- | --- | --- |
| OPEN | 11 | 8 | 6 |
| IN_PROGRESS | 0 | 0 | 0 |
| IMPLEMENTED | 7 | 8 | 4 |
| TESTED | 10 | 12 | 18 |
| VERIFIED / CLOSED | 0 / 0 | 0 / 0 | 0 / 0 |

「本轮后」叠加了两件事：

1. TD-019 ~ 022 由 `IMPLEMENTED` → `TESTED`（有自动化用例 + 真实退出码 + 可复跑证据）；
2. TD-025 / TD-027 由 `OPEN` → `TESTED`（远端 CI run `52535949089` 的 runner_id / steps 证据；
   github / forgejo 逐远端 refs 核对），对应主线合并与分支清理后的状态回填。

合计 28 项不变。**VERIFIED / CLOSED 仍为 0**：本轮没有任何一项取得独立复核结论。

---

## 7. 本轮**未**做的事（明确边界）

- **未**推送、未合并、未发布、未关闭任何 Issue；
- **未**修改 `docs/reviews/` 中的任何既有复核报告（复核产物只能由复核方写）；
- **未**把任何条目提升为 `VERIFIED` 或 `CLOSED`；
- **未**实现 TUI、Durable Execution 恢复语义（TD-011 ~ 013）、TLA+ / Alloy 性质编码（E3-B）；
- **未**删除任何因平台能力不足而显式 SKIP 的边界测试；
- **未**宣称已通过远端 CI 全量重跑；
- **未**处理 `scripts/check_doc_metadata.py` 的全仓失败：该脚本判定 90 份文档「缺 front-matter」
  （包括全部 ADR、Tracker 与既有审计报告等**未由本轮改动**的文档），且未接入任何 CI job。
  它与仓库实际使用的中文 front-matter 约定不兼容，属独立工作项；本轮不把它算作门禁，
  也不把它记作「已修复」。

---

## 8. 下一轮建议

1. 远端 CI 在本分支合入后重跑，确认全部 Job 成功（含新增 `Evidence Manifest Gate`）。
2. 由**未参与实现的**复核方完成 TD-023 / ABE-REV-020，产出首批 `VERIFIED` 证据。
3. 维护者落地分支保护与 Required Checks，并留存拒绝操作证据（TD-026）。
4. 具备权限的 Windows 原生环境补齐 TD-016 / TD-017 的符号链接变体（ABE-N03）。
5. TD-011 ~ 013 建立崩溃注入测试矩阵，把恢复语义从文档推进到可执行证据（ABE-N04）。
