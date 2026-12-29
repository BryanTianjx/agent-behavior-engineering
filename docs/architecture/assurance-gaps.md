# ABE 审计缺口登记表（Assurance Gap Register）R1.27

**文档类型**：工程治理登记表（人可读）
**基线**：`main` @ `a808e9ca`（R1.27 校准点；含 TD-015 修复后的 `ae4e50f fix(storage): map Windows symlink-root error 681 to ABE-STOR-004`；前一校准点 `7900220`（R1.26））
**最近校正**：`main` @ `7900220`（R1.26：建立 **ABE Assurance Remediation & Closure Phase** 执行基线——`docs/assurance/`（目录说明 + `REV-019/findings.md` 结构化发现表 + `remediation/ABE-REMEDIATION-PLAN-R1.md` 28 项任务基线 + `remediation/ABE-REMEDIATION-TRACKER-R1.md` 状态跟踪 + `remediation/evidence/` 六工作包证据区 + `closure/ABE-ASSURANCE-CLOSURE-REPORT.md` 闭环报告骨架）；把 REV-019 的 #111–#116 判定逐条落到登记表行与 28 项任务，给出依赖图、G1–G8 可判定退出条件与证据规范；本轮**无行状态变更**（§5 全表口径 62 条与分布 **5 / 51 / 0 / 6** 不变），REV-019 权威副本仍留在 `docs/reviews/` 不移动（避免打断本表 §8、`docs/reviews/README.md`、路线图 §9.5 三处锚点）；登记 4 条本轮**实测**发现：REM-R1-F01（`cargo fmt --all --check` 在 `crates/abe-conformance/src/test_support.rs:52` 失败 → CI job `gate-self-tests` 红）、REM-R1-F02（REV-019 §2.1 对 T1 的五项描述与代码实测不符，已归 ABE-TD-006 逐条更正）、REM-R1-F03（Windows 原生执行路径经 `cmd.exe` 可用，非「不可得」）、REM-R1-F04（真实 Hermes `stream-json` 调用可用，#113 技术阻塞解除）；实测：`cargo test --workspace --locked` exit 0（897 passed / 0 failed / 0 ignored）、`scripts/check_assurance_register.py` PASS、`scripts/check_adr_consistency.py` PASS、`scripts/check_doc_consistency.py` PASS、`scripts/check_workflow_yaml.py .github/workflows/ci.yml` PASS、`python3 -m unittest discover -s scripts/tests` **1 项 FAIL**（REM-R1-F01））；`main` @ `3b4b1b0`（R1.25：独立复核 `ABE-REV-019` 报告 `docs/reviews/ABE-REV-019-INDEPENDENT-REVIEW_R1.0.md` 形成，冻结基线 `52dc1c4`，对 Issue #111–#116 逐项判定：#111 CONFIRMED、#112/#114/#115/#116 DESIGN GAP（分别由 T1/T2/T3/T4 整改，待独立复核）、#113 INSUFFICIENT EVIDENCE（真实第三方 Runtime E2E 仍无独立证据，本轮唯一未关闭的 P0）；本轮**无行状态变更**（按 §7 规则 1/6，T1–T4 条目最高只能写「待重新验证」，不得自行升 `VERIFIED`），§5 全表口径 62 条 / 5 / 51 / 0 / 6 **无变更**；顺带对齐 R1.24 遗留的版本号不一致——文档首行标题此前仍写 `R1.23`、§5 口径标注 `（R1.23）`，而 §8 变更记录最新行已是 `R1.24`，本轮一并改为 `R1.25`；实测：`cargo test --workspace --locked` exit 0（897 passed / 0 failed / 0 ignored，77 个测试二进制）、`scripts/check_assurance_register.py` PASS、`scripts/check_adr_consistency.py` PASS、`scripts/check_doc_consistency.py` PASS；`main` @ `6a14da1`（R1.24：Windows clippy 门接入 CI（新增 `windows-clippy` job，并加入 workflow YAML 门禁的 `--require-job` 清单），接入前先跑原生 Windows clippy 并逐个修掉真实报出的诊断（alloy 6 处 / tla 2 处 / storage 1 处 `clippy::unnecessary_unwrap`），修后原生 Windows `cargo clippy --workspace --all-targets --locked -- -D warnings` 退出码 0、0 诊断（修前 101）；本轮只接 lint 门，Windows 测试套件仍由既有 `path-safety` job 承担；R1.23：ABE-008 经独立复核 `ABE-REV-017` 升 `VERIFIED`/`已闭环`（复核方未参与实现，被复核提交 `63a3426` / tree `68c65e0d129e9064e440450b901d3aa1ed064693`），§5 全表分布同步为 5 / 51 / 0 / 6；R1.22：ABE-008 Producer 来源绑定整改（`ToolCallCollector` / `ReferenceRuntime` 只对自己发起的事件打来源标记，外部来源事件不被代签），全表唯一待整改代码缺口关闭；同轮修正 §5「全表当前口径」归属分布计数（实为 4 / 51 / 1 / 6，原写 4 / 50 / 2 / 6），并给门禁补规则 7（归属分布 ↔ 实际行）；R1.20：修复 R1.17 / R1.19 遗漏 §4.1 造成的登记缺陷——§4.1 的 ABE-001/002/005/006/010/012 六行 `IMPLEMENTED` + `已闭环` 违反 §7 规则 6，改为 `待重新验证`；§5 补「全表当前口径」全表 62 条（= 57 finding + 5 GAP-EV；已闭环 2 / 待重新验证 52 / 待整改 2 / 外部能力阻塞 6），更正 R1.17 / R1.19 的「全表 50 条」口径；`evidence-policy.md` §7 散文与登记表对齐；新增 `scripts/check_assurance_register.py` 门禁（规则 1/2/6 + 两表一致 + §5 分布一致）与 16 项负向用例，接入 CI。R1.19：Windows 执行环境就绪（Windows 11 + cargo 1.98.1，可经 `cmd.exe` 从 WSL 调用），AC-1 完成——新增 junction 负向测试并在 Windows 全量 800 passed / 0 failed，修掉 3 个预存的 Unix 假设（`/bin/true`、argv 路径分隔、`/bin/sh` 测试桩），R1.18 之后无状态升级；R1.18：AC-3 锚点/证据补齐（AUD3-F11/F12、AUD4-F05/F06、ABE-AUD-002-F08 记载 Linux 基线与 Windows 未执行边界）；R1.17 按 §2.1 校正 29 条 `IMPLEMENTED` + `已闭环` 的归属为 `待重新验证`，补 §7 规则 6；R1.16 登记 F02/F03/F09 三条独立复核结论、重算 §5 计数、修表头基线；R1.15 整改 AUD5-F09（提交 `086d6fc`）；R1.14：收敛 §5 计数并登记 R1.14；R1.13 校正状态分布；R1.12 对齐 `bba6613`；R1.10 对齐 `e784555`；R1.9 对齐 `90e51d6`；R1.8 对齐 `25158a9`；R1.7 收尾 R1.6 并登记复核卡；R1.5 收尾 R1.4 并同步 `evidence-policy.md`；R1.4 校正 AUD5-F10；R1.3 登记 ABE-REV-012 整改与 Storage 读路径锚点；R1.20 复核登记：独立复核 `ABE-REV-016`（复核方未参与实现；`docs/reviews/README.md` 清单已登记，临时工作区原件已归档进仓）PASS AC-1/AC-2/AC-3，P0/P1 = 0、P2 = 2（P2-1 Windows clippy 未拦截、P2-2 junction 后文件负向待入 suite）、P3 = 5；**不整行升 `VERIFIED`**——Windows 写/删/改名与其他 reparse 负向未覆盖，F03 维持 `待重新验证`；审计源 `docs/audits/` 字节未变；P3-4 表头基线修正到 `4e50264`；P2-1 已按 R1.21 修复（`process.rs::terminate` 改为每平台自包含，Windows clippy 中 `abe-model` 错误 = 0；剩余 5 处 error 为 `abe-formal-alloy` 预存 unused），Windows clippy 门已于 R1.24 接入 CI（`windows-clippy` job）；P3-1 exit-5 注释与 R1.16 引用属已接受范围边界（row 182 已登记）；条目状态以 §8 变更记录与各行「证据锚点」列为准）
**登记表建立日期**：2026-12-17
**关联 Work Item**：`ABE-REV-011-GAP-REGISTRY`（`wi_2a771d2194224bc3`）；本次登记补充对应 `ABE-REV-012-REVIEW-REMEDIATION`（`wi_f57323c2e0e9412a`）

---

## 1. 本文档的目的

ABE 仓库里存在多份审计报告，每份各自编号。这些编号**语义互不相同**，但 ID 形似，直接引用会导致「A 审计的 F03 已修复」被误当成「B 审计的 F03 已修复」。

本文档提供**唯一一份可复核的状态登记表**：

- 每条 finding 都带**来源文档锚点**（文件名 + 章节 + 条目号），杜绝裸编号。
- 每条 finding 都带**证据锚点**——仓库内可定位的代码位置（`文件:行号`）或可复跑的验证命令。
- 状态只依据实测，不依据「看起来已实现」。

**本表不替代缺陷跟踪。** 状态由本文档登记，修复由独立实现卡承载，关闭由独立评审裁定。

---

## 2. 状态词表

| 状态 | 含义 | 进入该状态所需的证据 |
| --- | --- | --- |
| `OPEN` | 已确认的差距，尚未开始修复 | 审计文档条目 + 复现方式或缺失代码位置 |
| `IMPLEMENTED` | 代码已实现该行为，但尚未有针对它的独立验证 | 代码位置（`文件:行号`） |
| `TESTED` | 有自动化用例覆盖该行为（含负向路径），本地门禁通过 | 用例名/测试目标 + 门禁命令与真实输出 |
| `VERIFIED` | 有**独立于实现方**的复核证据，结论绑定具体 commit | 复核报告路径 + 被复核的 commit sha |
| `CLOSED` | 已在缺陷跟踪系统中关闭 | Issue 编号 + 关闭裁定记录 |

**`IMPLEMENTED` 与 `VERIFIED` 的分界**：前者只看代码在不在，后者要求复核方没有参与该条目的实现。
**禁止「改个状态标签就关缺陷」**：任何状态从 `IMPLEMENTED` 升到 `VERIFIED`，必须能在本表「证据锚点」列指到一个复核产物。

### 2.1 归属词表

| 归属 | 含义 |
| --- | --- |
| `已闭环` | 该条目在本仓范围内已完成并达到 `VERIFIED` |
| `待整改` | 差距仍在本仓范围内且可闭环 |
| `待重新验证` | 代码已实现，但缺少独立复核或复核证据已过期 |
| `外部能力阻塞` | 需要本仓以外的能力（真实 Runtime、CI runner、账单、网络）才能判定 |
| `超出本仓范围` | 属于架构决策或运维环境，本仓无法闭环 |

---

## 3. 编号体系对照（先读这一节再看主表）

仓库中并存 **5 套** finding 编号：

| 编号形态 | 来源文档 | 条目数 | 编号范围 |
| --- | --- | --- | --- |
| `ABE-0xx` | `docs/audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md` §12 | 12 | ABE-001 … ABE-012 |
| `ABE-AUD-002-Fxx` | `docs/audits/ABE-AUD-002-...md` §4「审计发现与整改任务」 | 10 | F01 … F10 |
| `AUD3-Fxx` | `docs/audits/ABE-AUD-003-全面工程审计与整改基线_R1.0.md` §3「逐项审计发现与验收定义」 | 14 | F01 … F14 |
| `AUD4-Fxx` | `docs/audits/ABE-AUD-004_Full_Engineering_Audit_R1.0.md` §5 | 9 | F01 … F09 |
| `AUD5-Fxx` | `docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md` §5 | 12 | F01 … F12 |

> **跨编号的 ID 相同不代表同一问题。** 例如 `ABE-AUD-002-F04`（Conformance 四态与规则级结果聚合）与 `AUD5-F04`（Conformance 强制证据匹配依赖证据信封自述 trust_level）ID 相同、主题不同；`AUD3-F04`（Evidence Trust 未强制消费签名验证结果）又是第三个主题。

### 3.1 主题级对照

下表按**技术主题**横向对齐五套编号。对齐关系基于条目标题语义与代码锚点判定，非编号推断。

| 技术主题 | ABE-001 体系 | AUD-002 | AUD-003 | AUD-004 | AUD-005 | 判定 |
| --- | --- | --- | --- | --- | --- | --- |
| Evidence 摘要消费端重算 | ABE-001 | F01 | — | — | — | 同义 |
| Conformance 消费端 TrustPolicy 重算 | ABE-002 | F02 | F04 | F08 | F04 | 同义（同一信任链缺口的不同轮次复核） |
| 四态 Conformance 语义可达 | ABE-005 | F04 | — | — | — | 同义 |
| TLA+ / Alloy 真实执行闭环 | ABE-003 | F03 | — | F03 | F09 | 部分重叠（CI 门禁 vs 工具 JAR 摘要校验） |
| Alloy 真实执行闭环 | ABE-004 | F03 | — | F04 | F09 | 部分重叠 |
| Capability Scope 端到端保留 | ABE-006 | F05 | — | — | — | 同义 |
| Durable Execution 恢复语义 | ABE-007 | F06 | F06 | — | — | 同义 |
| Runtime Adapter 证据来源与完整性 | ABE-008 | F07 | F13 / F14 | F09 | F11 | 部分重叠（采集 vs 端到端验收） |
| Runtime Contract 真实强制执行 | ABE-009 | F07 | F14 | F09 | F11 | 部分重叠 |
| 许可证 / SBOM 元数据 | ABE-010 | F10 | F10 | — | F06 | 同义 |
| Mutation / Fuzz / Property 测试 | ABE-011 | F09 | F02 / F08 / F09 | F03 / F04 | F02 | 部分重叠 |
| ADR 到代码与发布证据追溯 | ABE-012 | F10 | F03 | F02 | F08 / F10 | 同义 |
| CI Workflow 结构与失败吞没 | — | — | F01 / F02 | F01 | F01 | 同义 |
| Verified 加载强制信任锚点 | — | — | F05 | — | — | 独立主题 |
| Epoch 时间戳哨兵 | — | — | F07 | F07 | F07 | 同义 |
| Storage 路径边界 / Symlink TOCTOU | — | F08 | F12 | F06 | F03 | 同义（同一绕过点） |
| ToolCall execution 归属校验 | — | — | — | — | F05 | 独立主题 |
| 审计编号冲突本身 | — | — | — | — | — | 见 §6 |

---

## 4. 主登记表

状态口径见 §2。每条 finding 的「证据锚点」必须是仓库内可定位位置或可复跑命令。

### 4.1 AUD-001 体系（`ABE-0xx`）

来源：`docs/audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md` §12

| 条目 | 标题 | 优先级 | 状态 | 证据锚点 | 归属 |
| --- | --- | --- | --- | --- | --- |
| ABE-001 | Evidence Digest 未在消费端重算 | P0 | `IMPLEMENTED` | `crates/abe-conformance/src/report.rs:266`（`check_with_payloads`） | 待重新验证 |
| ABE-002 | Conformance 消费 Producer 自报 Trust Level | P0 | `IMPLEMENTED` | `crates/abe-evidence/src/trust.rs:120`（`effective_trust_at`）；`crates/abe-evidence/src/binding.rs:240` | 待重新验证 |
| ABE-003 | TLA+ 真实验证闭环未完成 | P0 | `IMPLEMENTED` | `crates/abe-formal-tla/src/runner.rs:291`（子进程组监管）；CI 侧 `.github/workflows/ci.yml` TLA+ job | 待重新验证 |
| ABE-004 | Alloy 真实验证闭环未完成 | P0 | `IMPLEMENTED` | `crates/abe-formal-alloy/src/runner.rs:235`；CI 侧 `.github/workflows/ci.yml` Alloy job | 待重新验证 |
| ABE-005 | INCONCLUSIVE 状态不可达 | P1 | `IMPLEMENTED` | `crates/abe-conformance/src/report.rs:87`、`:985` | 待重新验证 |
| ABE-006 | Capability Scope 映射可能丢失 | P1 | `IMPLEMENTED` | `crates/abe-core/src/capability_scope.rs:95`（`contains` 全维度 fail-closed 匹配）、`:112`（`is_valid` 撤销/过期）；`crates/abe-conformance/src/runtime.rs:904`（`has_capability` 按 scope 判定）、`:299`（强类型 `CapabilityScope` 授权）；负向用例 `runtime.rs:1797`/`:1831`/`:1865`/`:1899`/`:1933`/`:1967`/`:2000`/`:2032`/`:2066` 共 9 条 | 待重新验证 |
| ABE-007 | Durable Execution 外部副作用恢复未完整验证 | P1 | `IMPLEMENTED` | `crates/abe-conformance/src/runtime.rs:940`（`ExecutionOutcome`，含 `Indeterminate`） | 待重新验证 |
| ABE-008 | Runtime Adapter 事件完整性/来源可信性不足 | P1 | `VERIFIED` | **Producer 来源绑定已完成（实施起于 2026-12-23，入库与独立复核 2026-12-24，R1.22 / R1.23）**：`RuntimeEvent.producer` 字段自 AUD3-F14 引入，但真正写事件的 `ToolCallCollector` 与 `ReferenceRuntime` 一律硬编码 `producer: None`——provenance 链的 `tool_call`(3) / `runtime_event`(4) 节点在生产路径上永远绑不上来源，链只能由测试手工构造的 `RuntimeEvent` 闭合。现两者各持可选 `producer: Option<StableId>`（`crates/abe-conformance/src/collector.rs:51`（字段）/`:83`（`with_producer`）/`:89`（`set_producer`）；`crates/abe-conformance/src/runtime.rs:173`/`:311`/`:317`），并**只对自己发起的事件**打来源标记（`collector.rs:143`/`:207`/`:266`/`:314`/`:357`；`runtime.rs:456`/`:727`/`:926`）。**不代他人背书**：从外部源 drain 进来的事件保留其自带 producer，collector 不得改写（`crates/abe-conformance/tests/producer_binding.rs:155`）；未绑定时事件保持 `producer: None`（诚实「未断言」态），消费端不得据此视为已验证（`:113`）。**端到端闭环（生产路径）**：collector 发出的事件 → `ProvenanceChain::from_execution` → `Verified`，`ConformanceReport.provenance_verdict` 同步 `Verified`（`crates/abe-conformance/tests/producer_binding.rs:54`）。复合键 `(execution_id, tool_call_id)` 仍在（`collector.rs:46`）。**独立复核**：``docs/reviews/ABE-REV-017-ABE-008-PRODUCER-BINDING-INDEPENDENT-REVIEW_R1.0.md``（复核方 `verifier` 未参与实现；被复核提交 `63a3426` / tree `68c65e0d129e9064e440450b901d3aa1ed064693`；PASS，P0/P1/P2 = 0，P3 = 4）——复核方独立重跑全部门禁（853/0、233/0、5/0、62 rows、81 OK），并自做 4 组变异（每组恰好打掉对应那一条）与 4 类门禁篡改（全部 fail-closed）。**范围限制**：仅 Linux 执行范围；Windows 行为未验证，真实第三方 Runtime 采集未验证（仍属 AUD3-F13 / AUD5-F11 外部能力阻塞），不得读作跨平台或真实 Runtime 结论；producer 为发起方**自述**，本条只证明「来源已被绑定/断言」，不证明「来源已被独立核验」。**P3 残余（不阻塞）**：`events.rs:133/:162/:190` 三个便利构造函数仍硬编码 `producer: None`（全仓无生产调用点，`None` 是诚实默认；API 对称性改进可另开条目） | 已闭环 |
| ABE-009 | Runtime Contract 真实强制执行未验收 | P1 | `OPEN` | 无 — 依赖真实第三方 Runtime 采集，本仓无法闭环 | 外部能力阻塞 |
| ABE-010 | GitHub License 与 Cargo 声明不一致 | P1 | `IMPLEMENTED` | `scripts/check_sbom_licenses.py:113`（commit 绑定 + 缺输入即失败） | 待重新验证 |
| ABE-011 | Mutation/Fuzz/Property 测试体系不足 | P2 | `IMPLEMENTED` | `scripts/mutation_gate.py`；`fuzz/fuzz_targets/{ir_parser,msc_parser,sdl_parser,bpmn_parser}.rs`；`crates/abe-backend-*/tests/fuzz_regression.rs` | 待重新验证 |
| ABE-012 | ADR 到代码/测试/发布证据追溯不足 | P2 | `IMPLEMENTED` | `scripts/check_adr_consistency.py:78`（`parse_lifecycle_status` 白名单校验） | 待重新验证 |

### 4.2 AUD-002 体系（`ABE-AUD-002-Fxx`）

来源：`docs/audits/ABE-AUD-002_全面工程审计与整改基线_R1.0.md` §4「审计发现与整改任务」

| 条目 | 标题 | 优先级 | 状态 | 证据锚点 | 归属 |
| --- | --- | --- | --- | --- | --- |
| ABE-AUD-002-F01 | Evidence Digest 消费端强制校验 | P0 | `IMPLEMENTED` | `crates/abe-conformance/src/report.rs:266` | 待重新验证 |
| ABE-AUD-002-F02 | Producer Identity 与 TrustPolicy 消费端重算 | P0 | `IMPLEMENTED` | `crates/abe-evidence/src/trust.rs:120`；`crates/abe-evidence/src/verification.rs:185`（`TrustAnchor`） | 待重新验证 |
| ABE-AUD-002-F03 | TLA+ / Alloy 真实模型检查 CI 门禁 | P0 | `IMPLEMENTED` | `.github/workflows/ci.yml`；`crates/abe-formal-tla/src/runner.rs:291` | 待重新验证 |
| ABE-AUD-002-F04 | Conformance 四态与规则级结果聚合 | P0 | `IMPLEMENTED` | `crates/abe-conformance/src/report.rs:87` | 待重新验证 |
| ABE-AUD-002-F05 | Capability Scope 完整匹配 | P1 | `IMPLEMENTED` | 同 ABE-006（`crates/abe-core/src/capability_scope.rs:95`、`crates/abe-conformance/src/runtime.rs:904`；9 条负向用例） | 待重新验证 |
| ABE-AUD-002-F06 | Durable Execution Contract 与恢复语义 | P1 | `IMPLEMENTED` | `crates/abe-conformance/src/runtime.rs:940` | 待重新验证 |
| ABE-AUD-002-F07 | Runtime Adapter Protocol 与真实执行拦截 | P1 | `OPEN` | `crates/abe-conformance/src/collector.rs:6`（采集器存在，无真实 Runtime 拦截） | 外部能力阻塞 |
| ABE-AUD-002-F08 | File Store 路径边界与符号链接安全 | P1 | `IMPLEMENTED` | 词法门禁与负向用例在 `crates/abe-storage/src/confined.rs:336`（`read_to_string`）、`:349`（`read`）、`:698`（外指向 symlink 拒绝）、`:799`（bounded replacement 竞态）；读路径已改为句柄级 no-follow（`:378-391`）。Linux 独立复核：`docs/reviews/ABE-REV-012-F03-INDEPENDENT-REVIEW_R1.0.md`（`t_b15fc085`，`6ab501c`，853 passed / 0 failed，含 15 项对抗测试）。**Windows 已执行（2026-12-19，R1.19）**：新增 `read_rejects_junction_pointing_outside_project_root`（`confined.rs` 测试模块），Windows 11 上 `cargo test --workspace --locked` 800 passed / 0 failed；该测试在「跳过词法拒绝 + `FollowSymlinks::Yes`」的 mutant 下**失败**（返回 `ABE-STOR-003` 访问拒绝而非 `ABE-STOR-002`），说明断言对防御失效敏感；正向对照确认 junction 确实指向根外、无约束读取可读到 `OUTSIDE-JUNCTION-SECRET`。残余：本执行为实现侧自跑，非独立复核 | 待重新验证 |
| ABE-AUD-002-F09 | Property / Fuzz / Mutation Testing | P1 | `IMPLEMENTED` | `scripts/mutation_gate.py`；`fuzz/fuzz_targets/` | 待重新验证 |
| ABE-AUD-002-F10 | ADR、许可证元数据与保证证据追踪 | P1 | `IMPLEMENTED` | `scripts/check_adr_consistency.py:78`；`scripts/check_sbom_licenses.py:113` | 待重新验证 |

### 4.3 AUD-003 体系（`AUD3-Fxx`）

来源：`docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3「逐项审计发现与验收定义」

| 条目 | 标题 | 优先级 | 状态 | 证据锚点 | 归属 |
| --- | --- | --- | --- | --- | --- |
| AUD3-F01 | CI Workflow YAML 结构异常 | P0 | `IMPLEMENTED` | `scripts/check_workflow_yaml.py:37`（required job 存在性校验） | 待重新验证 |
| AUD3-F02 | Fuzz / Mutation / Deep Quality 失败被吞 | P0 | `IMPLEMENTED` | `scripts/mutation_gate.py` — 无 `\|\| true` 吞错路径 | 待重新验证 |
| AUD3-F03 | ADR Consistency 状态与证据检查不完整 | P0 | `IMPLEMENTED` | `scripts/check_adr_consistency.py:78`；`scripts/test_adr_consistency_negative.py` | 待重新验证 |
| AUD3-F04 | Evidence Trust 未强制消费签名验证结果 | P0 | `IMPLEMENTED` | `crates/abe-evidence/src/verification.rs`（`Verifier::verify_at`）；`crates/abe-api/src/routes.rs:162`（`/v1/evidence/verify`） | 待重新验证 |
| AUD3-F05 | Verified Contract 缺少强制信任锚点 | P0 | `IMPLEMENTED` | `crates/abe-evidence/src/verification.rs:199`（`TrustRing` — 非生产者输入）；`crates/abe-cli/src/main.rs:1892`（`ABE_TRUST_KEYS` → `build_verifier`，要求持久化 ReplayGuard） | 待重新验证 |
| AUD3-F06 | Runtime Execution Outcome 语义不一致 | P0 | `IMPLEMENTED` | `crates/abe-conformance/src/runtime.rs:940`；`crates/abe-conformance/tests/runtime_outcome.rs:155` | 待重新验证 |
| AUD3-F07 | Runtime 默认时间戳使用固定 Epoch | P0 | `IMPLEMENTED` | `crates/abe-conformance/src/events.rs:192`（`trait Clock`）、`:201`（`SystemClock`） | 待重新验证 |
| AUD3-F08 | Fuzz Harness 与 Property Test 未达到验收标准 | P0 | `IMPLEMENTED` | `fuzz/fuzz_targets/`；`crates/abe-backend-*/tests/fuzz_regression.rs` | 待重新验证 |
| AUD3-F09 | Mutation Testing 缺少可信报告与阈值 | P0 | `IMPLEMENTED` | `scripts/mutation_gate.py:254`（异常项必填字段校验） | 待重新验证 |
| AUD3-F10 | SBOM License 检查只输出 WARNING | P0 | `IMPLEMENTED` | `scripts/check_sbom_licenses.py:113` — 缺输入即 fail | 待重新验证 |
| AUD3-F11 | Windows Storage 完整回归未执行 | P1 | `IMPLEMENTED` | **Windows 已执行（2026-12-19，R1.19）**：Windows 11 主机（cargo 1.98.1，经 `cmd.exe` 从 WSL 调用）`cargo test --workspace --locked` → **800 passed / 0 failed**，94 个 test 目标全 ok；含新增 junction 负向测试。修掉 3 个此前阻塞 Windows 的预存 Unix 假设：`/bin/true` 硬编码 → 临时 `.bat`/`.sh` 无操作启动器（`abe-formal-alloy/src/runner.rs:375-395`、`abe-formal-tla/src/runner.rs:703-725`）、argv 路径分隔符 `\` vs `/`（`command_argv` 经 `Self::normalize_sep` 输出 `/`，与登记的 `invocation` 一致）、`/bin/sh` 测试桩 → 平台化 `shell()` 测试辅助（`abe-model/src/process.rs` 测试模块，`:300`/`:307`）+ Windows 树杀 `taskkill /T /F`（`terminate` 内 `:279-290`）。Linux 仍 838+/0。残余：实现侧自跑，非独立复核 | 待重新验证 |
| AUD3-F12 | File Store Symlink TOCTOU 待验证风险 | P1 | `IMPLEMENTED` | Linux 已由独立复核覆盖：`docs/reviews/ABE-REV-012-F03-INDEPENDENT-REVIEW-R1.0.md`（卡 `t_b15fc085`，对象 `6ab501c`）记载 `confined.rs:698`（外指向 symlink 拒绝）、`:799`（bounded replacement 竞态），复核方 15 项对抗测试含父目录/项目目录替换；`014a4a2` 已修复绝对路径根因（见 AUD5-F03）。**Windows 已执行（2026-12-19，R1.19）**：junction 负向测试在 Windows 11 上通过（全量 800/0），mutant（跳过词法拒绝 + follow=Yes）下失败，证明断言敏感；正向对照确认 junction 确实指向根外。**Windows reparse 变体专项已执行（2026-12-28，基线 `a808e9ca`）**：新增 `crates/abe-storage/tests/windows_reparse_boundaries.rs`（blob `3ce7a242b215298673aecd8f5fbdf3cb7c850208`），10 passed / 0 failed（连续 3 次稳定）；one-way junction（`IO_REPARSE_TAG_LX_SYMLINK`）变体真实执行并被拒（存储根 → `ABE-STOR-004`，项目内路径分量 → `ABE-STOR-002`）。**AC-3 已达成**：存储根用例断言**特定诊断码**并显式禁止退化为路径分量码，逐项 mutation 测得——关闭根路径 no-follow 防御（`ABE_MUTATE_FOLLOW_SYMLINKS`）或组合关闭四层 → 该用例**必须失败**（exit 101）；属性检查与词法遍历层在根场景下为冗余纵深防御。**边界**：目录/文件符号链接变体因 `SeCreateSymbolicLinkPrivilege` 不可得而显式 SKIP（`raw_os_error=1314`），自定义 reparse tag / cloud placeholder / volume mount point 未覆盖；已覆盖变体只验证**拒绝路径**，不验证"跟随后逃逸"路径 | 待重新验证 |
| AUD3-F13 | 真实第三方 Runtime Adapter 尚未落地 | P1 | `OPEN` | `integrations/` 下为接入契约与样例，无真实 Runtime 采集 | 外部能力阻塞 |
| AUD3-F14 | Runtime 执行与 Evidence Provenance 未形成完整闭环 | P1 | `VERIFIED` | **2026-12-20 管线接入完成（main `30ac7ce`）**：`ProvenanceChain::from_execution`（`crates/abe-conformance/src/provenance.rs`）从真实 contract + RuntimeEvent + EvidenceEnvelope 推导 8 阶段链（0 IR 元素←`source_ir_id`、1 契约声明/2 运行绑定←`contract_id`、3 ToolCall/4 Runtime Event←带 `tool_call_id` 的事件及其 `producer`、5 证据信封←首个 envelope、6 消费者验证←该 envelope 是否 Verified、7 合规结果←report id）。`ConformanceReport.provenance_verdict` 随报告携带；**Contradiction 会把报告降至至多 PARTIAL**（不得以矛盾报告为 Conformant），仅不完整链（缺链/未绑定 producer）以诊断 `ABE-CONF-025` + 备注记录，不因 producer 字段上轮才引入、而把无 producer 的既有执行全部降级。四条端到端（闭环 / 缺 tool_call→MissingLink / 缺 producer→PartiallyVerified / tool_call 不一致→Contradiction）用真实生成契约与 evidence 样例。`trust.rs:148-176` ProducerIdentity 验证是本卡**未覆盖**的独立缺口（现阶段消费者验证直接使用 envelope 的 `verification_status`）。证据：`abe-conformance` 135 / 0 失败；全 workspace 848 / 0；fmt 干净；clippy `-D warnings` 干净；注册表门 PASS（62 rows）。**复核 `t_a49f6f2b`（只读）判定 `changes_requested`：语义边界正确（未绑定 producer -> Conforming + PartiallyVerified + 025 + 备注，宽泛降级被 M2 破坏既有测试而拒绝），但 QA-001（诊断码 19 撞 `CONF_NO_OBSERVATION`）、QA-002（文案误称最多 PARTIAL）、QA-003（Contradiction 分支生产侧不可达）、QA-004（审计/ADR 冲突）为阻塞性 P2，已在 `9d713b8` 修复（独立码 025、真实 tool_call 不匹配检测器 + 端到端测试、审计与 ADR 对齐、注释修正）并重验（847 通过 / clippy / fmt / 门 全绿）。复核 `t_9691f707`（修复后第二轮）：QA-002/QA-003 关闭；QA-001 指出空流同时发 019+025（本轮加 `!events.is_empty()` 守卫 + `empty_stream_emits_only_the_no_observation_diagnostic` 回归测试）、QA-004 指出本行残 019 与过时计数（本轮更正为 025 / 135 / 848 / 四条）；复核 `t_fa292410`（对象 `f84fd69`，修复 `4f0536b`，2026-12-20）以证据关闭：QA-001 空流双诊断（019 与 025 各恰好一条；025 分支由 `!events.is_empty()` 守卫，019 分支未改；非空 MissingLink/Contradiction 仍为 025，Verified 链 025=0）与 QA-004-R1（登记行：025 / 四条 / 135-848 / `IMPLEMENTED`-待重新验证）均 PASS，Row 1 = `VERIFIED`；本行由 `IMPLEMENTED`/待重新验证 升 `VERIFIED`/已闭环。 | 已闭环 |

### 4.4 AUD-004 体系（`AUD4-Fxx`）

来源：`docs/audits/ABE-AUD-004_Full_Engineering_Audit_R1.0.md` §5

| 条目 | 标题 | 优先级 | 状态 | 证据锚点 | 归属 |
| --- | --- | --- | --- | --- | --- |
| AUD4-F01 | Rust 格式门禁在 main 失败 | P0 | `IMPLEMENTED` | `cargo fmt --all --check` 本机退出 0 | 待重新验证 |
| AUD4-F02 | ADR Consistency Gate 与 ADR-011 当前状态表不一致 | P0 | `IMPLEMENTED` | `scripts/check_adr_consistency.py:78` | 待重新验证 |
| AUD4-F03 | Fuzz 命令参数不兼容 | P1 | `IMPLEMENTED` | `.github/workflows/ci.yml` fuzz job | 待重新验证 |
| AUD4-F04 | Mutation job 使用不可安装版本 | P1 | `IMPLEMENTED` | `.github/workflows/ci.yml` mutation job | 待重新验证 |
| AUD4-F05 | Windows Storage 全量回归未通过 | P1 | `IMPLEMENTED` | **Windows 已执行（2026-12-19，R1.19）**：`cargo test --workspace --locked` 800 passed / 0 failed（94 目标），与 AUD3-F11 相同命令与环境；含 junction 负向与全部 TLA/Alloy argv 合同测试。Linux 基线 838+/0 仅作旁证。残余：实现侧自跑，非独立复核 | 待重新验证 |
| AUD4-F06 | Storage symlink race 仍需 adversarial proof | P1 | `IMPLEMENTED` | 同 AUD3-F12：Linux 复核记录 `confined.rs:698`/`:799` 与 15 项对抗测试（`docs/reviews/ABE-REV-012-F03-INDEPENDENT-REVIEW-R1.0.md`，`6ab501c`）；**Windows 已执行（2026-12-19，R1.19）**：junction 负向通过且 mutant 敏感（见 AUD3-F12）。**Windows 竞态专项已执行（2026-12-28，基线 `a808e9ca`）**：junction 换入竞态真实执行（`td017_reparse_point_swap_race_write_never_escapes`，200 次写 × 4 次独立运行，`escaped=false`，外部字节恒为 `TOP-SECRET-BYTES` ≠ `PAYLOAD`，含**正向对照**证明未受约束写入确实会逃逸）；`evidence/storage-safety/symlink-swap-runs.md` 记录逐次统计。**已登记缺口**：5 个符号链接竞态/负向用例因权限不可得而显式 SKIP（`raw_os_error=1314`）；**竞态用例对逐项与组合 mutation 均不敏感**（其零逃逸由 cap-primitives 层与平台约束保证，而非本模块词法层——关闭任一防御层后拒绝只是迁移到另一层）；真实交换次数仅个位数到十位数（`mklink /J` 为进程启动，每次约 50–200 ms） | 待重新验证 |
| AUD4-F07 | Runtime 仍有 Epoch 时间戳哨兵 | P1 | `IMPLEMENTED` | `crates/abe-conformance/src/events.rs:192`；`crates/abe-conformance/src/collector.rs:91`（`clock_source: Some("system")`） | 待重新验证 |
| AUD4-F08 | Evidence 签名与身份验证仍需证明真实 verifier 链路 | P1 | `IMPLEMENTED` | `crates/abe-evidence/src/verification.rs`；`crates/abe-api/tests/integration.rs` | 待重新验证 |
| AUD4-F09 | 真实 Runtime 采集和端到端证据链仍需独立验收 | P1 | `OPEN` | 无 — 依赖真实 Runtime | 外部能力阻塞 |

### 4.5 AUD-005 体系（`AUD5-Fxx`）

来源：`docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md` §5

| 条目 | 标题 | 优先级 | 状态 | 证据锚点 | 归属 |
| --- | --- | --- | --- | --- | --- |
| AUD5-F01 | main 未启用分支保护和 Required Status Checks | P0 | `OPEN` | 无 — 属 GitHub 仓库设置，代码侧无锚点 | 外部能力阻塞 |
| AUD5-F02 | Mutation Testing 深度门禁在 main 失败 | P0 | `VERIFIED` | `scripts/mutation_gate.py`（门禁逻辑/JSON 解析/失败关闭；`:252-266` 豁免条目强制 `owner`/`justification`/`expiry` 且过期即失败；`:322-324` 分数低于阈值即失败）；`.github/workflows/ci.yml:627-657`（mutation-testing 作业：`mkdir -p target/cargo-mutants`、`cargo mutants --output target/cargo-mutants`、`--min-score 80`、`if: always()` 上传）。**独立复核**：`docs/reviews/ABE-AUD-005-F02-F09-INDEPENDENT-REVIEW_R1.0.md`（sha256 `bad5708c…a0c01`，复核卡 `t_e5cd9e3d`，复核对象 `823ba42`）——真实 cargo-mutants 27.1.0 在 `crates/abe-core/src/capability_scope.rs` 跑完 34 mutants（33 caught / 1 unviable / 0 missed，exit 0），门禁判定 97.1% (33/34) at min 80 → rc=0，min 100 → rc=1，缺报告 → rc=1；26/26 对抗用例 rc=1；`test_mutation_gate.py` 27/27；`unittest discover -s scripts/tests` 42 项 OK；CI 佐证 run `49845277781`（head `e3bb579`，为当前 HEAD 祖先）中 `Mutation Testing (Deep)` 与 `Gate Self-Tests` 成功。该 run 唯一失败作业为 `Format / Lint / Build / Test`（Alloy ETXTBSY 偶发，根因由 `b732ba7` 修复），与 F02 无关 | 已闭环；**独立复核 PASS，绑定 `823ba42`**。P3（`success` 旗未消费、证据包不含 JAR 摘要）属另议硬化，不在本条判据内 |
| AUD5-F03 | Storage 读路径绕过传入的 capability Dir 句柄 | P1 | `VERIFIED` | `014a4a2`/`6ab501c` 已改为 `open_file_no_follow(dir: &Dir, ...)` 通过 `Dir::open_with` + `FollowSymlinks::No` 打开，旧 `project_path`/绝对路径 `std::fs::File::open(&full_path)` 已移除（`crates/abe-storage/src/confined.rs:378-391`）；`read_to_string`/`read` 均走该路径（`:336`/`:349`）；写/删/改名同样句柄相对（`:403`/`:501`/`:513`）。**独立复核**：`docs/reviews/ABE-REV-012-F03-INDEPENDENT-REVIEW_R1.0.md`（复核卡 `t_b15fc085`，复核对象 `6ab501c` / tree `ec7420eb…c3d674`）——Linux 范围 **PASS**：`cargo fmt` 0、`cargo clippy --workspace -D warnings` 0 warning、`cargo test --workspace --locked` 853 passed / 0 failed（含复核方 15 项独立对抗测试）、`cargo test -p abe-storage -p abe-conformance` 17 目标全 ok、`unittest discover -s scripts/tests` 42 项 OK；旧绝对路径打开与忽略 `_dir` 的签名确认移除。**Windows 已执行（2026-12-19，R1.19）**：junction 负向测试在 Windows 11 上通过，全量 800/0；mutant（跳过词法拒绝 + follow=Yes）下失败，故断言对防御失效敏感。**范围限制收窄**：Windows 已覆盖 junction/外指向 reparse 的读拒绝，但「其他 reparse（symlink/one-way/reparse point 变体）」与写/删/改名侧的 Windows 负向仍未逐项执行；复核 `t_a49f6f2b`（只读，d257224）判定 **VERIFIED WITH NARROWED SCOPE**：Linux 侧修复独立重验（846/0、clippy/fmt/门 全绿、无残留绝对路径打开），`t_b15fc085` 的 15 项对抗测试范围仍成立；Windows 负向与平台无关的 VERIFIED 仍需 Windows runner（实现侧证据，未在 Linux 复核）。收窄范围（`/D` one-way、cloud placeholder/其他 reparse 标签、ACL/权限模式、并发 junction 替换）已接受为本行范围。P3 两条非阻塞：QA-001 注释关于 `FILE_FLAG_OPEN_REPARSE_POINT` 的表述与实现相反（`confined.rs:366-368`）；QA-002 内部 `.` 分量因 `Path::components()` 归一化实际被接受（自 #34 起既有） | 已闭环 |
| AUD5-F04 | Conformance 强制证据匹配依赖证据信封自述 trust_level | P1 | `IMPLEMENTED` | `crates/abe-evidence/src/binding.rs:240`（消费端写入 `effective_trust_level`）；`:546`（`consumer_verified_effective_trust_is_required` 负向用例） | 待重新验证 |
| AUD5-F05 | ToolCall Collector 未校验 execution_id 与请求归属 | P1 | `IMPLEMENTED` | `crates/abe-conformance/src/collector.rs:42`（复合键 `(execution_id, tool_call_id)`）；`crates/abe-conformance/tests/negative_trajectories.rs` | 待重新验证 |
| AUD5-F06 | SBOM License Gate 在缺失输入时返回 PASS | P1 | `IMPLEMENTED` | `scripts/check_sbom_licenses.py:113`（缺 SBOM 即失败，非 skip） | 待重新验证 |
| AUD5-F07 | Runtime 时间戳和 clock_source 仍不可信 | P1 | `IMPLEMENTED` | `crates/abe-conformance/src/events.rs:192`；`crates/abe-conformance/src/collector.rs:91` | 待重新验证 |
| AUD5-F08 | ADR lifecycle checker 接受任意中文状态文本 | P1 | `IMPLEMENTED` | `scripts/check_adr_consistency.py:78`（`parse_lifecycle_status` 白名单）；`:181`（非法状态报错） | 待重新验证 |
| AUD5-F09 | TLA+ / Alloy 工具 JAR 下载缺少摘要校验 | P1 | `VERIFIED` | `tools/alloy/tool.lock.json:10-13` 与 `tools/tla/tool.lock.json:12-15`（`artifact.checksum.algorithm = sha256`；Alloy `6b8c1cb5bc93bedf…78d`、TLA `936a262061c91469…e88`；source 记录官方 release URL/校验日期，TLA 保留 legacy SHA-1 供溯源）；`.github/workflows/ci.yml:310-321`（TLC 钉值 + `sha256sum -c`）与 `:371-382`（Alloy 同）——钉值与校验均在 `ABE_*_JAR` 导出/执行之前；`scripts/tests/test_formal_tool_digests.py:35`（CI 钉值/先于执行）、`:89`（篡改/缺摘要负向）；`scripts/tests/test_install_tool.py`（18 项：null/空摘要 rc=3 且 artifacts 为空、错误 sha256/sha1 rc=4、malformed JSON/md5/缺 name rc=5、真实 Alloy 锁端到端 rc=0、预存 JAR 在校验失败时被移出 artifacts/ 并隔离到临时目录）。CI 路径以 ci.yml 钉值为准，本地安装路径以锁 checksum 为准；两者均为 SHA-256，install-tool.sh 空摘要/摘要不符/不支持算法分支均移除 `.part`，并将预存目标移出 `artifacts/` 到临时隔离目录（`tools/scripts/install-tool.sh:90-101` 隔离函数、`:128-133`/`:136-148`/`:150-157` 三个失败分支）。**独立复核**：`docs/reviews/ABE-AUD-005-F09-INDEPENDENT-REVIEW-R2_R1.0.md`（sha256 `e1d86b69…0f640315e6f7`，复核卡 `t_cd3e0a01`，复核对象 `d60b6a9`）——**PASS**（0 P0/P1/P2，P3 2 条非阻塞）：18 项 installer 测试（1 跳过为官方下载 E2E，curl TLS 35）、60 项 unittest（1 跳过）、3/3 formal 钉值测试、6/6 toolpin、formal 合计 89 passed / 0 failed、`27/27` 门禁单测；真实 JAR 矩阵 A1–A14（含预存 JAR 隔离与清敏性测试：移除隔离调用即触发失败）；`d60b6a9` 与 `2190c0d` tree 相同（`b5f9d81e…f94`），本条证据随当前 HEAD 继续有效 | 已闭环；**独立复核 PASS，绑定 `d60b6a9`**。P3 两条非阻塞：安装器退出 5 说明过宽（manifest 缺失/不可解析/缺 `artifact.name` 早于下载且不清预存目标，仅不支持算法分支清理；行为属既接受的范围边界）；R1.15 条目留有「13 项/提交 `086d6fc`」的旧计数（应为 18 项/HEAD `d60b6a9`），以 §8 本轮更正 |
| AUD5-F10 | ABE-ENG-001 R1.1 规范状态在主线不可复核 | P1 | `IMPLEMENTED` | `docs/architecture/ABE-ENG-001-R1.1-revision-register.md`（登记完成；§2 强制口径「R1.0 PDF 不改写，只登记」、§8.5「不宣告 R1.1 发布」）；`README.md:322` 与 `docs/adr/README.md:109` 已登记并注明「R1.1 正文未修订、当前主线规范仍为 R1.0」；ADR-012 §2.1 授权窗口口径与之一致。可复核：`sha256sum docs/specifications/ABE-ENG-001_*.pdf` = `f35b7869…8dae` | 待重新验证 |
| AUD5-F11 | 真实 Runtime Integration 仍未完成 | P1 | `OPEN` | `integrations/` 仅有契约与样例 | 外部能力阻塞 |
| AUD5-F12 | Frontend Dependency Audit 排除了开发 / 构建依赖 | P2 | `IMPLEMENTED` | 审计范围已覆盖 devDependencies：`.github/workflows/frontend.yml:73` 为 `npm audit --json`（**无** `--omit=dev`；该参数已在 `002c159` 移除）；例外机制 `scripts/check_frontend_audit_exceptions.py` + `config/frontend-audit-exceptions.json`（含 devDependencies 条目，均带 owner / rationale / expiry） | 待重新验证 |

### 4.6 证据策略缺口（`GAP-EV-0x`）

来源：`docs/architecture/evidence-policy.md` §7

| 条目 | 标题 | 状态 | 证据锚点 | 归属 |
| --- | --- | --- | --- | --- |
| GAP-EV-01 | `integrity_digest` 未重算 | `IMPLEMENTED` | `crates/abe-conformance/src/report.rs:266`（`check_with_payloads`）；`:251`（默认路径不重算的说明注释） | 待重新验证 |
| GAP-EV-02 | 信任等级取自信封自述字段 | `IMPLEMENTED` | `crates/abe-evidence/src/trust.rs:120`（`effective_trust_at`）；`crates/abe-evidence/src/verification.rs:185` | 待重新验证 |
| GAP-EV-03 | 未解析 `behavior_element_refs` 到 IR | `IMPLEMENTED` | `crates/abe-conformance/src/element_ref.rs:62`（`ElementRefResolver`）；`crates/abe-conformance/src/report.rs:927`（接入点） | 待重新验证 |
| GAP-EV-04 | `INCONCLUSIVE` 无产生路径 | `IMPLEMENTED` | `crates/abe-conformance/src/report.rs:87`、`:985` | 待重新验证 |
| GAP-EV-05 | `TrustPolicy` 未在导入路径调用 | `IMPLEMENTED` | `crates/abe-evidence/src/binding.rs:240`（导入路径写入有效信任等级）；`:546`（负向用例） | 待重新验证 |

---

## 5. 状态分布（按 AUD-005 主口径）

| 归属 | 条目数（AUD-005 体系） | 说明 |
| --- | --- | --- |
| 已闭环 | 3 | 已 `VERIFIED`：F02 / F09（独立复核，绑定 `823ba42` / `d60b6a9`）/ F03（复核 `t_a49f6f2b`，收窄范围） |
| 待重新验证 | 7 | 代码已实现且本仓内可自证，但缺独立复核：F04 / F05 / F06 / F07 / F08 / F10 / F12 |
| 待整改 | 0 | 无（F03 代码缺口已修复并转卡；F10 已通过登记/引用对齐闭环） |
| 外部能力阻塞 | 2 | 需 GitHub 仓库设置或真实 Runtime（F01 / F11） |

合计 12 条，与 AUD-005 §5「发现清单」的条目数一致。

**全表当前口径（R1.26）**：全表 **62** 条 = 57 条 finding（ABE-0xx 12 + ABE-AUD-002-Fxx 10 + AUD3-Fxx 14 +
AUD4-Fxx 9 + AUD5-Fxx 12）+ 5 条 GAP-EV；归属分布 **已闭环 5 / 待重新验证 51 / 待整改 0 / 外部能力阻塞 6**。
（R1.23：ABE-008 经独立复核 `ABE-REV-017`（复核方未参与实现，被复核提交 `63a3426`）升 `VERIFIED`/`已闭环`，
故「待重新验证」52 → 51、「已闭环」4 → 5，合计仍 62；本表 §4.1 之外的行状态未变。）
（**R1.22 偏离起讫已定位**：偏离始于 `6b56b93`——该轮把 AUD3-F14 的归属写成词表外的「待独立复核」，
该词既不在 §2.1 词表内，也不在门禁的已知词表内，故从该轮起计数与实际行脱节（实 2 / 52 / 1 / 6，
写 2 / 52 / 2 / 6）；`4abbceb` 把归属修回词表内词后未同步重算；写下「已闭环 4 / 待重新验证 50 /
待整改 2 / 外部能力阻塞 6」的是 `1788c00`（AUD3-F14 升 `VERIFIED` 那一轮：把 1 条从「待重新验证」
移到「已闭环」是对的，但把先前那处「待整改」多计一并沿用，故实为 4 / 51 / 1 / 6）。R1.20 自己的口径
（2 / 52 / 2 / 6）与实际行一致。R1.22 由新增的门禁规则 7 检出并随 ABE-008 关闭后更正为 4 / 52 / 0 / 6，
R1.23 该行升 `已闭环` 后为上面的 5 / 51 / 0 / 6；历史原值保留在 §8 变更记录中作为历史，不回改。）
（R1.17 / R1.19 两轮登记所用的「50 条」口径把 §4.1 的 12 条 AUD-001 体系整体排除在计数之外，
该口径已由本轮更正；两轮的原值保留在下方带日期的补充段落中作为历史，不回改。）

> AUD-005 整体结论仍为 **NOT READY**（12 条：F01/F11 外部能力阻塞；F04 / F05 / F06 / F07 / F08 / F10 / F12 待重新验证；F02 / F03 / F09 已 `VERIFIED`，F03 为收窄范围（读侧），见 AUD-005 表）。
> 下一步验收：F01 由 GitHub/CI 侧真实实测（非仅代码）验收；F11（真实 Runtime Integration）仍需真实 Runtime 环境。Windows 全量已由 AUD3-F11 / AUD4-F05 执行（800/0），但升档需独立复核；F03 已按收窄范围（读侧）升 `VERIFIED`/已闭环，Windows 写/删/改名与其他 reparse 负向仍未覆盖（`t_46d882fe` / `t_7186ff40`），不得据此宣称全路径通过。
>
> 2026-12-19 补充（R1.17）：按 §2.1「已闭环 = 已达到 `VERIFIED`」逐条校正归属——
> 29 条 `IMPLEMENTED` + `已闭环` 的条目改为 `待重新验证`（AUD-002-F01/F02/F04/F05/F10、
> AUD3-F01/F02/F03/F04/F05/F06/F07/F10、AUD4-F01/F02/F07/F08、AUD5-F04/F05/F06/F07/F08/F10/F12、
> GAP-EV-01..05），因无独立复核证据不得标 `已闭环`；本轮仅归属调整，状态列与证据锚点未变。
> AUD-005 因此 已闭环 9→2、待重新验证 1→8，合计仍 12；全表 50 条中 已闭环 2 / 待重新验证 40 /
> 待整改 1 / 外部能力阻塞 7。
>
> 2026-12-18 补充：`014a4a2` 已修复 AUD5-F03 的代码缺口（句柄级 no-follow 打开），
> 该条目改为 `IMPLEMENTED`/`待重新验证`，由复核卡 `t_b15fc085` 执行；F02/F09 复核卡为 `t_e5cd9e3d`；
> Windows 回归卡 `t_67eb07f2` 的执行约束已消除（2026-12-19 确认 Windows 11 + cargo 1.98.1 可用），已补 junction 负向并全量绿；但卡内「独立复核」与写/删/改名侧 Windows 负向仍待完成。AUD5-F10 已闭环（R1.4：登记与引用对齐，
> R1.1 正文并入为 §9/T1 独立待办）。AUD-005 整体结论不变。
> 2026-12-18 补充：F09 整改提交 `086d6fc`（两锁 SHA-256、install-tool.sh 失败关闭、13 项回归测试、
> 登记锚点校正）已提交至分支 `abe/t_550353cc`，待独立复核；F02 已由 `t_e5cd9e3d` 复核 PASS（P3 另议）。
>
> 2026-12-19 补充（R1.16）：复核产物入库 `docs/reviews/`（F02/F09 首轮 sha256 `bad5708c…a0c01`、
> F09 R2 sha256 `e1d86b69…0f640315e6f7`、F03 交接归档 sha256 `202f7f39…a2f513`），使 §2
> 「复核报告路径 + 被复核 commit sha」在仓内可复核；据此 F02/F09 升 `VERIFIED`/已闭环，F03 维持
> `IMPLEMENTED` 并写实 Linux PASS / Windows 未执行的边界。§5 重算：已闭环 9 / 待重新验证 1 /
> 待整改 0 / 外部阻塞 2 = 12。

---

## 6. 仓库外编号登记（无法复核）

以下编号被历史整改卡引用，但在**仓库任何文档中均无定义**（已用 `grep -rn` 全仓确认）。
其来源为一份**不在本仓**的审计文档，因此无法核对原始措辞、优先级与判据。

| 编号 | 可观察到的对应实现 | 证据边界 |
| --- | --- | --- |
| ABE-014 | 原子写纪律（同目录临时文件 → 写满 + `sync_all` → `rename` → 目录 `fsync`；失败清理临时文件；目标只呈旧或新内容、无中间态） | P1 | `IMPLEMENTED` | `crates/abe-storage/tests/integration.rs:355`（内容整体替换 + 成功不留临时文件）、`:380`（失败保留旧目标 + 无临时文件）、`crates/abe-storage/src/file_store.rs:89`（`atomic_write` 编排）、`crates/abe-storage/src/confined.rs:403`（句柄相对原子写）；原审计文件未入仓，标题/判据以代码 + 测试 + `CHANGELOG.md:123` 确认为准（P1 按数据完整性重建） | 待重新验证 |
| ABE-017 | `docs/architecture/evidence-policy.md` §7 的 `GAP-EV-01..05` 登记 | 同上；本仓侧对应的是 GAP 登记表而非 ABE-017 |
| ABE-018 | `.github/workflows/ci.yml` 与 `frontend.yml` 的历史 45 处 `uses:`（ci.yml 42 + frontend.yml 3）在 `main@ba79931` 时有 2 处浮动 tag；现状 `main@b2b336e` 经 `9a8314e` 后，当前 45 处 `uses:`（ci.yml 42 + frontend.yml 3）均固定到 40 位 commit SHA，两个 workflow 均设顶层及逐 job `permissions: contents: read` | 同上；本仓侧可复核当前配置与 `main@9a8314e` 修复；原始 ABE-018 来源文档仍不在本仓。**非阻断观察**：`scripts/check_workflow_yaml.py` 只校验 YAML 结构与必需作业，既不强制 SHA 固定，也不校验 permissions，且无负向用例（见独立复核 caveat），故本项的复核依赖人工/外部断言，回归防线缺失；2026-12-17 独立复核（subagent `deleg_12cd0ee1`）以 45/45 SHA 固定、13+1 job 权限、`9a8314e` 为 HEAD 祖先、仓库门禁双 PASS 复核为 VERIFIED，未执行 CI |
| ABE-020 | 无 —— 发布 Provenance / Artifact Manifest 未见对应实现 | 无法确认原始范围；本仓亦无对应物 |

**处理原则**：登记为「来源不在本仓，无法复核」。**不得**因为本仓有形似实现就声称该编号已闭环；
也不得把这些编号写进任何验收判据（判据必须指向可复核的仓库内锚点）。

---

## 7. 维护规则

1. **状态升级必须有证据锚点变化**。把 `IMPLEMENTED` 改成 `VERIFIED` 时，「证据锚点」列必须同时改为指向复核产物的位置与被复核的 commit sha。
2. **不删行**。条目状态可以变，条目本身永久保留——审计链需要能追溯「曾经存在过什么」。
3. **编号必须带来源锚点**。新增或引用条目时写 `<来源文档> §<章节>` + 条目号，禁止裸编号。
4. **新审计报告入库时**，先在 §3 增加编号体系行，再在 §4 增加对应小节。
5. **本表与 `docs/architecture/evidence-policy.md` §7 的一致性已有自动门禁**（R1.20 起）：`scripts/check_assurance_register.py` 校验两表的 GAP-EV-01..05 状态一致、§5 分布与 AUD-005 行一致、§5「全表当前口径」的归属分布与全表实际行逐归属一致（规则 7）、以及本表 §7 规则 1/2/6 的归属↔状态一致性，并以 `assurance-register` job 接入 CI（负向用例见 `scripts/tests/test_check_assurance_register.py`）。`scripts/check_doc_consistency.py` 仍**不读**本表与 `evidence-policy.md`（它只检查 README / ADR 索引 / ENG-VIS 规范 / CI workflow），因此**两表的散文与引用块**（表格单元格之外的口径表述）不在该门禁覆盖范围内，须人工核对；新增或改写条目时仍须同步核对另一张表的表格与散文。
6. **归属必须与状态一致**：`已闭环` 仅可用于 `VERIFIED`；`IMPLEMENTED`/`TESTED` 条目的归属一律为 `待重新验证`（或 `外部能力阻塞`）。新增或改写条目时先核对本条，违者视为登记缺陷，须在同轮修正（见 R1.17：29 条 `IMPLEMENTED` + `已闭环` 被逐条校正；见 R1.20：§4.1 的 6 条因 R1.17 清单漏掉该节而漏改，本轮补正）。
7. **全表归属分布必须与实际行逐归属一致**：§5「全表当前口径」写出的归属分布（`已闭环` / `待重新验证` / `待整改` / `外部能力阻塞` …）必须与主表**每一行**的归属列逐归属对上，不能只对总数（规则 6）或只对 AUD-005 子表（规则 4）。R1.22 起由 `scripts/check_assurance_register.py` 规则 7 自动校验——此前该格无任何门禁，`6b56b93` 引入词表外归属词「待独立复核」造成的计数脱节因此存活两轮（`4abbceb` 修回词表内词却未重算，`1788c00` 沿用并写下「4 / 50 / 2 / 6」）。**新增或改写任何一行后，必须重算该分布并同步 §5 与 §8 变更记录**；归属词本身也必须取自 §2.1 词表。

---

## 8. 变更记录

| 版本 | 日期 | 变更 | 依据 |
| --- | --- | --- | --- |
| R1.27 | 2026-12-28 | **Windows reparse 变体与 symlink swap 竞态专项实测（TD-016 / TD-017）**。基线由 `7900220` 前移至 `a808e9ca`（含 `ae4e50f fix(storage): map Windows symlink-root error 681 to ABE-STOR-004`——TD-016 存储根用例直接依赖该行为）。新增 `crates/abe-storage/tests/windows_reparse_boundaries.rs`（blob `3ce7a242b215298673aecd8f5fbdf3cb7c850208`），**生产代码零改动**（`crates/abe-storage/src/confined.rs` 与基线逐字节相同）。原生 Windows 11（25H2 build 26200.10251，`x86_64-pc-windows-msvc`）实跑：10 passed / 0 failed（连续 3 次稳定，SKIP 计数恒为 7）；one-way junction（`IO_REPARSE_TAG_LX_SYMLINK`）变体真实执行并被拒（存储根 → `ABE-STOR-004`，项目内路径分量 → `ABE-STOR-002`）；junction 换入竞态真实执行（200 写 × 多次独立运行，`escaped=false`，含正向对照）；全 `abe-storage` 套件 58 passed / 0 failed（8 块）；`cargo clippy -p abe-storage --all-targets --locked -- -D warnings` exit 0、`cargo fmt --all --check` 干净。**本轮修正一处真实缺陷**：新增测试文件原本只在 Linux 上**编译失败**（`error[E0425]: cannot find function fixture_root in this scope` —— 共享的 `TempRoot` 调用了仅 Windows 存在的 `fixture_root()`），会使 Ubuntu CI job 变红；已加 crate 级 `#![cfg(windows)]` 门禁，Linux 上编译通过并报 0 测试，Linux clippy exit 0、Linux 全 `abe-storage` 套件 60 passed / 0 failed（证据 `ABE-TD-016-017-linux-build-gate.out`）。**AC-3 已达成（逐项 mutation）**：给「目录 no-follow（根路径）」「文件 no-follow」「reparse 属性检查」「词法遍历层」各设独立开关后测得——关闭**根路径** no-follow（`ABE_MUTATE_FOLLOW_SYMLINKS`）或组合关闭四层，存储根用例**必须失败**（exit 101，报 `Unsupported reparse point type` 无 ABE 码）；属性检查与词法层在根场景为冗余纵深防御（单独关闭不致失败）。达成方式是把存储根断言从「接受任一 ABE 码」改为**要求特定 `ABE-STOR-004` 且禁止退化为 `ABE-STOR-002/003`**。**本轮修正两处早前错误结论**：①「exit 101 已达成」当时不可复现，根因是 mutation 脚本 `replace(a,m,1)` 只替换了文件中**第一个** `options.follow(FollowSymlinks::No)`（文件路径在前、**存储根路径在后**），根路径根本没被变异；②误以为 AC-3 不可达成——实为断言过宽 + 变异落点错误。**另更正一处基线声明**：本工作包已 rebase 到上游 `c759d257`（GitHub `main`，含 `ABE-AUD-006`），rebase 无冲突且 blob 不变（rebase 后哈希校验 0 不一致）；rebase 后发现 `scripts/check_adr_consistency.py` 在**上游基线本身**即以完全相同的 3 条错误失败（`docs/adr/ABE-ADR-015-*.md` §5 三行「提交哈希」列为占位符 `—`，ADR-015 由上游 `c5b4afb` 引入），**属上游既有缺陷而非本工作包回归**，本工作包未触碰任何 ADR 文件，刻意不在本范围内修复，另按 ABE-TD-024 类单独跟踪。**状态与优先级未变**（AUD3-F12 / AUD4-F06 维持 `IMPLEMENTED` / 待重新验证，按 §7 规则 1/6 不得自行升级）；**§5 分布不变**（5 / 51 / 0 / 6）。**已登记缺口**：目录/文件符号链接变体与 5 个符号链接竞态用例因 `SeCreateSymbolicLinkPrivilege` 不可得而**显式 SKIP**（`raw_os_error=1314`，非通过）；自定义 reparse tag / cloud placeholder / volume mount point 未覆盖（workspace `unsafe_code = "forbid"`）；路径分量用例与竞态用例断言安全属性，对 mutation **不敏感**；竞态真实交换次数仅个位数到十位数。**G4 Storage Safety 不得裁定** | 实测：`cargo test -p abe-storage --test windows_reparse_boundaries -- --nocapture` exit 0（10 passed / 0 failed，连续 3 次）；`cargo test -p abe-storage --locked --no-fail-fast` exit 0（58 passed / 0 failed，8 块）；**Linux** `cargo test -p abe-storage --test windows_reparse_boundaries --no-run --locked` exit 0（0 测试，crate 级 `#![cfg(windows)]` 门禁）；`ABE_MUTATE_FOLLOW_SYMLINKS=1` 同命令 exit 101（9 passed / 1 FAILED）；四层组合同命令 exit 101；`cargo clippy -p abe-storage --all-targets --locked -- -D warnings` exit 0（Windows 与 Linux 双侧）；`cargo fmt --all --check` exit 0；`git diff --exit-code crates/abe-storage/src/confined.rs` 通过；`scripts/check_assurance_register.py` PASS（62 rows）、`scripts/check_doc_consistency.py` PASS、`scripts/check_adr_consistency.py` **FAIL（exit 1）——上游既有缺陷，非本工作包回归**（同一门禁在基线 `c759d257` 上以**完全相同的 3 条错误**失败：三行 `docs/adr/ABE-ADR-015-provenance-asserted-vs-verified.md` §5（`ChainLink.verified` / `ChainLink.source_kind` / `ChainVerdict::Verified`）的「提交哈希」列为占位符 `—`，而门禁要求 `Implemented` 行携带真实 commit；ADR-015 由上游 `c5b4afb` 引入；本工作包 `git diff c759d257..HEAD -- docs/adr/` 为空，未触碰任何 ADR 文件，故**不在 TD-016/TD-017 范围内刻意修复**，另按 ABE-TD-024 类（main 上治理门禁红）单独跟踪）；证据 `docs/assurance/remediation/evidence/storage-safety/`（`reparse-matrix.md`、`symlink-swap-runs.md`、`windows-env-fingerprint.md`、`manifest.json`、10 份 `.out`，sha256 已登记，Windows 与 Linux 双侧独立核验 0 不一致）；依据：§7 规则 1/2/6/7、`docs/assurance/remediation/ABE-REMEDIATION-TRACKER-R1.md` §3.4 TD-016/TD-017 行 |
| R1.0 | 2026-12-17 | 建立登记表：状态词表、5 套编号对照、57 条 finding 主登记、仓库外编号登记 | `main@b732ba7`；本机实测 build/test/fmt/clippy |
| R1.1 | 2026-12-17 | 校正 6 处与实测不符的登记：ABE-018 行（浮动 tag 缺口已由 `9a8314e` 修复）、AUD5-F03（Storage 读路径仍走环境绝对路径 → 改回 `OPEN`）、AUD5-F12（`npm audit` 已覆盖 devDependencies → `IMPLEMENTED`/已闭环）、ABE-AUD-002-F08 / AUD3-F12 / AUD4-F06 的读路径证据锚点、§5 状态分布计数、§7 维护规则 5（两表一致性无自动门禁） | 校正提交 `755955c`（基线 `b732ba7`，前序提交 `894779a`）；实测 45 uses / 0 浮动、confined.rs:371/:406 源码核对、`git log -S'--omit=dev'`、`check_doc_consistency.py` 源码核对 |
| R1.2 | 2026-12-17 | 在 ABE-018 行加注非阻断观察：`check_workflow_yaml.py` 无 SHA 固定 / permissions 规则与负向用例，回归防线缺失；记录独立复核 `deleg_12cd0ee1` 的 VERIFIED 证据（45/45、13+1 job、`9a8314e` 为祖先、未执行 CI） | `main@d06e7e2`；`scripts/check_workflow_yaml.py:37-81` 源码核对；45 uses / 0 未固定 复测 |
| R1.3 | 2026-12-18 | 登记 `ABE-REV-012-REVIEW-REMEDIATION`（`014a4a2`，merge `6ab501c`）的整改：AUD5-F03 由 `OPEN`/`待整改` 改为 `IMPLEMENTED`/`待重新验证`（代码已改为 `Dir::open_with` + `FollowSymlinks::No`，旧绝对路径已移除）；AUD3-F12 / AUD4-F06 更新竞态用例与根因锚点（`:698`/`:799`），并注明根因已由 `014a4a2` 修复；§5 状态分布更新为 已闭环 6 / 待重新验证 3 / 待整改 1 / 外部阻塞 2；补充 AUD-005 结论说明 | `014a4a2` / `6ab501c`；`crates/abe-storage/src/confined.rs:336-391,698-851`；独立 QA 报告 `ABE-REV-012-QA-REPORT.md`（PASS，P3 仅） |
| R1.4 | 2026-12-18 | 校正 AUD5-F10：`OPEN`/`待整改` 改为 `IMPLEMENTED`/`已闭环`，锚点改为 `ABE-ENG-001-R1.1-revision-register.md` §2/§8.5 与 `README.md:322`、`docs/adr/README.md:109`，并注明 R1.1 正文未修订、R1.0 为现行基线；§5 状态分布更新为 已闭环 6 / 待重新验证 2 / 待整改 2 / 外部阻塞 2 | `6ab501c`..`f3ac20a`；`ABE-ENG-001-R1.1-revision-register.md` §2/§8.5；`sha256sum docs/specifications/ABE-ENG-001_*.pdf` |
| R1.5 | 2026-12-18 | 收尾 R1.4：更新 AUD-005 结论说明（F10 已闭环、F03 待独立复核，并补 F02/F09 门禁复核缺口）；同步 `evidence-policy.md` 陈述；更新基线/最近校正至 `f3ac20a` | `f3ac20a`；`evidence-policy.md:214-215` |
| R1.6 | 2026-12-18 | 登记独立复核卡：`t_b15fc085`（F03 re-validation，qa-reviewer，running）、`t_e5cd9e3d`（F02/F09 re-validation，qa-reviewer，running）、`t_67eb07f2`（Windows Storage 全量/负向，software-engineer，blocked 需 Windows 执行）；更新结论说明为「F03/F02/F09 待复核卡执行」 | `df59c59`；`/home/bryan/.hermes/kanban/boards/abe/kanban.db` |
| R1.7 | 2026-12-18 | 收尾 R1.6：更新结论说明（F03/F02/F09 待复核卡、Windows 卡 BLOCKED）并登记 R1.7 | `df59c59`；`t_b15fc085` / `t_e5cd9e3d` / `t_67eb07f2` |
| R1.8 | 2026-12-18 | 基线/版本对齐到本次登记提交 `25158a9` | `25158a9` |
| R1.9 | 2026-12-18 | 基线/版本对齐到本次提交 `90e51d6` | `90e51d6` |
| R1.10 | 2026-12-18 | 基线/版本对齐到本次提交 `e784555` | `e784555` |
| R1.11 | 2026-12-18 | 基线/版本对齐到本次提交 `e064474` | `e064474` |
| R1.12 | 2026-12-18 | 基线/版本对齐到本次提交 `bba6613` | `bba6613` |
| R1.13 | 2026-12-18 | 校正 §5 状态分布：F10 已闭环、F03 已修复待复核（转卡 `t_b15fc085`），计数改为 已闭环 7 / 待重新验证 2 / 待整改 1 / 外部阻塞 2；登记 R1.13 | `bba6613`；`t_b15fc085` |
| R1.14 | 2026-12-18 | 收敛 §5 计数：F03 计入待重新验证（3），待整改 0；登记 R1.14 | `b56d34d`；`t_b15fc085` |
| R1.15 | 2026-12-18 | 整改 AUD5-F09（QA-001/002/003/004）：Alloy 锁 `value` 填入官方 v6.2.0 下载的 SHA-256 `6b8c1cb5…78d`（source 记录官方 release URL 与 2026-12-18 校验）；TLA 锁 `algorithm` 由 `sha1` 改为 `sha256`、`value` 改为 `936a2620…88`（source 保留 legacy SHA-1 溯源）；`install-tool.sh` 空摘要分支删除 `mv`、移除未验证 `.part` 并 exit 3（`artifacts` 保持为空），malformed JSON 统一返回文档化的 exit 5；新增 `scripts/tests/test_install_tool.py`（13 项）；校正 `:175`/`:182` 锚点并登记 R1.15 | 整改提交 `086d6fc`；`tools/alloy/tool.lock.json`、`tools/tla/tool.lock.json`、`tools/scripts/install-tool.sh`、`scripts/tests/test_install_tool.py`、本表 |
| R1.20 | 2026-12-20 | 修复 R1.17 / R1.19 遗漏 §4.1 导致的登记缺陷：(1) §4.1 的 ABE-001 / ABE-002 / ABE-005 / ABE-006 / ABE-010 / ABE-012 六行状态为 `IMPLEMENTED` 却标 `已闭环`，违反 §7 规则 6（`已闭环` 仅可用于 `VERIFIED`），且 `docs/reviews/` 无对应独立复核产物；本轮一律改为 `待重新验证`（自 `ba79931` R1.0 建表起即为此状态，从未被独立复核过）。(2) §5 新增「全表当前口径」：全表 **62** 条 = 57 条 finding（ABE-0xx 12 + ABE-AUD-002-Fxx 10 + AUD3-Fxx 14 + AUD4-Fxx 9 + AUD5-Fxx 12）+ 5 条 GAP-EV，归属分布 已闭环 2 / 待重新验证 52 / 待整改 2 / 外部能力阻塞 6；R1.17 / R1.19 所用的「全表 50 条」= 62 − 12，即把 §4.1 整节排除在计数之外，与缺陷 (1) 同源，两轮原值作为历史保留在带日期的补充段落中不回改。(3) 新增 `scripts/check_assurance_register.py` 门禁 + `scripts/tests/test_check_assurance_register.py`（16 项负向用例），把 §7 规则 1/2/6 与「§4.6 ↔ `evidence-policy.md` §7 两表一致」「§5 分布 ↔ AUD-005 行」变成 CI 可执行检查——此前 `check_doc_consistency.py` 不读本表且从未接入 CI，这正是缺陷存活四个版本的原因。(4) `evidence-policy.md` §7 散文原称「上述五条已闭环」，与登记表 `待重新验证` 矛盾，改为「已实现但待重新验证」；§7 的 ABE-006 引用同步改为实现已核 + `待重新验证` 口径。**状态与优先级未变**（除 §4.1 六行归属外无状态升级；AUD-005 结论仍为 NOT READY） | 实测：门禁在本轮修复前报 10 项问题（§4.1 6 行规则 6 违规 + 两表散文矛盾 1 项 + 全表计数 3 处），修复后 PASS（62 行）；`python3 scripts/tests/test_check_assurance_register.py` 16/16 OK；`python3 -m unittest discover -s scripts/tests` 78 项全绿（18 项本门禁用例）；Linux `cargo test --workspace --locked` 838 passed / 0 failed（与 R1.19 基线相同，文档与脚本改动不触及 Rust 源码）；**本轮连带修正**：`evidence-policy.md` §8 补 1.3 变更记录（此前其 §7 散文被改却无变更记录，与登记表「§7 规则 5」的历史留痕口径不一致）；门禁规则 5b 的扫描范围由「全文」收窄为「§7 散文行」——原范围会把 §8 变更记录里**引用被更正原文**的合法表述误判为缺陷（实测本轮因此误报 1 项，已加 2 项回归用例锁定该行为：§8 引用旧措辞应放行、§7 表格行内的同措辞不构成散文主张）；**§7 规则 5 的表述同步更正**——原文写「两表的一致性目前**没有自动门禁**……依赖人工复核」，本轮加了门禁后该表述已不成立，改为说明门禁覆盖范围（两表表格状态、§5 分布、规则 1/2/6）与**不在覆盖范围内**的部分（两表的散文与引用块），避免规则自身变成新的过期陈述；`.gitignore` 补 `__pycache__/` 与 `*.py[cod]`（本轮门禁脚本运行时产生 Python 字节码缓存，此前未放行会污染 `git status`）；依据：§2.1 归属词表、§7 规则 1/2/5/6、`git show ba79931:docs/architecture/assurance-gaps.md`（证实六行自建表起即为 `IMPLEMENTED`+`已闭环`）、`docs/reviews/` 检索（无对应复核产物） |
| R1.21 | 2026-12-20 | 复核 `ABE-REV-016` 结论后的跟进修复（P2-1 / P2-2，均非 AC 判据但属实缺陷）：(1) **P2-1** `ce985b0` 引入的 Windows-only clippy 错误（`abe-model/src/process.rs::terminate`：`#[cfg(windows)]` 块 `return true` 使尾部不可达 → `unreachable_code`；门控尾部后又暴露 `needless_return`）**已修复**——函数重写为每平台自包含：Unix 分支「进程组 TERM→KILL→wait→true」+ 尾部分支「direct kill/wait→false」，Windows 分支整树杀（/PID /T /F）→ wait → 块值 `true`（无 `return`），无跨块尾部。(2) **P2-2** 既有 junction 测试读"junction 根（目录）"作文件、mutant 下 `ABE-STOR-003` 部分为偶然（目录-as-file）→ 新增 `read_rejects_junction_to_outside_file_through_lexical_walk`，断言**经 junction 的文件**（`junction-file/payload.txt`）被 `ABE-STOR-002` 拒绝且不泄露，并以 ambient 只读作正向对照。(3) 修正登记表头基线至 `4e50264`（原 `2190c0d`/`4eb90fb` 已过期，复核方 P3-4）。**未实施**：Windows clippy 门仍未接入 CI（CI `quality` 仍 ubuntu-only）——接入前须先处理 `abe-formal-alloy` 测试辅助函数的 5 处预存 unused（`argv_contract.rs:8/10/26/33/42`），否则新门会红，属独立范围。**状态/优先级未变**：F03 维持 `IMPLEMENTED`/待重新验证，**不整行升 `VERIFIED`**（Windows 写/删/改名与其他 reparse 负向未覆盖，复核方独立覆盖仅读侧 junction）。本轮未 commit / 未 push / 未合并 | 实测：Linux `cargo clippy --workspace --all-targets -- -D warnings` 0 warning、`cargo test --workspace --locked` 838 passed / 0 failed、`check_assurance_register.py` PASS（62 行）、`unittest discover -s scripts/tests` 78 OK；Windows 原生（D: 工作区 `abe-r120-win2`，cargo 1.98.1）：`cargo clippy --workspace --all-targets --locked -- -D warnings` → `CLIPPY_RC=101` 但 `abe-model` 相关 error 数 = **0**，剩余 5 处 error 全为 `abe-formal-alloy` 预存 unused；`cargo test -p abe-storage -p abe-model` → 29/6/6/7/8/8/12/11/4 passed / 0 failed，含新 junction-文件测试 `... ok`。注：Windows 全量 1 项失败 `baseline_can_be_resolved_from_git_ref` 系验证副本因排除 `.git` 导致 `not a git checkout`，与代码改动无关 | 依据：复核报告 §5 P2-1/P2-2、`crates/abe-model/src/process.rs::terminate`、`crates/abe-storage/src/confined.rs` 测试模块、`cargo clippy`/`cargo test` Windows 原生输出；R1.21 续（2026-12-20）：AUD3-F14 经独立复核 `t_fa292410`（对象 `f84fd69`，修复 `4f0536b`）升 `VERIFIED`/已闭环，QA-001/QA-004-R1 关闭；§5 全表分布 3/51/2/6 → 4/50/2/6（合计 62 不变），AUD-005 子口径 3/7/0/2 = 12 不变；重跑门禁 PASS 62、unittest 18 OK、cargo test 848/0 |
| R1.24 | 2026-12-24 | 接入 Windows clippy 门并清零 Windows-only lint 诊断（R1.21 记为「未实施」的那一项）：(1) **CI 门接入** —— 新增 `windows-clippy` job（`runs-on: windows-latest`，`cargo clippy --workspace --all-targets --locked -- -D warnings`，固定 toolchain 1.98.1 + 已验证可在 Windows 运行的 `Swatinem/rust-cache`），并把 `windows-clippy` 加入 `check_workflow_yaml.py` 的 `--require-job` 清单——否则该 job 被删或改名不会被任何门禁发现。此前 CI 只在 Ubuntu 侧跑 clippy（`quality` job `runs-on: ubuntu-latest`），`cfg(windows)` 代码路径从未被 lint、`cfg(unix)` 排除后残留的 import 也无人察觉，这正是该项能存活两轮的原因。(2) **Windows-only 诊断清零** —— 接入前先跑原生 Windows clippy，**逐个修掉真实报出的诊断**（非预先推测）：①`crates/abe-formal-alloy/tests/argv_contract.rs` 6 处（`AlloyVerifier`、`abe_ir::CanonicalIrPackage`、`abe_model::{FormalVerifier, Property, VerificationLimits, VerificationOutcome}`、`example_ir`、`property`、`scratch_dir`——其中 `CanonicalIrPackage` 是修完前 5 处后才暴露的第 6 处）；②`crates/abe-formal-tla/tests/argv_contract.rs` 2 处（`TlaVerifier`/`TlcOutcome` 与 `abe_model::{FormalVerifier, VerificationLimits, VerificationOutcome}`；`Property` 因非 unix 门禁用例仍在用而保留）；③`crates/abe-storage/src/confined.rs` 1 处 `clippy::unnecessary_unwrap`（`is_ok()` + `unwrap_err()` 改为等价 `match outcome`）。①②按「仅 `cfg(unix)` 用例可达」加 `#[cfg(unix)]`，③为等价改写、行为不变。(3) **范围限制** —— 本轮只接 lint 门：Windows 测试套件仍由既有 `path-safety` job（matrix os: ubuntu + windows）承担；「Windows clippy 干净」仅指诊断数为 0，**不等于** Windows 全量行为已复核。**状态/优先级未变**（无表格行状态变更；AUD-005 整体结论仍为 NOT READY） | 实测：原生 Windows（cargo 1.98.1，工作区 `D:\abe-win-clippy`）`cargo clippy --workspace --all-targets --locked -- -D warnings` → **退出码 0、0 诊断**（修前为 101：第 1 轮报 alloy 1 处、第 2 轮报 tla 2 处、第 3 轮报 storage 1 处，逐轮以真实输出为准）；Linux `cargo clippy --workspace --all-targets --locked -- -D warnings` 0 warning、`cargo test --workspace --locked` 853 passed / 0 failed、`cargo fmt --all --check` 干净；`scripts/check_workflow_yaml.py` PASS（新增 `--require-job windows-clippy`）、`scripts/check_doc_consistency.py` PASS、`scripts/tests/test_check_workflow_yaml.py` 7/7 OK；依据：R1.21 行「未实施」段、`docs/reviews/ABE-REV-016-WIN-STORAGE-INDEPENDENT-REVIEW_R1.0.md` §5 P2-1、`.github/workflows/ci.yml` `windows-clippy` job、上述三个源码文件 |
| R1.25 | 2026-12-26 | 登记独立复核 `ABE-REV-019` 报告并对齐版本号：(1) **独立复核** —— `docs/reviews/ABE-REV-019-INDEPENDENT-REVIEW_R1.0.md` 形成，冻结基线 `52dc1c4c9a858d305782e3eadb6d84a71e14e90b`（2026-12-25 复核快照），对 Issue #111–#116 逐项判定：#111 CONFIRMED；#112（Evidence Trust，P0）、#114（Durable Execution，P0）、#115（Storage TOCTOU，P1）、#116（Release Gates，P1）判 DESIGN GAP，分别由 T1/T2/T3/T4 整改落地但**尚未取得独立复核**，按 §7 规则 1/6 只能写「待重新验证」；#113（真实 Runtime E2E，P0）判 INSUFFICIENT EVIDENCE——真实第三方 Agent Runtime 的端到端证据仍缺失（Codex 适配器因 `codex login status ⇒ Not logged in` 被认证阻塞，登录属用户专属步骤），是本轮唯一未关闭的 P0。整体结论**维持 NOT READY / Engineering Preview**。(2) **无行状态变更** —— 本轮不升任何条目为 `VERIFIED`，§5 全表口径 62 条与归属分布 5 / 51 / 0 / 6 均不变。(3) **版本号对齐** —— 修正 R1.24 遗留的内部不一致：文档首行标题此前仍写 `R1.23`、§5「全表当前口径」标注 `（R1.23）`，而 §8 变更记录最新行已是 `R1.24`；本轮统一为 `R1.25`，并把表头基线从 `4e50264` 更新到 `3b4b1b0`（T1–T4 集成后）。(4) **已知限制显式登记** —— #115 的 Windows 侧负向（junction / reparse point / symlink-swap 竞态）在本机（WSL2 Linux）不可实跑，只能由 `path-safety` job（windows-latest）或维护者实跑取证；SQLite 在 Windows 无 `/proc/self/fd`，句柄相对打开很可能以「已知限制」收口 | 实测：`cargo test --workspace --locked` exit 0（897 passed / 0 failed / 0 ignored，77 个测试二进制，`CARGO_TARGET_DIR=/home/bryan/abe-qa-build/f1`）；`scripts/check_assurance_register.py` PASS（62 行，规则 6 归属↔状态一致，§5 分布与 AUD-005 行一致，全表口径拆分与实际行逐归属一致，§4.6 与 `evidence-policy.md` §7 一致）；`scripts/check_adr_consistency.py` PASS（15 个 ADR 均符合规范；83 条证据引用依赖已登记例外 `scripts/adr-evidence-exceptions.json`，owner=ABE governance，expiry=2027-06-30，到期后必须重新核验或修正）；`scripts/check_doc_consistency.py` PASS；证据归档 `~/.hermes/cache/scratch/abe-rev-008-phase4/`；依据：`docs/reviews/ABE-REV-019-INDEPENDENT-REVIEW_R1.0.md` §2–§3、Issue #111–#116 正文、`main` @ `3b4b1b0` |
| R1.26 | 2026-12-26 | 建立 ABE 保障整改与闭环阶段的**执行基线**（**无行状态变更**）：(1) **新增目录** `docs/assurance/`——`README.md`（目录说明与权威性边界）、`REV-019/findings.md`（把 REV-019 的 #111–#116 判定**结构化**为「Issue → 登记表行（含来源锚点）→ 整改任务」对照）、`REV-019/review-report.md`（**索引而非副本**：权威副本仍在 `docs/reviews/ABE-REV-019-INDEPENDENT-REVIEW_R1.0.md`，移动会打断本表 §8、`docs/reviews/README.md` 清单与路线图 §9.5 三处锚点）、`remediation/ABE-REMEDIATION-PLAN-R1.md`（28 项任务执行基线，含依赖图、G1–G8 可判定退出条件、每任务 9 项字段、证据归档规范、复核独立性规则）、`remediation/ABE-REMEDIATION-TRACKER-R1.md`（唯一实时状态来源）、`remediation/evidence/`（六个工作包证据区 + 归档规范）、`closure/ABE-ASSURANCE-CLOSURE-REPORT.md`（闭环报告骨架，**当前全部判定为 `NOT ASSESSED`**）。(2) **任务状态阶梯与本表词表对齐**——本表 §2 状态词表为 `OPEN`/`IMPLEMENTED`/`TESTED`/`VERIFIED`/`CLOSED`，§2.1 归属词表为 `已闭环`/`待整改`/`待重新验证`/`外部能力阻塞`/`超出本仓范围`；据此**否决**了提议中把 `INDEPENDENTLY_REVIEWED` 置于 `VERIFIED` 之后的独立档位（该档位与 §2「`VERIFIED` = 有独立于实现方的复核证据」语义相反，且会让 §7 规则 6 的 `已闭环` 建立在未经独立复核的行上），改为把「独立复核」并入 `VERIFIED` 的定义；`IN_PROGRESS` 仅作**任务侧**便利态，不得写入本表行。(3) **无行状态变更**——本轮不升任何条目为 `VERIFIED`，§5 全表口径 62 条与分布 **5 / 51 / 0 / 6** **不变**（§7 规则 7 的逐归属一致性仍成立）；本表首行标题、基线与 §5 口径标注由 R1.25 同步为 R1.26。(4) **登记 4 条本轮实测发现**（属执行基线的补充登记，非新审计轮次；均归入既有任务，不新增任务号）：**REM-R1-F01** `cargo fmt --all --check` 在 `crates/abe-conformance/src/test_support.rs:52` 报一处折行差异 → `python3 -m unittest discover -s scripts/tests` 的 `test_repository_current_tree_is_formatted` FAIL → CI job `gate-self-tests`（`.github/workflows/ci.yml:649`）当前为红，归 ABE-TD-024；**REM-R1-F02** REV-019 §2.1 对 T1 的五项描述与代码实测不符（`producer_claims` / `declared_trust_level` / `signing_identity` 全仓 0 命中；`consumer_verified` / `effective_trust_level` 仍在 `crates/abe-evidence/src/envelope.rs:165` 与 `:171` 而非从线格式移除；无 `evidence schema version` 错误串；`scripts/migrate_evidence_schema.py` 不存在且含 `evidence_id` 的 JSON 仅 19 份、0 份带 `schema_version`；`VerificationReceipt`（`verification.rs:333`）无 `key_expires_at`，有效期在 `TrustAnchor.expires_at`（`:210`）；所引 5 条负向用例实存 2 条），归 ABE-TD-006 逐条更正——**本表与路线图 §9.1 重复引用了 REV-019 §2.1 的该表述**，本轮按 §7 规则 2 保留历史不回改；**REM-R1-F03** Windows 原生执行路径经 `/mnt/c/Windows/System32/cmd.exe` 与 `/mnt/d` 可用（与 R1.19 先例一致），故「本机不可实跑」应理解为**复核会话当时的执行条件**，非能力不可得；**REM-R1-F04** 真实 `hermes chat --format stream-json` 调用实测退出码 0、事件含 `tool_use` / `tool_result` / `result` 且 `session_id` 与 `tool_call_id` 落在 `StableId` 字符集内，**#113 的技术阻塞解除**，剩余工作为固化为可重复执行的 E2E 套件 | 实测：`cargo test --workspace --locked` exit 0（897 passed / 0 failed / 0 ignored，`CARGO_TARGET_DIR=/home/bryan/abe-qa-build/plan-r1`）；`scripts/check_assurance_register.py` PASS（62 行）；`scripts/check_adr_consistency.py` PASS；`scripts/check_doc_consistency.py` PASS；`scripts/check_workflow_yaml.py .github/workflows/ci.yml` PASS；`python3 -m unittest discover -s scripts/tests` **1 项 FAIL**（REM-R1-F01）；`hermes chat --format stream-json` exit 0；`codex login status` → `Not logged in`（用户专属步骤，不记为已验证）；依据：`docs/assurance/remediation/ABE-REMEDIATION-PLAN-R1.md` R1.0 §10、本表 §4 与 §7 规则 2/3/7、`docs/reviews/ABE-REV-019-INDEPENDENT-REVIEW_R1.0.md` §1.3 / §2.1 / §2.3 / §9.4、`.github/workflows/ci.yml:649`、`crates/abe-evidence/src/envelope.rs:165` / `:171`、`crates/abe-evidence/src/trust.rs:154-155` / `:176` / `:219`、`crates/abe-evidence/src/verification.rs:202` / `:210` / `:227` / `:333` / `:552` |
| R1.23 | 2026-12-24 | ABE-008 经**独立复核**升 `VERIFIED`/`已闭环`（复核方未参与实现），并同步 §5 全表分布、修正两处登记细节：(1) **独立复核** —— 复核方 `verifier`（未参与 `63a3426` 的实现）对被复核提交 `63a3426`（tree `68c65e0d129e9064e440450b901d3aa1ed064693`）出具 `docs/reviews/ABE-REV-017-ABE-008-PRODUCER-BINDING-INDEPENDENT-REVIEW_R1.0.md`（已登记进 `docs/reviews/README.md` 清单）：**PASS，P0/P1/P2 = 0，P3 = 4**。复核方独立重跑全部门禁（`cargo test --workspace --locked` 853/0、`cargo test -p abe-conformance` 233/0、新文件 5/0、`check_assurance_register.py` PASS 62 rows、`unittest discover` 81 OK、fmt/clippy 干净），并**自做 4 组变异**（M1 collector 停止打标 → 仅端到端用例失败；M2 collector 改写外来 producer → 仅外来 producer 用例失败；M3 runtime 停止打标 → 仅 runtime 打标用例失败；M4' 删判定守卫 → 「未绑定不闭合链」负例 + 4 个既有用例失败）与 **4 类门禁篡改**（T1 分布数字错 / T2 漏归属项 / T3 整段缺失 / T4 改行不同步分布，退出码均为 1；未篡改副本为 0）——断言非空转与门禁 fail-closed 双向坐实。ABE-008 由 `IMPLEMENTED`/`待重新验证` 改 `VERIFIED`/`已闭环`（§7 规则 1 + 规则 6：复核产物路径与被复核 sha 已写入「证据锚点」列）。(2) **分布同步** —— §5「全表当前口径」4 / 52 / 0 / 6 → **5 / 51 / 0 / 6**（合计 62 不变），并把 R1.22 那一轮的偏离起讫（`6b56b93` → `1788c00`）留在 §5 注释与本表中。(3) **P3 修正** —— 按复核 P3-2 把「复合键」锚点由 `collector.rs:42` 更正为 `collector.rs:46`（`:42` 实为 `collector: RuntimeEventCollector,`）；按 P3-3 把日期口径统一为「实施起于 2026-12-23，入库与复核 2026-12-24」。**范围限制随行登记**：本条闭环仅覆盖「本仓内两条 runtime 写路径的 producer 绑定」；Windows 行为未验证、真实第三方 Runtime 采集未验证（仍属 AUD3-F13 / AUD5-F11 外部能力阻塞）；producer 为发起方**自述**，本条证明「来源已被绑定/断言」而非「来源已被独立核验」（P3-4）。**状态/优先级未变**（除 ABE-008 外无状态升级；AUD-005 整体结论仍为 NOT READY） | 实测：`python3 scripts/check_assurance_register.py` PASS（62 rows）；`python3 -m unittest discover -s scripts/tests` 81 OK；Linux `cargo test --workspace --locked` 853 passed / 0 failed；`cargo test -p abe-conformance --locked` 233 passed / 0 failed；`cargo clippy --workspace --all-targets --locked -- -D warnings` 与 `cargo fmt --all --check` 干净；复核方实测记录见 `docs/reviews/ABE-REV-017-ABE-008-PRODUCER-BINDING-INDEPENDENT-REVIEW_R1.0.md` §2 / §3 / §4 / §6；依据：ABE-008 行、§7 规则 1/6、该复核产物、`git show 63a3426` |
| R1.22 | 2026-12-23 | 关闭全表唯一剩余的待整改**代码**缺口 ABE-008（Runtime Adapter Producer 来源绑定），并修正一处登记计数缺陷、补强门禁：(1) **ABE-008 整改** —— `RuntimeEvent.producer` 自 AUD3-F14 引入，但真正写事件的 `ToolCallCollector` 与 `ReferenceRuntime` 一律硬编码 `producer: None`，provenance 链的 `tool_call`(3) / `runtime_event`(4) 节点在生产路径上永远绑不上来源，链只能由测试手工构造的 `RuntimeEvent` 闭合。现两者各持可选 `producer: Option<StableId>`（`collector.rs:51`/`:83`/`:89`、`runtime.rs:173`/`:311`/`:317`），**只对自己发起的事件**打来源标记；**不代他人背书**——外部源 drain 进来的事件保留自带 producer，collector 不得改写；未绑定时保持 `None`（诚实「未断言」态）。端到端闭环由新文件 `crates/abe-conformance/tests/producer_binding.rs` 证明（collector 发出的事件 → `ProvenanceChain::from_execution` → `Verified`，`ConformanceReport.provenance_verdict` 同步 `Verified`），含 3 条负向（未绑定不闭合链 / 外来 producer 不被改写 / 未绑定 runtime 不声称来源）。ABE-008 由 `OPEN`/`待整改` 改 `IMPLEMENTED`/`待重新验证`（§7 规则 6：实现侧自跑，尚无独立复核）。(2) **登记计数缺陷修正** —— §5「全表当前口径」的归属分布原写「已闭环 4 / 待重新验证 50 / 待整改 2 / 外部能力阻塞 6」，与实际行不符（实为 4 / 51 / 1 / 6：全表仅 ABE-008 一行 `待整改`，`待重新验证` 少计 1）；本轮随 ABE-008 关闭后为 **4 / 52 / 0 / 6**（合计 62 不变），历史原值保留在本表 §8 作为历史不回改。**缺陷起讫已定位**：偏离始于 `6b56b93`（把 AUD3-F14 的归属写成词表外的「待独立复核」——该词不在 §2.1 词表内，也不在门禁的已知词表内），`4abbceb` 修回词表内词后未同步重算，写下「4 / 50 / 2 / 6」的是 `1788c00`（AUD3-F14 升 `VERIFIED` 那一轮）——R1.20 自己的口径（2 / 52 / 2 / 6）与实际行一致。(3) **门禁补强** —— `scripts/check_assurance_register.py` 新增规则 7：校验「全表当前口径」的归属分布与实际行**逐归属**一致（此前规则 6 只校验总数、规则 4 只校验 AUD-005 子表，全表分布这一格无任何门禁，正是该缺陷得以存活的原因），并补 3 项负向用例（分布数字错 / 漏归属项 / 整段分布缺失）。**状态/优先级未变**（除 ABE-008 外无状态升级；AUD-005 整体结论仍为 NOT READY） | 实测：`cargo test -p abe-conformance` 233 passed / 0 failed（含新文件 5 项）；变异实测两组均被断言精准打掉且各只打掉对应那一条——① collector 停止打 producer → `producer_bound_collector_closes_the_provenance_chain_from_real_collection` 失败（`left: None / right: Some("rt:adapter")`）；② collector 改写 drain 进来的外来 producer → `drained_events_keep_their_own_producer` 失败（`left: Some("rt:adapter") / right: Some("rt:other")`）；`scripts/check_assurance_register.py` 在修正登记表前报 2 项（`待整改=2` vs 实 1、`待重新验证=50` vs 实 51），修正后 PASS（62 rows）；`python3 scripts/tests/test_check_assurance_register.py` 全绿；`cargo fmt --all --check` 与 `cargo clippy --workspace --all-targets -- -D warnings` 干净；Linux `cargo test --workspace --locked` 853 passed / 0 failed；以上于 2026-12-24 在 `tools/scripts/abe-gate.sh` 独占 target dir 下复跑确认（变异实验后源码按字节还原）；依据：ABE-008 行、`crates/abe-conformance/src/collector.rs`、`crates/abe-conformance/src/runtime.rs`、`crates/abe-conformance/tests/producer_binding.rs`、`scripts/check_assurance_register.py` |
| R1.19 | 2026-12-19 | AC-1 完成：Windows 执行环境就绪（Windows 11 + cargo 1.98.1，经 `cmd.exe` 从 WSL 调用；无需 mingw，Windows 本机原生 toolchain），新增 `read_rejects_junction_pointing_outside_project_root`（`crates/abe-storage/src/confined.rs` 测试模块，`mklink /J` 建 junction，正向对照 2 条：无约束读取可读到根外密文、根外字节不变），Windows 全量 **800 passed / 0 failed**（94 目标）。同时修 3 个此前阻塞 Windows 的预存 Unix 假设：①`/bin/true` 硬编码 → 临时无操作启动器（`.bat`/`.sh`），`abe-formal-alloy/src/runner.rs:375-395`、`abe-formal-tla/src/runner.rs:703-725`；②argv 路径分隔：`command_argv` 经 `Self::normalize_sep` 统一输出 `/`，与 `tools/*/tool.lock.json` 的 `invocation` 令牌一致，`abe-formal-alloy/src/runner.rs:158-190`、`abe-formal-tla/src/runner.rs:200-230`，两套 `argv_contract` 测试与 lib 单测同步改为分隔归一化比较；③`/bin/sh` 测试桩 → 平台化 `shell()`（`abe-model/src/process.rs:283-300`），Windows 并加 `taskkill /T /F` 整树杀（`:268-290`）以免 `cmd`→`ping` 孙进程占管道把 300 ms 超时拖成 30 s。大输出测试改为 40000 行 × 40 字符（~1.6 MiB，超过 1 MiB 上限但秒级完成）。敏感性实测：mutant「跳过 `refuse_symlink_components` + `FollowSymlinks::Yes`」下 junction 测试**失败**（返回 `ABE-STOR-003` 访问拒绝），证明断言确实绑定防御；Linux 回归 838+/0、clippy `-D warnings` 0、fmt 干净。**未升状态**：本执行为实现侧自跑，非独立复核；F03 仍 `IMPLEMENTED`/待重新验证，其他行仅补证据锚点与执行边界，状态/归属未变（R1.17 规则 6 保持） | 实测：Windows 11 `cargo test --workspace --locked` 800 passed / 0 failed（`C:\abe-ac1` 副本，git 对象取自主仓）、`cargo test -p abe-storage` 7/7 含新 junction 测试、mutant 失败记录、Linux `cargo test --workspace --locked` 与 `clippy --workspace --all-targets -D warnings` 全绿；`git diff --stat` 仅 6 个源/测试文件；全表 50 条重算：已闭环 2 / 待重新验证 42 / 待整改 1 / 外部能力阻塞 5（AUD3-F11 与 AUD4-F05 由 OPEN/外部能力阻塞 改为 IMPLEMENTED/待重新验证，仅因执行证据出现，状态未升 VERIFIED） |
| R1.18 | 2026-12-19 | 按 AC-3 补齐 5 条证据锚点：AUD3-F11 / AUD4-F05 维持 `OPEN`/外部能力阻塞，但把「无」改为记载 Linux 基线（`cargo test --workspace --locked` 838 passed / 0 failed，2026-12-19）并显式说明该基线不能证明 Windows 行为、且本机无 Windows 链接器；AUD3-F12 / AUD4-F06 / ABE-AUD-002-F08 补齐 `docs/reviews/ABE-REV-012-F03-INDEPENDENT-REVIEW_R1.0.md`（`t_b15fc085`，`6ab501c`，853 passed / 0 failed，15 项对抗测试）与 `:698`/`:799` 覆盖范围，并显式写明未覆盖 Windows junction/reparse 负向；状态与归属未变，仅证据锚点与执行边界 | 实测：`cargo test --workspace --locked` 838/0（2026-12-19）、`rustup target list --installed`（仅目标无 linker）、`git diff` 确认仅证据锚点列变动；依据：卡 `t_7186ff40` AC-3、`docs/reviews/` |
| R1.17 | 2026-12-19 | 按 §2.1 校正归属：29 条 `IMPLEMENTED` + `已闭环` 改为 `待重新验证`（AUD-002-F01/F02/F04/F05/F10、AUD3-F01/F02/F03/F04/F05/F06/F07/F10、AUD4-F01/F02/F07/F08、AUD5-F04/F05/F06/F07/F08/F10/F12、GAP-EV-01..05），因均无独立复核证据不得标 `已闭环`；状态列与证据锚点未变；§5 AUD-005 计数随之 已闭环 9→2 / 待重新验证 1→8（合计 12 不变），并注明全表 50 条分布（已闭环 2 / 待重新验证 40 / 待整改 1 / 外部阻塞 7）；§7 维护规则补充「归属必须与状态一致」；版本升 R1.17 | 逐条核验 29 条证据锚点无复核/卡号痕迹（`t_`/`复核` 命中均为子串误报）；`git diff` 确认仅归属一列变动；依据：注册表 §2.1、§7 规则 1、`git diff` |
| R1.16 | 2026-12-19 | 登记 F02/F03/F09 三条独立复核结论并重算 §5：F02 / F09 升 `VERIFIED`/已闭环（复核卡 `t_e5cd9e3d` / `t_cd3e0a01`，复核对象 `823ba42` / `d60b6a9`，tree 与 `2190c0d` 相同）；F03 维持 `IMPLEMENTED`/待重新验证，写实 Linux PASS（`t_b15fc085`，`6ab501c`，tree `ec7420eb…c3d674`）与 Windows 负向未执行的边界，**不整行标 `VERIFIED`**；§5 重算为 已闭环 9 / 待重新验证 1 / 待整改 0 / 外部阻塞 2 = 12；§5 结论说明新增 2026-12-19 段落；校正 §4.2 F08 行中 `:371`/`:406` 的陈旧指向（现为 `:336`/`:349`、`:403`/`:501`/`:513`）与 AUD3-F12 / AUD4-F06 中 `:660`/`:694`（现为 `:698`/`:799`）；新增 `docs/reviews/` 下三份复核记录（F02/F09 首轮、F09 R2、F03 交接归档）；R1.15「13 项」与 HEAD 18 项的差异由本行更正（R1.15 行保留历史，不删） | 实测：`cargo test --workspace --locked`（2026-12-19 复跑 838 passed / 0 failed）、`git rev-parse d60b6a9^{tree}` / `2190c0d^{tree}` / `6ab501c^{tree}`、`git diff` 锚点校验、`git show --stat`、复核记录 sha256 与看板交接核对；复核卡 `t_e5cd9e3d` / `t_cd3e0a01` / `t_b15fc085`、`docs/reviews/` 新 3 文件（sha256 `bad5708c…a0c01`、`e1d86b69…0f640315e6f7`、`202f7f39…a2f513`）、`t_cd3e0a01` 评论（d60b6a9→2190c0d tree 相同、18 项/60 项/formal 89 测试） |