---
文档类型：整改执行基线（可执行任务基线）
版本：R1.0
基线 commit：790022045a7a4330e2965c537dc136fd714e4d5a
基线 tree：9438b5121217e3b4b003d8a7b3ec197c913fbe83
建立日期：2026-12-26
上位依据：docs/reviews/ABE-REV-019-INDEPENDENT-REVIEW_R1.0.md（独立复核 R1.0，冻结基线 52dc1c4）
状态权威：docs/architecture/assurance-gaps.md（R1.25）
---

# ABE-REMEDIATION-PLAN-R1

**ABE Assurance Remediation & Closure Phase（保障整改与闭环阶段）执行基线**

---

## 1. 目的与范围

### 1.1 本文档做什么

把 REV-019 独立复核的结论，转化为 **28 项可执行任务**，每项带：

- 对应审计发现（带来源锚点，遵守登记表 §7 规则 3）
- 风险等级、依赖关系、影响范围
- 可复跑的测试方法与**可判定的**验收条件
- 证据归档位置与引用方式
- 独立复核要求与最终状态

并把阶段完成条件固化为 **G1–G8 八项可验收判据**。

### 1.2 本文档不做什么

| 不做 | 原因 |
| --- | --- |
| 不扩大架构范围 | REV-019 结论为 NOT READY；本阶段只补证据，不加功能 |
| 不启动 REV-020 | REV-019 整改未闭环；新复核会与本轮证据互相污染 |
| 不移动 REV-019 权威副本 | 见 `docs/assurance/README.md` §3 |
| 不自行升级任何登记表行状态 | 登记表 §7 规则 1 / 规则 6 |
| 不纳入 Web Visualization | 已明确 TUI-only（见 §7） |
| 不新增 Runtime Adapter 类型 | 优先验证 Hermes 真实接入 |

### 1.3 与既有治理链的关系

```mermaid
flowchart TB
    subgraph GOV["治理上游 · 不可由本阶段改写"]
        AUD["审计报告族<br/>docs/audits/ ABE-AUD-001..005"]
        REV["独立复核 REV-019<br/>docs/reviews/ · NOT READY"]
        REG["登记表 R1.25<br/>docs/architecture/assurance-gaps.md<br/>62 条 · 5/51/0/6"]
        RDM["道路图 Gate A–D<br/>docs/roadmaps/ABE-ROADMAP-002"]
    end

    subgraph PLAN["本阶段 · 本文档"]
        PL["ABE-REMEDIATION-PLAN-R1<br/>28 项任务基线"]
        TR["ABE-REMEDIATION-TRACKER-R1<br/>状态跟踪"]
        EV["evidence/ 六个工作包证据区"]
    end

    subgraph OUT["本阶段产出"]
        REP["六份专项报告"]
        CLR["ABE-ASSURANCE-CLOSURE-REPORT<br/>G1–G8 逐项裁定"]
    end

    AUD --> REV --> PLAN
    REG -->|"状态与归属权威"| PLAN
    RDM -->|"门禁定义"| PLAN
    PLAN --> TR --> EV --> REP --> CLR
    CLR -.->|"申请状态升级"| REG
```

**关键约束**：本阶段产出**只能**向登记表**申请**状态升级，不能自行执行升级。
升级须由独立复核方签署复核报告（带被复核 commit sha），再由登记表按 §7 规则 1 / 6 登记。

---

## 2. 阶段目标与完成条件

### 2.1 三个证明

| 证明 | 含义 | 对应任务 |
| --- | --- | --- |
| **Prove Correctness** | 行为执行与状态恢复正确 | P0、P2 |
| **Prove Trustworthiness** | Evidence 与 Provenance 可信 | P1、P0（Provenance 段） |
| **Prove Production Readiness** | 跨平台安全与发布保障成立 | P3、P4、P5 |

### 2.2 G1–G8 量化退出条件

| 验收项 | 完成条件（可判定） | 证据产出 | 判定门 |
| --- | --- | --- | --- |
| **G1 Runtime Integration** | 真实 Hermes E2E 套件存在且连续 3 次执行结论一致；事件含真实 `session_id` / `tool_call_id`；无 mock 替身 | `ABE-RUNTIME-INTEGRATION-E2E-REPORT` | Gate C 前置 |
| **G2 Evidence Trust** | 密码学路径独立复核 PASS；篡改 / 删除 / 截断 / 重排四类负向测试全部被拒；无 P0/P1/P2 遗留 | `ABE-EVIDENCE-TRUST-REVIEW-R1` | Gate B |
| **G3 Durable Execution** | 崩溃注入恢复、重复恢复幂等、部分完成恢复三项独立复核通过；exactly-once 限定措辞已写入规范 | `ABE-DURABLE-EXECUTION-VERIFICATION-REPORT` | Gate B |
| **G4 Storage Safety** | Windows 原生 junction / reparse / symlink-swap 负向测试全部被拒；行为差异已显式登记 | `ABE-WINDOWS-STORAGE-SAFETY-REPORT` | Gate B |
| **G5 Provenance** | 真实执行 → Provenance 8 阶段链 → Evidence → Consumer 全链路闭合；非测试构造事件 | `ABE-RUNTIME-INTEGRATION-E2E-REPORT` §Provenance | Gate C |
| **G6 Release Assurance** | 发布清单（artifact digest + toolchain 版本 + policy decision）逐项可复现；独立复核 PASS | `ABE-RELEASE-ASSURANCE-REPORT` | Gate D 前置 |
| **G7 CI & Governance** | 必要 CI 作业全绿（含 gate-self-tests）；main 分支保护已生效并留证；GitHub / Forgejo 关键 ref 一致 | `ABE-CI-REPO-GOVERNANCE-REPORT` | Gate A |
| **G8 Documentation** | 本阶段全部报告、证据清单、复核结论归档进仓；登记表同步完成；闭环报告签署 | `ABE-ASSURANCE-CLOSURE-REPORT` | Gate D |

**G1–G8 全部满足，才可申请启动 REV-020。**

---

## 3. 状态词表与登记表对齐

### 3.1 两套状态，必须分别维护

| 状态面 | 载体 | 权威文档 | 谁可以改 |
| --- | --- | --- | --- |
| **任务状态** | `ABE-REMEDIATION-TRACKER-R1.md` 的 28 行 | 本计划 §3.2 | 实施方推进，独立复核方裁定 |
| **登记表行状态** | `docs/architecture/assurance-gaps.md` §4 的 62 行 | 登记表 §2 / §2.1 | 独立复核 + 登记轮次（§7 规则 1/6） |

二者**不是**同一个状态机。任务 `VERIFIED` **不自动**使登记表行变成 `VERIFIED`；
登记表行 `VERIFIED` 也**不等于**对应任务 `CLOSED`（还需 `CLOSED` 裁定与 Issue 关闭）。

### 3.2 任务状态阶梯（与登记表词表对齐）

本计划**只使用**登记表 `check_assurance_register.py` 认定的状态词，
使「任务完成」与「登记表升级」用同一套词，避免出现同义词漂移：

| 顺序 | 任务状态 | 含义 | 进入条件 |
| --- | --- | --- | --- |
| 1 | `OPEN` | 已确认的差距，尚未开始 | 复核判定 + 来源锚点 |
| 2 | `IN_PROGRESS` | 已开工，尚未形成可判定的产出 | 实施方登记开工（**任务侧便利态**，非登记表状态） |
| 3 | `IMPLEMENTED` | 代码/文档已实现，但无针对它的独立验证 | 代码位置 `文件:行号` 或文档路径 |
| 4 | `TESTED` | 有自动化用例覆盖（含负向路径），本地门禁通过 | 用例名 + 门禁命令 + 真实输出 |
| 5 | `VERIFIED` | **有独立于实现方的复核证据，结论绑定具体 commit** | 复核报告路径 + 被复核 commit sha |
| 6 | `CLOSED` | 已在缺陷跟踪系统中关闭 | Issue 编号 + 关闭裁定记录 |

### 3.3 与提议状态阶梯的映射（及一处必须否决的合并）

| 提议阶梯 | 本计划采用 | 说明 |
| --- | --- | --- |
| `OPEN` | `OPEN` | 一致 |
| `IN_PROGRESS` | `IN_PROGRESS` | 保留为**任务侧**便利态；登记表 §2 无此词，不得写入登记表行 |
| `IMPLEMENTED` | `IMPLEMENTED` | 一致 |
| ``（提议无此档）` | `TESTED` | **新增**：区分「实现了」与「有自动化用例覆盖」，与登记表 §2 一致 |
| `VERIFIED` | `VERIFIED` | 含义被**收紧**：按登记表 §2，VERIFIED 本就要求独立复核证据 |
| `INDEPENDENTLY_REVIEWED` | **合并进 `VERIFIED`** | ⚠️ 见下方 |
| `CLOSED` | `CLOSED` | 一致 |

> ⚠️ **必须否决的一处**：提议把 `INDEPENDENTLY_REVIEWED` 放在 `VERIFIED` **之后**。
> 但登记表 §2 规定 `VERIFIED` = 「有**独立于实现方**的复核证据，结论绑定具体 commit」。
> 若保留该独立档位，会出现「任务已 VERIFIED，但尚未独立复核」的状态——
> 这与登记表语义相反，且会让 `已闭环`（仅可用于 `VERIFIED`，§7 规则 6）
> 建立在未经独立复核的行上。**本计划把「独立复核」并入 `VERIFIED` 的定义**，
> 从而保留提议的原意（「IMPLEMENTED 不得直接视为 CLOSED」）而不产生第二套 VERIFIED 语义。

### 3.4 状态升级规则

1. 任务 `IMPLEMENTED` → `VERIFIED`：**必须**有独立复核方出具的复核报告，
   报告须写明被复核 commit sha、复核命令与真实输出、范围限制（遵守 `docs/reviews/README.md` 规则 2/3/5）。
2. 复核方**不得**是该任务的实施方（`docs/reviews/README.md` 规则 1）。
3. 复核报告按 `<主题>-INDEPENDENT-REVIEW-<轮次>_R<版>.md` 命名，
   归档到 `docs/reviews/` **并**登记进 `docs/reviews/README.md` 清单。
4. 任务 `VERIFIED` → `CLOSED`：**必须**有 Issue 关闭裁定 + 维护者签署。
5. 登记表行升级由登记轮次执行，**不由本跟踪表驱动**。

---

## 4. 任务基线总表（28 项）

风险等级：P0 = 阻断发布；P1 = 阻断 Engineering Preview 升级；P2 = 发布前必办。

| ID | 任务 | 来源 finding（登记表行） | 风险 | 依赖 | 当前任务状态 |
| --- | --- | --- | --- | --- | --- |
| ABE-TD-001 | Hermes 真实 Runtime E2E（禁 Mock） | AUD3-F13 / AUD4-F09 / AUD5-F11 / ABE-009 / ABE-AUD-002-F07 | P0 | — | `OPEN` |
| ABE-TD-002 | 多 ToolCall 验证 | AUD3-F13 / AUD5-F05 / ABE-008 | P0 | TD-001 | `OPEN` |
| ABE-TD-003 | 异常恢复验证 | AUD3-F13 / ABE-AUD-002-F07 | P0 | TD-001, TD-002 | `OPEN` |
| ABE-TD-004 | Provenance 闭环 | AUD3-F14 / AUD4-F09 / AUD5-F11 | P0 | TD-002 | `OPEN` |
| ABE-TD-005 | 第三方 Runtime 兼容性边界 | AUD5-F11 / ABE-009 / ABE-AUD-002-F07 | P0 | TD-001 ~ TD-004 | `OPEN` |
| ABE-TD-006 | 密码学路径复核 | ABE-002 / ABE-AUD-002-F02 / AUD3-F04 / AUD3-F05 / AUD4-F08 / AUD5-F04 | P0 | — | `OPEN` |
| ABE-TD-007 | Evidence 完整性（负向） | ABE-001 / ABE-AUD-002-F01 / AUD3-F04 | P0 | TD-006 | `OPEN` |
| ABE-TD-008 | Provenance 可信性 | AUD4-F08 / ABE-008（P3-4 限制） | P0 | TD-006, TD-004 | `OPEN` |
| ABE-TD-009 | Trust 边界 | AUD3-F05 / AUD5-F04 | P0 | TD-006, TD-007 | `OPEN` |
| ABE-TD-010 | 崩溃一致性 | ABE-007 / ABE-AUD-002-F06 | P0 | — | `OPEN` |
| ABE-TD-011 | 幂等恢复 | ABE-007 | P0 | TD-010 | `OPEN` |
| ABE-TD-012 | 部分完成恢复 | AUD3-F06 / ABE-007 | P0 | TD-010 | `OPEN` |
| ABE-TD-013 | 外部副作用幂等保障 | ABE-007 / AUD3-F06 | P0 | TD-011 | `OPEN` |
| ABE-TD-014 | Indeterminate 状态处理 | AUD3-F06 / ABE-007 | P0 | TD-010 | `OPEN` |
| ABE-TD-015 | Windows 原生 Junction 验证 | ABE-AUD-002-F08 / AUD3-F12 / AUD4-F06 / AUD5-F03 | P1 | — | `OPEN` |
| ABE-TD-016 | Windows Reparse Point 验证 | AUD3-F12 / AUD4-F06 | P1 | TD-015 | `OPEN` |
| ABE-TD-017 | Symlink Swap 竞态验证 | AUD3-F12 / AUD4-F06 | P1 | TD-015 | `OPEN` |
| ABE-TD-018 | 跨平台行为一致性 | AUD3-F11 / AUD4-F05 | P1 | TD-015 ~ TD-017 | `OPEN` |
| ABE-TD-019 | Artifact Digest 复核 | ABE-010 / ABE-AUD-002-F10 / AUD5-F06 | P1 | — | `OPEN` |
| ABE-TD-020 | Toolchain 证据固化 | AUD5-F09 | P1 | — | `OPEN` |
| ABE-TD-021 | Policy Decision 证据 | ABE-012 / AUD5-F10 | P1 | TD-019, TD-020 | `OPEN` |
| ABE-TD-022 | Release Evidence 完整性 | ABE-012 / ABE-AUD-002-F10 | P1 | TD-019 ~ TD-021 | `OPEN` |
| ABE-TD-023 | 发布独立复核 | Issue #116 | P1 | TD-022 | `OPEN` |
| ABE-TD-024 | CI 失败修复 | AUD3-F01 / AUD3-F02 / AUD4-F01 | P2 | — | `OPEN` |
| ABE-TD-025 | CI 可复现性 | AUD3-F02 / AUD5-F02 | P2 | TD-024 | `OPEN` |
| ABE-TD-026 | main 分支保护 | AUD5-F01 | P2 | TD-024 | `OPEN`（外部能力阻塞） |
| ABE-TD-027 | 双仓库状态核对 | 仓库治理（无独立登记行） | P2 | TD-024 | `OPEN` |
| ABE-TD-028 | 最终工作区检查 | 仓库治理（无独立登记行） | P2 | TD-023 ~ TD-027 | `OPEN` |

---

## 5. 依赖关系图

```mermaid
flowchart TB
    subgraph P0["阶段 A · P0 真实 Runtime 集成"]
        T1["TD-001<br/>Hermes 真实 E2E"]
        T2["TD-002<br/>多 ToolCall"]
        T3["TD-003<br/>异常恢复"]
        T4["TD-004<br/>Provenance 闭环"]
        T5["TD-005<br/>Runtime 兼容边界"]
        T1 --> T2 --> T3
        T2 --> T4
        T3 --> T5
        T4 --> T5
    end

    subgraph P1["阶段 B-1 · P1 Evidence Trust"]
        T6["TD-006<br/>密码学路径复核"]
        T7["TD-007<br/>Evidence 完整性"]
        T8["TD-008<br/>Provenance 可信性"]
        T9["TD-009<br/>Trust 边界"]
        T6 --> T7 --> T9
        T6 --> T8
    end

    subgraph P2["阶段 B-2 · P2 Durable Execution"]
        T10["TD-010<br/>崩溃一致性"]
        T11["TD-011<br/>幂等恢复"]
        T12["TD-012<br/>部分完成恢复"]
        T13["TD-013<br/>外部副作用"]
        T14["TD-014<br/>Indeterminate"]
        T10 --> T11 --> T13
        T10 --> T12
        T10 --> T14
    end

    subgraph P3["阶段 B-3 · P3 Storage Safety"]
        T15["TD-015<br/>Windows Junction"]
        T16["TD-016<br/>Reparse Point"]
        T17["TD-017<br/>Symlink Swap"]
        T18["TD-018<br/>跨平台一致性"]
        T15 --> T16
        T15 --> T17
        T16 --> T18
        T17 --> T18
    end

    subgraph P4["阶段 C · P4 Release Assurance"]
        T19["TD-019<br/>Artifact Digest"]
        T20["TD-020<br/>Toolchain 证据"]
        T21["TD-021<br/>Policy Decision"]
        T22["TD-022<br/>Release Evidence"]
        T23["TD-023<br/>发布独立复核"]
        T19 --> T21
        T20 --> T21 --> T22 --> T23
    end

    subgraph P5["阶段 D · P5 CI 与治理"]
        T24["TD-024<br/>CI 失败修复"]
        T25["TD-025<br/>CI 可复现性"]
        T26["TD-026<br/>main 分支保护"]
        T27["TD-027<br/>双仓库核对"]
        T28["TD-028<br/>工作区检查"]
        T24 --> T25 --> T26
        T24 --> T27
        T23 --> T28
        T25 --> T28
        T26 --> T28
        T27 --> T28
    end

    T4 -.->|"Provenance 依赖真实事件"| T8
    T5 -.->|"真实 Runtime 事件样本"| T6
    T10 -.->|"崩溃恢复依赖真实副作用语义"| T3

    subgraph TUI["阶段 E · TUI 可视化 · 不阻塞"]
        U1["TUI-001 Project/Model Explorer"]
        U2["TUI-002 Graph Viewer"]
        U3["TUI-003 Traceability"]
        U4["TUI-005 Evidence Viewer"]
        U5["TUI-004 Execution Monitor"]
        U1 --> U2 --> U3 --> U4 --> U5
    end
```

**依赖规则**

1. 实线箭头 = **必须先完成**（被依赖任务的验收条件是前置任务的输入）。
2. 虚线箭头 = **证据可复用**（不必串行，但需共享证据样本）。
3. 同一工作包内，编号顺序**不**自动构成依赖；只有显式箭头才是依赖。
4. P5 的 TD-024 ~ TD-027 与 P0–P4 **并行**（CI 修复不阻塞验证，验证不依赖 CI 修复）。

---

## 6. 逐工作包任务卡

> 每张卡的字段固定为：Task ID / 对应审计发现 / 风险等级 / 影响范围 / 实施责任 /
> 测试方法 / 验收条件 / Evidence 引用 / 独立复核结果 / 最终状态。

### 6.1 阶段 A · P0 真实 Runtime 集成验证

**工作包目标**：把「真实第三方 Agent Runtime 的端到端证据」从 `INSUFFICIENT EVIDENCE` 变成可复跑的测试集。
本工作包不新增 Runtime 类型，只证明**既有接入契约在真实 Runtime 上成立**。

---

#### ABE-TD-001 — Hermes 真实 Runtime E2E（禁止 Mock 替身）

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-001 |
| **对应审计发现** | Issue **#113**（`INSUFFICIENT EVIDENCE`，唯一未关闭 P0）；登记表行 `docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F13**、`docs/audits/ABE-AUD-004_Full_Engineering_Audit_R1.0.md` §5 **AUD4-F09**、`docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md` §5 **AUD5-F11**、`docs/audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md` §12 **ABE-009**、`docs/audits/ABE-AUD-002_全面工程审计与整改基线_R1.0.md` §4 **ABE-AUD-002-F07** |
| **风险等级** | P0 |
| **影响范围** | `crates/abe-conformance/src/{collector.rs,runtime.rs,events.rs,provenance.rs}`；`crates/abe-evidence/src/envelope.rs`；`integrations/hermes/`（由「契约 + 样例」升级为「接入实现」）；新增 E2E 测试目标（建议 `crates/abe-conformance/tests/` 或独立 `tests/` 目标） |
| **实施责任** | Runtime 接入实施方（**不得**同时担任本任务独立复核方） |
| **测试方法** | ① 调用真实 `hermes chat --format stream-json -q <prompt>`；② 适配器解析 JSONL 事件流 → `RuntimeEvent`；③ 生成 `EvidenceEnvelope`；④ 交 `abe-conformance` 消费端判定并产出 `ConformanceReport`；⑤ 全程**禁止**用 fixture / mock 事件替代真实事件 |
| **验收条件** | 1. 事件来自真实 Hermes 进程，证据文件含真实 `session_id` 与 `tool_call_id`<br>2. 适配器**不代签**：外部来源事件的 `producer` 保持其自带值，不由适配器改写<br>3. `ProvenanceChain::from_execution` 对该真实执行产出 `Verified`，或按契约给出**明确**降级原因与诊断码<br>4. E2E 套件可重复执行 ≥3 次且结论一致（允许 token 计数等非确定性字段差异）<br>5. 报告显式登记：Codex 适配器仍为 `codex login status ⇒ Not logged in`（认证属**用户专属步骤**，不可由 agent 代办），**不得**记为已验证<br>6. 报告写明 Hermes 的 `--yolo` 开关取值与其对审批证据的影响（`integrations/hermes/README.md` §6.2） |
| **Evidence 引用** | `docs/assurance/remediation/evidence/runtime-integration/`：`manifest.json` + `raw-stream/`（原始 JSONL）+ `report.md` |
| **独立复核结果** | ABE-REV-020 复核中（2026-12-26 发起，裁定未返回） |
| **最终状态** | `TESTED` |

> **可行性已实测（2026-12-26，本机）**：`hermes chat --format stream-json -q ...` 退出码 0，
> 事件流形如 `system/init` → `tool_use`(`name=terminal`, `tool_call_id=call-<uuid>`) →
> `tool_result`(`is_error`, `duration_ms`) → `text` → `result`(`session_id`, `exit_code`, `tokens`)。
> `session_id` 与 `tool_call_id` 均落在 ABE `StableId` 字符集 `[A-Za-z0-9._:-]` 内，可直接映射。
> **这意味着 #113 的技术阻塞已解除**——剩下的是「把它固化成可重复执行的套件」。

---

#### ABE-TD-002 — 多 ToolCall 验证

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-002 |
| **对应审计发现** | Issue **#113**；登记表行 `docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F13**、`docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md` §5 **AUD5-F11**、`docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md` §5 **AUD5-F05**（ToolCall 归属校验）、`docs/audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md` §12 **ABE-008**（Producer 来源绑定，已 `VERIFIED`，但其范围限制要求本项补真实 Runtime 证据） |
| **风险等级** | P0 |
| **影响范围** | `crates/abe-conformance/src/collector.rs`（复合键 `(execution_id, tool_call_id)`）、`crates/abe-conformance/tests/producer_binding.rs`、`crates/abe-conformance/tests/negative_trajectories.rs`；E2E 套件 |
| **实施责任** | Runtime 接入实施方 |
| **测试方法** | 在**同一次真实 Hermes 会话**内构造三类轨迹：① 连续多次同工具调用；② 多次**不同**工具调用；③ 跨轮次多工具调用（同一 `execution_id` 下多个 `tool_call_id`）。逐条核对事件与 `tool_call` 节点的绑定 |
| **验收条件** | 1. 每条 `tool_use` 都有唯一 `tool_call_id`，且与 `tool_result` 一一配对<br>2. `(execution_id, tool_call_id)` 复合键在全轨迹内唯一，无覆盖、无丢失<br>3. 不同工具的调用在 provenance 链上分别落到独立 `tool_call`(3) / `runtime_event`(4) 节点<br>4. 轨迹中**不得**出现「结果数 ≠ 调用数」的静默丢弃；如有缺失须以 `ABE-CONF-014` 诊断暴露<br>5. 负向：构造 `tool_call_id` 重复或错配的轨迹，消费端必须拒绝而非合并 |
| **Evidence 引用** | `evidence/runtime-integration/`：轨迹原始事件 + 绑定对照表 |
| **独立复核结果** | ABE-REV-020 复核中（2026-12-26 发起，裁定未返回） |
| **最终状态** | `TESTED` |

---

#### ABE-TD-003 — 异常恢复验证

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-003 |
| **对应审计发现** | Issue **#113**；登记表行 `docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F13**、`docs/audits/ABE-AUD-002_全面工程审计与整改基线_R1.0.md` §4 **ABE-AUD-002-F07** |
| **风险等级** | P0 |
| **影响范围** | `crates/abe-conformance/src/collector.rs`、`crates/abe-conformance/src/runtime.rs`、`crates/abe-storage/src/execution_store.rs`；E2E 套件 |
| **实施责任** | Runtime 接入实施方 |
| **测试方法** | 在真实 Hermes 执行中制造三类中断：① 工具返回非零退出码（真实失败）；② 工具**部分成功**（如写了一半的副作用）；③ 采集进程被杀后重启（进程重启）。每类均须对照 TD-010 的 durable 语义 |
| **验收条件** | 1. 三类异常各自的**恢复行为可复现**（同样输入 → 同样结论）<br>2. 失败**不得**被记为成功；不得出现「有调用无结果」却判 `CONFORMANT`<br>3. 部分完成必须落为 `PARTIAL` 或显式降级，并给出诊断码<br>4. 进程重启后，已完成步骤**不重复执行**（幂等语义与 TD-011 一致）<br>5. 恢复路径产生的证据可被消费端正确读取，digest 与内容一致 |
| **Evidence 引用** | `crates/abe-cli/tests/hermes_exception_recovery.rs` + `fixtures/runtime/hermes/td-003-{failure,partial,normal}.jsonl`；6 用例全部通过（`cargo test -p abe-cli --test hermes_exception_recovery`，6 passed / 0 failed） |
| **独立复核结果** | 待填（ABE-REV-020 裁定未返回） |
| **最终状态** | `TESTED` |

---

#### ABE-TD-004 — Provenance 闭环

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-004 |
| **对应审计发现** | Issue **#113**；登记表行 `docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F13**、`docs/audits/ABE-AUD-004_Full_Engineering_Audit_R1.0.md` §5 **AUD4-F09**、`docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md` §5 **AUD5-F11**；`docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F14**（Provenance 链已 `VERIFIED`，但其证据来自测试构造事件，本项补真实事件闭环） |
| **风险等级** | P0 |
| **影响范围** | `crates/abe-conformance/src/provenance.rs`（8 阶段链 `from_execution`）、`crates/abe-conformance/src/runtime.rs`、`crates/abe-evidence/src/verification.rs` |
| **实施责任** | Runtime 接入实施方（复核方独立） |
| **测试方法** | 以 TD-001/TD-002 的**真实**执行走完整链路：Runtime → Provenance → Evidence → Consumer，逐阶段核对 8 阶段链（IR 元素 / 契约声明 / 运行绑定 / ToolCall / Runtime Event / 证据信封 / 消费者验证 / 合规结果） |
| **验收条件** | 1. 真实执行产出的链路为 `Verified`，**不是**靠测试手工构造 `RuntimeEvent` 闭合<br>2. 链上每个节点都能回指到真实来源（`source_ir_id` / `contract_id` / `tool_call_id` / `producer` / envelope / report id）<br>3. Consumer 侧判定确实消费了证据摘要（不是读 producer 自述的 `trust_level`）<br>4. 缺链 / 错配时输出 `ABE-CONF-025` 且报告降级为至多 `PARTIAL`；矛盾时降为至多 `PARTIAL`<br>5. 链路中 `producer` 为**真实发起方**，且外部来源事件未被代签 |
| **Evidence 引用** | `evidence/runtime-integration/`：8 阶段链逐阶段取证 + 消费端判定输出 |
| **独立复核结果** | ABE-REV-020 复核中（2026-12-26 发起，裁定未返回） |
| **最终状态** | `TESTED` |

---

#### ABE-TD-005 — 第三方 Runtime 兼容性边界

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-005 |
| **对应审计发现** | Issue **#113**；登记表行 `docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md` §5 **AUD5-F11**、`docs/audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md` §12 **ABE-009**、`docs/audits/ABE-AUD-002_全面工程审计与整改基线_R1.0.md` §4 **ABE-AUD-002-F07** |
| **风险等级** | P0 |
| **影响范围** | `integrations/{hermes,codex,claude,generic,runtime-contract}/`、`crates/abe-conformance/src/runtime.rs`（Runtime Adapter 协议）、`integrations/README.md` |
| **实施责任** | Runtime 接入实施方 |
| **测试方法** | 明确划分「已实证边界」与「仅契约声明边界」：对每个 `integrations/*/` 目录产出一张能力对照表，逐项标注该能力是**实测成立**、**契约声明**还是**未知** |
| **验收条件** | 1. 每个集成目录的能力声明表三态齐全，**不得**把「有机制但没接上契约」记为「已强制」<br>2. Hermes 侧实测成立的能力逐条给出执行证据；其余明确标为未实测<br>3. Codex 侧保留 `Not logged in` 事实，**不**降级为「不可用」或「已支持」<br>4. 报告声明 Runtime Adapter 的真实边界：**不依赖任何模拟实现**即可得出结论<br>5. 结论与 `integrations/hermes/README.md` §「capability-declaration」的口径一致；不一致处须先修文档再出结论 |
| **Evidence 引用** | `evidence/runtime-integration/{hermes,codex,claude,generic,runtime-contract}-capability-matrix.md`；5 个对照表三态齐全（0 enforced / 3 conditional / 1 native-unbound / 4 not-enforced / 2 unknown） |
| **独立复核结果** | 待填（ABE-REV-020 裁定未返回） |
| **最终状态** | `TESTED` |

---

### 6.2 阶段 B-1 · P1 Evidence Trust 独立复核

**工作包目标**：**不是**增加 Evidence 功能，而是证明现有 Trust 机制在真实运行环境中成立。
交付物：`ABE-EVIDENCE-TRUST-REVIEW-R1`。

> ⚠️ **本工作包的输入事实与 REV-019 §2.1 的描述不一致，必须以代码为准。**
> 详见 §10.2（REM-R1-F02）。在复核报告中，REV-019 §2.1 的 T1 描述若被确认与代码不符，
> **必须逐条记录并更正**，不得沿用报告原文。

---

#### ABE-TD-006 — 密码学路径复核

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-006 |
| **对应审计发现** | Issue **#112**（`DESIGN GAP`）；登记表行 `docs/audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md` §12 **ABE-002**、`docs/audits/ABE-AUD-002_全面工程审计与整改基线_R1.0.md` §4 **ABE-AUD-002-F02**、`docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F04** / **AUD3-F05**、`docs/audits/ABE-AUD-004_Full_Engineering_Audit_R1.0.md` §5 **AUD4-F08**、`docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md` §5 **AUD5-F04** |
| **风险等级** | P0 |
| **影响范围** | `crates/abe-evidence/src/verification.rs`（`TrustAnchor` :202 / `TrustRing` :227 / `VerificationReceipt` :333 / `Verifier::verify_at` :552）、`crates/abe-evidence/src/trust.rs`（`effective_trust_at` :176，producer 标记拒绝 :154-155 / :219）、`crates/abe-evidence/src/binding.rs`、`crates/abe-cli/src/main.rs:1844`（`ABE_TRUST_KEYS`）、`crates/abe-api/src/routes.rs:172`（`/v1/evidence/verify`） |
| **实施责任** | **独立复核方**（未参与 T1 实现） |
| **测试方法** | 独立复核信任根加载 → 验签 → 收据派生 → 消费端取值的**完整链路**：① 密钥环缺失 / 不可读 → 必须 fail-closed（`MalformedKeyRing`），不得降级为「无锚点即皆可信」；② 密钥版本轮换 → 不同 `key_version` 视为**不同身份**；③ 撤销标记 `revoked` 生效；④ 过期 `expires_at` 在**评估时钟**下生效；⑤ `producer_kind` 绑定（消费者配置，非生产者输入）生效；⑥ 收据字段私有（只能由消费者验证器产出，无法从生产者输入反序列化）——逐条独立重跑并记录真实输出 |
| **验收条件** | 1. 六条链路独立复跑通过，结论绑定被复核 commit sha<br>2. 失败路径**必须** fail-closed，且有对应负向用例<br>3. 明确回答 REV-019 §2.1 残留风险中的三项：信任锚加载、密钥轮换、撤销列表来源<br>4. **以代码为准**，逐条核对 REV-019 §2.1 对 T1 的描述；不符处**逐条记录**（REM-R1-F02），并在报告中给出更正后的准确描述<br>5. 本地密钥失陷的残余限制必须**写入正式文档**（REV-019 §2.1 明确指出该限制尚未界定）<br>6. 复核方未参与 T1 实现，且复核报告归档 `docs/reviews/` + 登记进 `docs/reviews/README.md` |
| **Evidence 引用** | `evidence/evidence-trust/ABE-EVIDENCE-TRUST-REVIEW-R1.md` + `manifest.json`；6 链路重跑（信任环加载、密钥版本轮换、撤销标记、过期 expires_at、producer_kind 绑定、收据字段私有）；`cargo test -p abe-evidence` → 70 passed / 0 failed |
| **独立复核结果** | 待填（ABE-REV-020 裁定未返回） |
| **最终状态** | `TESTED` |

---

#### ABE-TD-007 — Evidence 完整性（负向测试）

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-007 |
| **对应审计发现** | Issue **#112**；登记表行 `docs/audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md` §12 **ABE-001**、`docs/audits/ABE-AUD-002_全面工程审计与整改基线_R1.0.md` §4 **ABE-AUD-002-F01**、`docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F04** |
| **风险等级** | P0 |
| **影响范围** | `crates/abe-evidence/src/integrity.rs`、`crates/abe-evidence/src/canonical.rs`、`crates/abe-conformance/src/report.rs:266`（`check_with_payloads` 消费端摘要重算）、`crates/abe-conformance/tests/` 负向轨迹 |
| **实施责任** | 独立复核方（测试可由实施方提供，但判定须由复核方作出） |
| **测试方法** | 四类篡改变体各至少 3 例：① **篡改**（改 payload / 改 `trust_level` / 改 `producer_identity`）；② **删除**（删字段 / 删证据条目 / 删链节点）；③ **截断**（截断 payload / 截断事件流）；④ **重排**（乱序事件 / 重排链阶段）。每类必须同时验证「消费端重算摘要」与「拒绝并给诊断码」 |
| **验收条件** | 1. 四类变异**全部被拒**，且断言对防御失效**敏感**（故意移除防御后对应用例必须失败——mutation 实测）<br>2. 摘要由**消费端重算**，不采信 producer 自述<br>3. 拒绝时给出可定位的诊断码，不得静默降级为通过<br>4. 负向用例为**自动化**测试并进入 CI，不是一次性脚本<br>5. 负向用例**不得**引入新的「失败即通过」路径 |
| **Evidence 引用** | `evidence/evidence-trust/`：四类变异用例清单 + mutation 敏感性实测输出 |
| **独立复核结果** | 待填 |
| **最终状态** | `OPEN` |

---

#### ABE-TD-008 — Provenance 可信性

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-008 |
| **对应审计发现** | Issue **#112**；登记表行 `docs/audits/ABE-AUD-004_Full_Engineering_Audit_R1.0.md` §5 **AUD4-F08**；`docs/audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md` §12 **ABE-008**（已 `VERIFIED`，但其 P3-4 明确限制「producer 为发起方**自述**，本条只证明来源已被绑定/断言，不证明来源已被独立核验」） |
| **风险等级** | P0 |
| **影响范围** | `crates/abe-conformance/src/provenance.rs`、`crates/abe-conformance/src/collector.rs`（`producer` 绑定与「不代他人背书」逻辑）、`crates/abe-evidence/src/trust.rs`、`crates/abe-evidence/src/verification.rs` |
| **实施责任** | 独立复核方 |
| **测试方法** | 区分两层主张并分别验证：① **绑定层**——事件是否绑到了真实发起方（外部来源事件未被代签）；② **核验层**——发起方身份是否被**密码学核验**（签名 + 信任锚 + 收据）。复核必须明确指出哪些结论属于①、哪些属于② |
| **验收条件** | 1. 报告**明确区分**「已断言来源」与「已核验来源」，不把前者写成后者<br>2. 未绑定来源的事件保持诚实「未断言」态，消费端不得据此视为已验证<br>3. 外部来源事件进入 collector 后 `producer` 不被改写（负向断言）<br>4. 核验层结论与 TD-006 的收据模型一致（两者不得给出互相矛盾的结论）<br>5. ABE-008 的范围限制（Linux 范围、真实 Runtime 未验证）在本项完成后**单独**更新，不得整行升 `VERIFIED` |
| **Evidence 引用** | `evidence/evidence-trust/`：绑定层 / 核验层结论分离表 |
| **独立复核结果** | 待填 |
| **最终状态** | `OPEN` |

---

#### ABE-TD-009 — Trust 边界

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-009 |
| **对应审计发现** | Issue **#112**；登记表行 `docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F05**（Verified Contract 缺少强制信任锚点）、`docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md` §5 **AUD5-F04**（强制证据匹配依赖信封自述 `trust_level`） |
| **风险等级** | P0 |
| **影响范围** | `crates/abe-evidence/src/binding.rs`、`crates/abe-evidence/src/trust.rs`、`crates/abe-evidence/src/verification.rs`（`TrustRing`）、`crates/abe-api/src/routes.rs` |
| **实施责任** | 独立复核方 |
| **测试方法** | 构造**越权场景**：① 无签名但自报高 trust level；② 携带 producer 写入的 `consumer_verified=true`；③ 携带 producer 写入的 `effective_trust_level`；④ 用未登记 / 已撤销 / 已过期的密钥签名；⑤ 用 A 身份的密钥签 B 身份的证据；⑥ `producer_kind` 不匹配 |
| **验收条件** | 1. 六类越权场景**全部被拒绝**，无一例外<br>2. 被拒时给出**具体**诊断，不得降级为「未验证但通过」<br>3. 可信主体（信任锚内、有效、未撤销、kind 匹配）与非可信输入**明确隔离**，隔离点在代码中可定位<br>4. 已存在的负向用例命名与断言可复跑（例：`effective_trust_ignores_envelope_self_declared_level`、`different_key_version_is_distinct_identity`）<br>5. 复核报告给出「越权被拒」与「合法通过」的**成对**证据 |
| **Evidence 引用** | `evidence/evidence-trust/`：越权矩阵（场景 / 输入 / 期望 / 实际） |
| **独立复核结果** | 待填 |
| **最终状态** | `OPEN` |

---

### 6.3 阶段 B-2 · P2 Durable Execution 独立复核

**工作包目标**：证明崩溃与重试下**不产生重复副作用**、**不误报成功**。
交付物：`ABE-DURABLE-EXECUTION-VERIFICATION-REPORT`。

---

#### ABE-TD-010 — 崩溃一致性

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-010 |
| **对应审计发现** | Issue **#114**；登记表行 `docs/audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md` §12 **ABE-007**、`docs/audits/ABE-AUD-002_全面工程审计与整改基线_R1.0.md` §4 **ABE-AUD-002-F06** |
| **风险等级** | P0 |
| **影响范围** | `crates/abe-storage/src/execution_store.rs`（449 行）、`crates/abe-conformance/src/durable_execution.rs`（2495 行）、`crates/abe-storage/tests/durable_recovery.rs`（545 行） |
| **实施责任** | 独立复核方（未参与 T2 实现） |
| **测试方法** | 在执行**进行中**注入进程崩溃（SIGKILL / 强制终止），覆盖崩溃点：意图持久化前、意图持久化后副作用派发前、副作用执行中、副作用完成但状态未提交、状态提交后。逐点重启并核对恢复后状态 |
| **验收条件** | 1. 每个崩溃点的恢复结果**确定且可复现**（同样崩溃点 → 同样恢复结论）<br>2. 意图持久化**先于**副作用派发（顺序可由代码与日志双重佐证）<br>3. 恢复后不出现「副作用未执行但已记完成」<br>4. 恢复后不出现「副作用已执行但记为未执行且会再次派发」（除非走 `RECONCILIATION_REQUIRED`，则须显式落该状态）<br>5. 崩溃注入在**自动化测试**中可复跑，不依赖手工步骤 |
| **Evidence 引用** | `evidence/durable-execution/`：崩溃点矩阵 + 恢复结论 |
| **独立复核结果** | 待填 |
| **最终状态** | `OPEN` |

---

#### ABE-TD-011 — 幂等恢复

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-011 |
| **对应审计发现** | Issue **#114**；登记表行 `docs/audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md` §12 **ABE-007** |
| **风险等级** | P0 |
| **影响范围** | `crates/abe-storage/src/execution_store.rs`、`crates/abe-conformance/tests/durable_idempotency_probe.rs`（59 行） |
| **实施责任** | 独立复核方 |
| **测试方法** | 对同一执行重复恢复、重复提交；核对幂等键的作用域与稳定性（跨进程、跨执行、跨重启） |
| **验收条件** | 1. 重复恢复与重复提交**不产生重复副作用**（以可观测计数器 / 外部副作用记录佐证）<br>2. 幂等键作用域明确且稳定（不被重启或并发改变）<br>3. 幂等键冲突（不同内容复用同键）必须被**拒绝**，不得静默复用<br>4. 复核方独立重跑幂等探针，结论绑定被复核 commit sha |
| **Evidence 引用** | `evidence/durable-execution/`：幂等键作用域表 + 重复执行观测 |
| **独立复核结果** | 待填 |
| **最终状态** | `OPEN` |

---

#### ABE-TD-012 — 部分完成恢复

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-012 |
| **对应审计发现** | Issue **#114**；登记表行 `docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F06**（Runtime Execution Outcome 语义不一致）、`docs/audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md` §12 **ABE-007** |
| **风险等级** | P0 |
| **影响范围** | `crates/abe-conformance/src/runtime.rs:940`（`ExecutionOutcome`）、`crates/abe-conformance/tests/durable_runtime_policy.rs`（342 行）、`crates/abe-storage/src/execution_store.rs` |
| **实施责任** | 独立复核方 |
| **测试方法** | 构造「部分 ToolCall 成功 + 部分失败 / 未返回」的执行，恢复后核对每个 ToolCall 的独立结论与整体结论 |
| **验收条件** | 1. 每个 ToolCall 的结论**独立且一致**（不因整体结论覆盖局部事实）<br>2. 部分完成整体落为 `PARTIAL`（或按契约定义的等价态），**不得**落为 `CONFORMANT`<br>3. 恢复后已成功步骤**不重跑**，未完成步骤可安全重跑<br>4. 局部失败不得被「其他步骤成功」掩盖 |
| **Evidence 引用** | `evidence/durable-execution/`：部分完成轨迹 + 逐 ToolCall 结论 |
| **独立复核结果** | 待填 |
| **最终状态** | `OPEN` |

---

#### ABE-TD-013 — 外部副作用验证

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-013 |
| **对应审计发现** | Issue **#114**；登记表行 `docs/audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md` §12 **ABE-007**、`docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F06** |
| **风险等级** | P0 |
| **影响范围** | `crates/abe-conformance/src/durable_execution.rs`、`crates/abe-storage/src/execution_store.rs` |
| **实施责任** | 独立复核方 |
| **测试方法** | 对**不可逆**外部副作用（写文件、发请求、落外部状态）验证：① 副作用幂等保障是否真实存在；② 副作用已发生但本地状态未提交时，重启后是否重复执行；③ 本地状态已提交时，外部副作用是否被误认为「未发生」 |
| **验收条件** | 1. 外部副作用与内部状态提交之间的一致性**有明确判据**并被验证<br>2. 不可逆操作在「不确定」情形下**不被自动重试**（须走 `RECONCILIATION_REQUIRED` 或人工确认）<br>3. **不误报成功**：无法证明副作用已完成时，不得记为成功<br>4. 报告明确写出「exactly-once」在本实现的**限定含义**（见 TD-013 与规范成文条目的关系） |
| **Evidence 引用** | `evidence/durable-execution/`：副作用一致性论证 + 实测 |
| **独立复核结果** | 待填 |
| **最终状态** | `OPEN` |

---

#### ABE-TD-014 — Indeterminate 状态处理

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-014 |
| **对应审计发现** | Issue **#114**；登记表行 `docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F06**、`docs/audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md` §12 **ABE-007** |
| **风险等级** | P0 |
| **影响范围** | `crates/abe-conformance/src/runtime.rs:940`（`ExecutionOutcome` 含 `Indeterminate`）、`crates/abe-conformance/src/events.rs`、`crates/abe-conformance/src/durable_execution.rs` |
| **实施责任** | 独立复核方 |
| **测试方法** | 构造结果不确定的执行（超时无响应、进程被 kill 于提交窗口内、外部系统返回未知状态），核对状态落点与对外表现 |
| **验收条件** | 1. 不确定结果**必须**落为 `Indeterminate` / `UNKNOWN` / `RECONCILIATION_REQUIRED` 之一，**不得**落为成功<br>2. 不得把「不确定」与「失败」混为一谈（两者对外语义不同）<br>3. 四态语义（`CONFORMANT` / `PARTIAL` / `NON_CONFORMANT` / `INCONCLUSIVE`）在不确定路径上可达且自洽<br>4. 复核报告说明每种不确定来源的判定依据 |
| **Evidence 引用** | `evidence/durable-execution/`：不确定来源 × 状态落点矩阵 |
| **独立复核结果** | 待填 |
| **最终状态** | `OPEN` |

---

#### 规范成文要求（随 P2 交付，非独立任务号）

REV-019 §2.3 明确指出：*「exactly-once 声明的限定措辞与 at-least-once / 去重边界尚未在正式规范中成文」*。

因此 **ABE-TD-010 ~ 014 的闭环必须同时包含**：

1. 在 `docs/specifications/` 或对应 ADR 中**成文**本实现的执行语义边界：
   「在何种保证下是 exactly-once，在何种保证下只是 at-least-once + 去重」。
2. 明确 `Indeterminate` / `UNKNOWN` / `RECONCILIATION_REQUIRED` 三者的判定条件。
3. 该成文改动按 CONTRIBUTING §4 走 ADR / 规范更新流程（语义变更需评审）。

**归属说明**：该成文工作挂在 ABE-TD-013 与 ABE-TD-014 之下，不新增第 29 个任务号，
以保持 28 项任务基线与 REV-019 范围一致。

---

### 6.4 阶段 B-3 · P3 Storage Safety 与 Windows 原生验证

**工作包目标**：在 **Windows 原生环境**执行负向测试。
交付物：`ABE-WINDOWS-STORAGE-SAFETY-REPORT`。

> ⚠️ **不能用 Linux 测试结果代替 Windows 原生安全验证。**
> 本工作包的所有「通过」判定，必须来自 **Windows 原生执行**的输出。

---

#### ABE-TD-015 — Windows 原生 Junction 验证

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-015 |
| **对应审计发现** | Issue **#115**；登记表行 `docs/audits/ABE-AUD-002_全面工程审计与整改基线_R1.0.md` §4 **ABE-AUD-002-F08**、`docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F12**、`docs/audits/ABE-AUD-004_Full_Engineering_Audit_R1.0.md` §5 **AUD4-F06**、`docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md` §5 **AUD5-F03** |
| **风险等级** | P1 |
| **影响范围** | `crates/abe-storage/src/confined.rs`（`read_to_string` :336 / `read` :349 / 句柄相对 no-follow :378-391 / 写 :403 / 删 :501 / 改名 :513 / 外指向 symlink 拒绝 :698 / bounded replacement 竞态 :799）、`crates/abe-storage/tests/confinement_boundaries.rs`（538 行） |
| **实施责任** | 平台执行方（Windows 原生）+ 独立复核方 |
| **测试方法** | 在 **Windows 原生**环境（经 `cmd.exe` 从 WSL 调用，参见 R1.19 先例）建立指向项目根外的 junction，验证读 / 写 / 删 / 改名四类操作**均被拒绝**，且不泄露根外字节。每例配**正向对照**（无约束读取确实能读到根外内容），证明拒绝来自防御而非环境巧合 |
| **验收条件** | 1. 四类操作在 Windows 原生全部被拒，错误码与断言一致<br>2. 正向对照成立（证明测试确实构造了越界路径）<br>3. **mutation 敏感性**：故意跳过词法拒绝 + `FollowSymlinks::Yes` 后，对应用例**必须失败**<br>4. 执行环境为 **Windows 原生**（非 WSL 内的 Linux 侧），报告写明 OS / cargo / 工具链版本<br>5. 根外文件在负向用例前后**字节不变** |
| **Evidence 引用** | `evidence/storage-safety/`：Windows 原生命令输出 + 环境指纹 |
| **独立复核结果** | 待独立复核（实施侧原生 Windows 实跑已取证） |
| **最终状态** | `TESTED` |

---

#### ABE-TD-016 — Windows Reparse Point 验证

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-016 |
| **对应审计发现** | Issue **#115**；登记表行 `docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F12**、`docs/audits/ABE-AUD-004_Full_Engineering_Audit_R1.0.md` §5 **AUD4-F06** |
| **风险等级** | P1 |
| **影响范围** | `crates/abe-storage/src/confined.rs`（句柄相对打开与 no-follow 逻辑） |
| **实施责任** | 平台执行方（Windows 原生）+ 独立复核方 |
| **测试方法** | 覆盖 **junction 以外**的 reparse 变体：`/D` 符号链接（目录）、one-way junction、cloud placeholder、mount point reparse；逐个验证路径边界判定 |
| **验收条件** | 1. 每种 reparse 变体均有独立用例与**明确的期望结论**（拒绝 / 允许但受限 / 显式不支持）<br>2. 「显式不支持」必须**失败关闭**，不得静默放行<br>3. 报告**不得**以 junction 通过推论其他 reparse 已覆盖（REV-016 已就同一点作出限制声明）<br>4. 未覆盖的 reparse 类型在报告中**逐条列出**并说明原因 |
| **Evidence 引用** | `evidence/storage-safety/`：reparse 变体矩阵 |
| **独立复核结果** | 待填 |
| **最终状态** | `OPEN` |

---

#### ABE-TD-017 — Symlink Swap 竞态验证

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-017 |
| **对应审计发现** | Issue **#115**；登记表行 `docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F12**、`docs/audits/ABE-AUD-004_Full_Engineering_Audit_R1.0.md` §5 **AUD4-F06** |
| **风险等级** | P1 |
| **影响范围** | `crates/abe-storage/src/confined.rs:799`（bounded replacement 竞态处理）、`crates/abe-storage/tests/confinement_boundaries.rs` |
| **实施责任** | 平台执行方（Windows 原生）+ 独立复核方 |
| **测试方法** | 在解析与打开之间**替换**路径分量（父目录替换、项目目录替换、文件替换为链接），检验 TOCTOU 是否被控制 |
| **验收条件** | 1. 竞态窗口内的替换**不得**导致越界读写<br>2. 若某类替换**无法**完全消除，必须显式登记为**已知限制**并给出缓解措施（不接受「大概没事」）<br>3. 竞态用例可重复执行（≥100 次或使用可控同步点），失败即视为失败<br>4. 报告明确 TOCTOU 的**残余风险边界** |
| **Evidence 引用** | `evidence/storage-safety/`：竞态用例 + 重复执行统计 |
| **独立复核结果** | 待填 |
| **最终状态** | `OPEN` |

---

#### ABE-TD-018 — 跨平台行为一致性

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-018 |
| **对应审计发现** | Issue **#115**；登记表行 `docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F11**、`docs/audits/ABE-AUD-004_Full_Engineering_Audit_R1.0.md` §5 **AUD4-F05** |
| **风险等级** | P1 |
| **影响范围** | `crates/abe-storage/src/confined.rs`、`crates/abe-storage/src/sqlite_index.rs`（Windows 无 `/proc/self/fd`）、`crates/abe-storage/tests/durable_recovery.rs` |
| **实施责任** | 平台执行方 + 独立复核方 |
| **测试方法** | **同一套**用例在 Windows 原生与 Linux 各跑一遍，逐条比对结论（拒绝 / 允许 / 诊断码），差异逐项登记 |
| **验收条件** | 1. 每处差异都有**明确约束**（哪一侧为准、为什么、影响范围）<br>2. SQLite 句柄相对打开在 Windows 的行为**显式登记**（REV-019 §1.3 / 路线图 §9.4 已预告可能以「已知限制」收口）<br>3. 「已知限制」必须写进正式文档（含 `docs/architecture/` 下相应规范），不得只留在报告里<br>4. 两平台均须给出**真实的执行输出**，不得以一侧推定另一侧 |
| **Evidence 引用** | `evidence/storage-safety/`：双平台对照表 |
| **独立复核结果** | 待独立复核 |
| **最终状态** | `IN_PROGRESS` |

---

### 6.5 阶段 C · P4 Release Assurance

**工作包目标**：证明发布制品与决策**可复现、可追溯、可审计**。
交付物：`ABE-RELEASE-ASSURANCE-REPORT`。

---

#### ABE-TD-019 — Artifact Digest 复核

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-019 |
| **对应审计发现** | Issue **#116**；登记表行 `docs/audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md` §12 **ABE-010**、`docs/audits/ABE-AUD-002_全面工程审计与整改基线_R1.0.md` §4 **ABE-AUD-002-F10**、`docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md` §5 **AUD5-F06** |
| **风险等级** | P1 |
| **影响范围** | `scripts/check_sbom_licenses.py:113`、`scripts/deep_gate_injection.py`、`scripts/tests/test_formal_tool_digests.py`、`tools/alloy/tool.lock.json`、`tools/tla/tool.lock.json`、CI job `release-artifacts` |
| **实施责任** | 独立复核方（未参与 T4 实现） |
| **测试方法** | 逐项核对发布清单中的制品摘要：① 摘要算法为 sha256；② 摘要在**干净 checkout + 固定工具链**下**可复现**；③ 摘要与实际制品**一一对应**，无遗漏、无多余；④ 缺输入时门禁**失败**（不 skip） |
| **验收条件** | 1. 全部制品摘要**可复现**（同输入两次构建 → 同摘要）<br>2. 摘要清单**逐项验证**通过（REV-019 §2.5 指出的正是「未在样例产物中逐项验证」缺口）<br>3. 门禁在缺输入时 fail-closed，并有负向用例<br>4. 复核方独立重算摘要，与清单**逐字节**比对 |
| **Evidence 引用** | `evidence/release-assurance/`：制品清单 + 摘要复算记录 |
| **独立复核结果** | 待填 |
| **最终状态** | `OPEN` |

---

#### ABE-TD-020 — Toolchain 证据固化

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-020 |
| **对应审计发现** | Issue **#116**；登记表行 `docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md` §5 **AUD5-F09**（Alloy / TLA 工具摘要与来源校验） |
| **风险等级** | P1 |
| **影响范围** | `rust-toolchain.toml`、`tools/scripts/install-tool.sh`、`tools/scripts/verify-tool.sh`、`tools/alloy/tool.lock.json`、`tools/tla/tool.lock.json`、`scripts/tests/test_install_tool.py` |
| **实施责任** | 独立复核方 |
| **测试方法** | 核对编译器 / 构建工具 / 外部验证工具的版本与摘要证据：① `rust-toolchain.toml` 固定版本；② 安装脚本对**空摘要 / 畸形 JSON / 摘要不符**分别失败（exit 非 0，且不留下半成品）；③ 工具摘要与官方来源一致 |
| **验收条件** | 1. 工具链版本**可追溯**（每个外部工具都有 lock 文件 + 来源 + 摘要）<br>2. 安装脚本的失败路径**全部 fail-closed**（含空摘要分支、malformed JSON 的 exit 5）<br>3. 失败时不残留 **未验证的 `.part`** 或半安装产物<br>4. 复核方独立复跑安装校验并记录真实输出 |
| **Evidence 引用** | `evidence/release-assurance/`：工具链清单 + 安装校验输出 |
| **独立复核结果** | 待填 |
| **最终状态** | `OPEN` |

---

#### ABE-TD-021 — Policy Decision 证据

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-021 |
| **对应审计发现** | Issue **#116**；登记表行 `docs/audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md` §12 **ABE-012**、`docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md` §5 **AUD5-F10** |
| **风险等级** | P1 |
| **影响范围** | `scripts/check_adr_consistency.py:78`、`scripts/adr-evidence-exceptions.json`（83 条例外，`expiry=2027-06-30`）、`scripts/check_sbom_licenses.py` |
| **实施责任** | 独立复核方 |
| **测试方法** | 核对发布策略决策记录：① 每条例外有 `owner` / `justification` / `expiry`，过期即失败；② 决策记录可被第三方按记录**复现**出同一结论；③ 门禁对策略篡改**敏感**（改过期日期 / 删条目 / 改分数阈值 → 退出码非 0） |
| **验收条件** | 1. 决策记录**可审计**（每条有据可查、有到期日、有责任人）<br>2. 例外**过期即失败**的路径被实测验证<br>3. 篡改策略的负向用例全部 fail-closed<br>4. 83 条 ADR 证据例外的**当前有效性**被重新核验（不得默认沿用登记时的结论） |
| **Evidence 引用** | `evidence/release-assurance/`：策略决策表 + 篡改负向输出 |
| **独立复核结果** | 待填 |
| **最终状态** | `OPEN` |

---

#### ABE-TD-022 — Release Evidence 完整性

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-022 |
| **对应审计发现** | Issue **#116**；登记表行 `docs/audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md` §12 **ABE-012**、`docs/audits/ABE-AUD-002_全面工程审计与整改基线_R1.0.md` §4 **ABE-AUD-002-F10** |
| **风险等级** | P1 |
| **影响范围** | CI job `release-artifacts`、`scripts/check_workflow_yaml.py`（`--require-job` 清单）、`docs/specifications/` 与 `docs/architecture/` 中被引用的规范条目 |
| **实施责任** | 独立复核方 |
| **测试方法** | 核对发布门禁的**完整性**而非只看绿灯：① 必需 job 是否**真实存在**且**未被改名/删除**（漏检即失败）；② 失败传播路径是否有效（job 失败能否让整体失败）；③ 发布证据是否覆盖「摘要 + 工具链 + 策略决策」三件套 |
| **验收条件** | 1. 发布门禁**通过**且证据三件套齐全<br>2. 「必需 job 缺失 / 改名」被门禁检出（负向实测）<br>3. 「上游失败被吞」被检出（fail-closed 证据）<br>4. 证据三件套在**同一份**发布记录中可定位 |
| **Evidence 引用** | `evidence/release-assurance/`：发布证据清单 + 负向传播实测 |
| **独立复核结果** | 待填 |
| **最终状态** | `OPEN` |

---

#### ABE-TD-023 — 发布独立复核

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-023 |
| **对应审计发现** | Issue **#116**（关闭所需：发布清单格式逐项验证）；REV-019 §8 结论「正式签署需**非实施方**在登记表登记复核报告路径与被复核 commit」 |
| **风险等级** | P1 |
| **影响范围** | `docs/reviews/`（新增复核报告）、`docs/reviews/README.md`（清单登记）、`docs/architecture/assurance-gaps.md`（登记轮次） |
| **实施责任** | **独立复核方**（未参与 T4 / T1–T4 任何一项实现） |
| **测试方法** | 按 `docs/reviews/README.md` 六条规则复核发布证据：绑定被复核 commit sha、给出可复跑命令、范围限制与结论同处、P0/P1/P2/P3 分级、原始产物缺失必须登记 |
| **验收条件** | 1. 复核报告归档 `docs/reviews/` 并登记进 `docs/reviews/README.md` 清单<br>2. 复核方**未参与** T1–T4 任何实现<br>3. 结论绑定具体 commit / tree sha<br>4. 范围限制与结论同处（例：只覆盖 Linux 就不写成跨平台）<br>5. P3 条目**全部列出**，不以 PASS 掩盖已知缺口 |
| **Evidence 引用** | `evidence/release-assurance/` + `docs/reviews/` 新增复核报告 |
| **独立复核结果** | 待填 |
| **最终状态** | `OPEN` |

---

### 6.6 阶段 D · P5 CI 与仓库治理

**工作包目标**：让 CI **可信**（绿是真绿）、让仓库**受保护**、让双仓库**一致**。
交付物：`ABE-CI-REPO-GOVERNANCE-REPORT`。

---

#### ABE-TD-024 — CI 失败修复

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-024 |
| **对应审计发现** | 登记表行 `docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F01**（CI Workflow YAML 结构异常）/ **AUD3-F02**（失败被吞）、`docs/audits/ABE-AUD-004_Full_Engineering_Audit_R1.0.md` §5 **AUD4-F01**（格式门禁在 main 失败）；另见本计划 §10.1（REM-R1-F01，**本轮实测复现**） |
| **风险等级** | P2 |
| **影响范围** | `crates/abe-conformance/src/test_support.rs:52`（REM-R1-F01，格式失败点）；`crates/abe-storage/src/sqlite_index.rs:77`/`:87` 与 `crates/abe-storage/tests/confinement_boundaries.rs:35`/`:39`（REM-R1-F06，`windows-clippy` 作业失败点）；`scripts/tests/test_format_gate_negative.py`；CI job `gate-self-tests`（`ci.yml:649`）与 `windows-clippy` |
| **实施责任** | 实施方（CI 修复与 P0–P4 **并行**，不阻塞验证工作） |
| **测试方法** | 逐个 CI 作业本地复跑，定位失败项；区分「真实失败」与「环境缺失」；对每个失败项做根因分析，修复后**在本地与 CI 双侧**验证 |
| **验收条件** | 1. 全部必要检查在本地通过，且**远端 CI run** 产出 `runner_id > 0` / `steps > 0` 证据（REV-019 §1.3 明确指出此项证据此前缺失）<br>2. 每个失败项有根因记录，**不得**用 skip / `\|\| true` / `continue-on-error` 掩盖<br>3. 修复不得改变被测行为语义（格式修复须**字节等价**）<br>4. 修复后 `python3 -m unittest discover -s scripts/tests` **全绿** |
| **Evidence 引用** | `evidence/ci-governance/`：失败项清单 + 根因 + 复跑输出 + 远端 run 链接 |
| **独立复核结果** | 待独立复核 |
| **最终状态** | `TESTED` |

> **本轮实测（2026-12-26）**：`python3 -m unittest discover -s scripts/tests` **1 项失败**——
> `test_repository_current_tree_is_formatted`（`cargo fmt --all --check` 在
> `crates/abe-conformance/src/test_support.rs:52` 报一处折行差异）。该测试由 CI job
> `gate-self-tests`（`.github/workflows/ci.yml:649`）执行，**即当前 main 的 CI 是红的**。
> 修复动作：`cargo fmt -a`（本计划**未**代为修复，见 §11 说明）。

---

#### ABE-TD-025 — CI 可复现性

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-025 |
| **对应审计发现** | 登记表行 `docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F02**、`docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md` §5 **AUD5-F02** |
| **风险等级** | P2 |
| **影响范围** | `.github/workflows/ci.yml`、`tools/scripts/abe-gate.sh`、`docs/guides/worktree-dispatch-discipline.md` |
| **实施责任** | 实施方 + 独立复核方 |
| **测试方法** | 同一 commit 在**本地**（`tools/scripts/abe-gate.sh`，独占 `CARGO_TARGET_DIR`）与**远端 CI** 各跑一遍，比对结论集合；确认并行 worktree 不共享 target 目录（CONTRIBUTING §3.1） |
| **验收条件** | 1. 本地与 CI 的**结果一致**（同一集合通过、同一集合失败）<br>2. 差异若有，必须能归因到**环境差异**并写明<br>3. 并行构建不争抢 target 目录（可用 `--print-env` 与目录归属校验佐证）<br>4. 复核方独立复跑，确认结论绑定 commit |
| **Evidence 引用** | `evidence/ci-governance/`：本地 / 远端结果对照表 |
| **独立复核结果** | 待填 |
| **最终状态** | `OPEN` |

---

#### ABE-TD-026 — main 分支保护

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-026 |
| **对应审计发现** | 登记表行 `docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md` §5 **AUD5-F01**（状态 `OPEN` / 归属 **外部能力阻塞**——属 GitHub 仓库设置，代码侧无锚点） |
| **风险等级** | P2 |
| **影响范围** | GitHub 仓库设置（Rulesets / Branch protection）、Required Status Checks；**Forgejo 镜像**的对应设置 |
| **实施责任** | **维护者**（显式授权；agent 不得自行改动仓库设置，亦不得绕过复核自动合并——CONTRIBUTING §8） |
| **测试方法** | 配置后**证明规则真实生效**，而非仅证明规则存在：① 尝试向 main 直接推送 / 开启 PR 绕过，验证被拒；② 校验 Required Status Checks 实际绑定到真实作业名（与 `ci.yml` 作业名一致） |
| **验收条件** | 1. 分支保护**已生效**并有**拒绝操作**留证（真拒绝，不只是规则截图）<br>2. Required Status Checks 与 `ci.yml` 作业名**逐条对齐**（新增作业须同步加入）<br>3. GitHub 与 Forgejo 两侧设置**均已核对**并记录差异<br>4. 维护者显式授权记录（谁、何时、授权了什么） |
| **Evidence 引用** | `evidence/ci-governance/`：拒绝操作记录 + 设置快照 |
| **独立复核结果** | 待填 |
| **最终状态** | `OPEN`（**外部能力阻塞**：需维护者操作 GitHub 仓库设置） |

---

#### ABE-TD-027 — 双仓库状态核对

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-027 |
| **对应审计发现** | 仓库治理项（登记表无独立行；与 Issue **#111** 的「冻结基线已记录于全部 Issue 正文」要求一致） |
| **风险等级** | P2 |
| **影响范围** | remotes：`github`（`https://github.com/BryanTianjx/agent-behavior-engineering`）、`forgejo`、`forgejo_lan`；ref：`main` 及特性分支 |
| **实施责任** | 实施方（核对）+ 维护者（差异处置授权） |
| **测试方法** | 比对三端 `main` 的 commit sha、tree sha、分支集合、tag 集合；确认 `main` 无未推送提交 |
| **验收条件** | 1. 关键 ref **一致**（commit sha 逐条相同），或差异已**逐项登记**并说明原因<br>2. 分支 / tag 集合差异有明确处置结论<br>3. 核对命令与输出入档（可复跑）<br>4. **不**在核对过程中推送未经授权的提交 |
| **Evidence 引用** | `evidence/ci-governance/`：三端 ref 对照表 |
| **独立复核结果** | 待填 |
| **最终状态** | `OPEN` |

---

#### ABE-TD-028 — 最终工作区检查

| 字段 | 内容 |
| --- | --- |
| **Task ID** | ABE-TD-028 |
| **对应审计发现** | 仓库治理项（登记表无独立行）；CONTRIBUTING §3.3（构建产物清理） |
| **风险等级** | P2 |
| **影响范围** | 工作区状态、`target/` 与独占构建目录、`.gitignore`、未跟踪文件 |
| **实施责任** | 实施方 |
| **测试方法** | `git status --porcelain` 必为空；用 `tools/scripts/abe-cleanup-build.sh --dry-run` 先**预览**再清理（CONTRIBUTING §3.3 明确要求先确认任务终态，不得手工删在飞任务的构建目录） |
| **验收条件** | 1. 工作区**干净**（无未提交改动、无未跟踪残留）<br>2. 构建残留按脚本清理，且**未触碰**在飞任务目录<br>3. `.gitignore` 覆盖 Python 字节码等已知污染源<br>4. 检查结果与提交 sha **绑定**（本任务在闭环提交上执行） |
| **Evidence 引用** | `evidence/ci-governance/`：`git status` 输出 + 清理脚本 dry-run 记录 |
| **独立复核结果** | 待填 |
| **最终状态** | `OPEN` |

---

## 7. TUI 可视化工作包（独立推进，不阻塞核心安全验证）

当前 ABE 的可视化方向已明确为 **TUI-only**；**Web Visualization 不纳入本阶段待办**。

> 参考实现与思路参考：
> [OpenRig: Run Claude Code and Codex as One Agent Team](https://ai-tldr.dev/tools/openrig/) ·
> [ai-tldr.dev](https://ai-tldr.dev/tools/openrig/)

| ID | 功能 | 主要职责 | 优先级 | 依赖 | 状态 |
| --- | --- | --- | --- | --- | --- |
| TUI-001 | Project / Model Explorer | 项目、模型及结构浏览 | P1 | — | `OPEN` |
| TUI-002 | Graph Viewer | 行为模型及关系图展示 | P1 | TUI-001 | `OPEN` |
| TUI-003 | Traceability | 规范、模型、实现之间的追踪 | P1 | TUI-001 | `OPEN` |
| TUI-004 | Execution Monitor | Durable Execution 执行状态监控 | P2 | TUI-002, TD-010 | `OPEN` |
| TUI-005 | Evidence Viewer | Evidence、Provenance 证据查看 | P1 | TUI-001, TD-004 | `OPEN` |

**实施顺序**：TUI-001 → TUI-002 → TUI-003 → TUI-005 → TUI-004。

> ⚠️ **架构原则（不得违反）**：
> TUI 是 ABE 的**工程操作与观察界面**，**不应**反向成为核心领域模型或执行引擎的依赖。
> 即：核心 crate **不得**依赖 TUI；TUI 只读消费 IR / 轨迹 / 证据。
> 该约束与仓库既有的只读前端工作台（`frontend/visualization-workspace` 的
> `check:read-only` 门禁：24 个源文件无写通道、无 IR 写模型、无本地持久化）方向一致。

---

## 8. 证据归档规范

### 8.1 目录与命名

每个工作包一个目录，目录内**必须**含：

```plaintext
docs/assurance/remediation/evidence/<work-package>/
├── manifest.json        # 机器可读清单（必需）
├── README.md            # 该工作包的证据说明与当前状态
└── <产物>               # 原始输出、报告、夹具
```

产物命名：

| 类型 | 命名 |
| --- | --- |
| 报告 | `<主题>-REPORT-R1.0.md`（如 `ABE-WINDOWS-STORAGE-SAFETY-REPORT-R1.0.md`） |
| 原始输出 | `<任务号>-<步骤>-<平台>.out`（如 `ABE-TD-015-junction-windows.out`） |
| 夹具 / 轨迹 | `<任务号>-<场景>.jsonl`（保留**未经修改**的原始流） |

### 8.2 manifest 格式

```json
{
  "task_id": "ABE-TD-001",
  "work_package": "runtime-integration",
  "baseline_commit": "790022045a7a4330e2965c537dc136fd714e4d5a",
  "produced_at": "2026-12-26T15:00:00+08:00",
  "environment": {
    "os": "Ubuntu 26.04.1 (WSL2)",
    "toolchain": "1.98.1",
    "runtime": "hermes v1.0.8"
  },
  "commands": [
    {
      "cmd": "hermes chat --format stream-json -q '...'",
      "exit_code": 0,
      "output_sha256": "<sha256>"
    }
  ],
  "artifacts": [
    { "path": "raw-stream/session-001.jsonl", "sha256": "<sha256>" }
  ],
  "independent_review": {
    "report": null,
    "reviewer": null,
    "reviewed_commit": null,
    "verdict": null
  },
  "limitations": []
}
```

### 8.3 三条硬规则

1. **可复跑**：每条 `commands` 都能被第三方独立执行；无法复跑的步骤必须在 `limitations` 里写明原因。
2. **可校验**：每个产物给 sha256；报告中的每个数字都能追到某条命令输出。
3. **不粉饰**：`limitations` 必须列出**未覆盖**的范围；**空数组不等于「无限制」**，
   若确实无限制，也须在报告正文显式声明「本项无已知限制」。

---

## 9. 复核独立性规则（摘自 `docs/reviews/README.md`，此处为准）

1. 复核方**必须未参与实现**；实施方自写的报告不得归入复核目录。
2. 结论**必须绑定具体 commit / tree sha**，并给出可复核的验证命令。
3. **范围限制必须与结论同处**；「Linux 复核通过」不得被引用为「Windows 隔离已验证」。
4. **原始产物缺失必须登记**，不得伪装成原始报告。
5. **P0/P1/P2 分级**，P3 全部列出，不以 PASS 掩盖已知缺口。
6. 文件命名 `<主题>-INDEPENDENT-REVIEW-<轮次>_R<版>.md`；多轮复核**保留各轮**，不覆盖不删除。

---

## 10. 本计划实测发现（2026-12-26）

以下三条是**本计划编写过程中实测得出**的发现，均带可复跑依据。
它们不是新的审计轮次，而是对本阶段基线的补充登记；已分别归入既有任务（见「归属」列），**不新增任务号**。

### 10.1 REM-R1-F01 — CI 当前是红的（格式门禁失败）

| 项 | 内容 |
| --- | --- |
| 实测 | `cargo fmt --all --check` 在 `crates/abe-conformance/src/test_support.rs:52` 报一处折行差异 |
| 连带 | `python3 -m unittest discover -s scripts/tests` → `test_repository_current_tree_is_formatted` **FAIL**（`1 != 0`） |
| CI 影响 | CI job `gate-self-tests`（`.github/workflows/ci.yml:649`）执行该测试 → **main 的 CI 当前为红** |
| 归属 | **ABE-TD-024** |
| 修复 | `cargo fmt --all`（字节等价，不改行为语义）。⚠️ `cargo fmt -a` **不是合法命令**（正确写法是 `--all`），已实测确认 |
| 状态 | `IMPLEMENTED`（本计划**未**代为修复——见 §11 说明；实施侧已修复并复跑全绿，待独立复核） |

### 10.2 REM-R1-F02 — REV-019 §2.1 对 T1 的描述与代码不符

REV-019 §2.1 描述 T1 整改时列出五条具体事实。本计划逐条核对代码，**五条中无一与当前代码一致**：

| REV-019 §2.1 的表述 | 代码实测 | 判定 |
| --- | --- | --- |
| 「线格式升级至 v0.2，producer 事实与消费者结论分离为 `producer_claims`」 | 全仓检索 `producer_claims` / `declared_trust_level` / `declared_verification_status` / `signing_identity` → **0 命中**（`.rs` / `.py` / `.json`） | **不符** |
| 「`consumer_verified` / `effective_trust_level` 从线格式**移除**；携带这两个字段的文档在反序列化阶段被拒绝」 | 二者**仍在** `crates/abe-evidence/src/envelope.rs:165` / `:171`；仓库的策略是「记录但永不相信」并在 `trust.rs:154-155` / `:219` 拒绝，**不是**从线格式移除 | **不符（机制不同）** |
| 「旧 v0.1 文档被显式拒绝（`missing evidence schema version` / `unsupported evidence schema version`）」 | 全仓检索 `evidence schema version` → **0 命中**；信封无 schema version 字段 | **不符** |
| 「迁移工具 `scripts/migrate_evidence_schema.py` 落地，22 份证据文档完成 v0.1 → v0.2 迁移」 | 该脚本**不存在**；仓内含 `evidence_id` 的 JSON 文档共 **19** 份，其中带 `schema_version` 的 **0** 份 | **不符** |
| 「收据携带锚点的 `key_expires_at`，使消费者可在评估时钟复检密钥有效性」 | `VerificationReceipt`（`verification.rs:333`）字段为 `key_id` / `key_version` / `algorithm` / `trust_level` / `verified_at_unix` / `clock_source` / `payload_digest` / `verifier` / `integrity_verified`，**无** `key_expires_at`；有效期在 `TrustAnchor.expires_at`（`verification.rs:210`） | **不符（位置不同）** |
| 负向用例 5 条 | 实存 2 条：`effective_trust_ignores_envelope_self_declared_level`、`different_key_version_is_distinct_identity`；**未找到** `producer_claim_alone_never_elevates_trust`、`producer_claimed_expiry_is_not_a_consumer_decision`、`producer_signing_claim_without_signature_does_not_elevate` | **部分不符** |

**已核实为「确实存在」的 T1 实现**（供 TD-006 以代码为准复核）：

- `crates/abe-evidence/src/trust.rs:176` `effective_trust_at`；`:154-155` / `:219` 拒绝携带 producer 结论标记的信封
- `crates/abe-evidence/src/verification.rs:202` `TrustAnchor`（含 `expires_at` / `revoked` / `producer_kind`）、`:227` `TrustRing`（缺信任根时 `MalformedKeyRing` → fail-closed）、`:333` `VerificationReceipt`（**字段私有**，只能由消费者验证器产出，无法从生产者输入反序列化）、`:552` `Verifier::verify_at`
- `crates/abe-cli/src/main.rs:1844` `ABE_TRUST_KEYS`；`crates/abe-api/src/routes.rs:172` 未配置验证器时明确报错

**为什么必须处理**：REV-019 §2.1 是 T1「已整改、待独立复核」这一状态的**证据来源**，
且其表述被 `docs/architecture/assurance-gaps.md` R1.25 §8 与
`docs/roadmaps/ABE-ROADMAP-002_Engineering-Assurance-Closure_R1.0.md` §9.1 重复引用。
若不更正，闭环报告将继承一段**与代码不符**的描述。

**归属**：**ABE-TD-006**（其验收条件第 4 条：复核必须以代码为准逐条核对 REV-019 §2.1 的 T1 描述，
不符处逐条记录并更正）。本计划**不**直接改写 REV-019 权威副本——
按 `docs/reviews/README.md` 规则，多轮复核保留各轮，更正应由复核方的下一轮复核报告承载。

> ⚠️ **注意**：这条发现**不等于**信任模型有缺陷。
> 已核实的是「**描述**与代码不符」，不是「**机制**失效」。
> 实际机制（私有收据字段 + 信任环 fail-closed + producer 标记永不相信）方向正确，
> 但**必须由独立复核方判定其真实边界**，而不是沿用一段未经核对的描述。

### 10.3 REM-R1-F03 — Windows 原生执行环境在本机可用

| 项 | 内容 |
| --- | --- |
| 实测 | `/mnt/c/Windows/System32/cmd.exe` 存在；`/mnt/d` 可用 |
| 先例 | 登记表 R1.19：Windows 11 + cargo 1.98.1，经 `cmd.exe` 从 WSL 调用 → 全量 `800 passed / 0 failed`，含 junction 负向 |
| 意义 | **P3 不是「本机不可得」**——Windows 侧负向测试**有执行路径**，无需等待外部能力 |
| 归属 | **ABE-TD-015 ~ 018**（作为执行环境前提） |

> 与 REV-019 §1.3 / 路线图 §9.4 的表述差异：那里写「本机为 WSL2 Linux，Windows 侧无法实跑」。
> 准确表述应为：**本会话所在的 Linux 侧无法直接执行 Windows 负向，但本机具备经 `cmd.exe` 调用原生
> Windows 的执行路径**（R1.19 已验证可行）。复核方在报告 §1.3 写「不可得」时，
> 指的是复核会话当时的执行条件，**不代表该能力不可获得**。

### 10.4 REM-R1-F04 — Hermes 真实 Runtime 可用（阻塞已解除）

| 项 | 内容 |
| --- | --- |
| 实测 | `hermes chat --format stream-json -q '<prompt>'` 退出码 **0**；事件流含 `tool_use` / `tool_result` / `result`；`session_id`、`tool_call_id` 均在 `StableId` 字符集内 |
| 对照 | `codex login status` → `Not logged in`（认证属**用户专属步骤**，agent 不可代办） |
| 意义 | #113 的**技术阻塞已解除**；剩余工作是「固化为可重复执行的 E2E 套件」（TD-001） |
| 归属 | **ABE-TD-001** |

### 10.5 REM-R1-F05 — ABE-ENG-001 §5（22 crates）没有第三方 Runtime 适配器实现的落点

| 项 | 内容 |
| --- | --- |
| 实测 | 新建独立 crate 后，`abe visualize --view architecture` **直接失败**：`crate 'abe-runtime-hermes' has no registered layer in abe_core::architecture::CRATE_LAYERS` |
| 冻结事实 | `WORKSPACE_CRATE_COUNT = 22`（`crates/abe-core/src/architecture.rs:20`），由 `crates/abe-core/tests/architecture.rs` 与 `crates/abe-model/tests/dependency_view.rs` 强制；ABE-ENG-001 §5 冻结该清单 |
| 既有约定 | `integrations/hermes/README.md`：「本目录不含接入实现代码（E6 范围外）」；`integrations/` 只有契约与样例 |
| 缺口 | 22 个 crate 中**没有**承载「第三方 Runtime 观测适配器」的槽位（`abe-formal-*` 是形式化验证器，`abe-conformance` 的 `generic_adapter` 是策略闸门而非观测适配器） |
| 本轮决策 | 适配器落在 `abe-cli`（L7，已依赖 `abe-model`/`abe-conformance`/`abe-evidence`/`abe-contract`）。**不改** 22 crate 冻结事实、**不改** `CRATE_LAYERS`、**不改**任何规范常量 |
| 待决 | 若要把适配器提升为独立 L4 crate，需 **ADR + ABE-ENG-001 R1.1 修订**（22 → 23），属维护者裁定，不在本阶段擅自执行 |
| 归属 | ABE-TD-001（架构后续项） |

### 10.6 REM-R1-F06 — `windows-clippy` CI 作业当前是红的（T3 引入的回归）

| 项 | 内容 |
| --- | --- |
| 实测 | 原生 Windows `cargo clippy --workspace --all-targets --locked -- -D warnings` → **exit 101**，2 处错误：`crates/abe-storage/src/sqlite_index.rs:77` `unused variable: file_name`、`:87` `unused variable: parent`；另 `crates/abe-storage/tests/confinement_boundaries.rs:35`/`:39` 两条 `dead_code`（`MOUNT_CHILD_MARKER` / `MOUNT_CHILD_ENV` 只被 Linux 挂载命名空间测试使用） |
| 根因 | T3 存储收敛（`3b4b1b0`）把句柄相对打开限定在 `#[cfg(target_os = "linux")]`，但两个变量仍在所有平台计算；挂载测试常量未加 cfg。R1.24 曾把 Windows clippy 清零，**T3 之后回归** |
| 影响 | `.github/workflows/ci.yml` 的 `windows-clippy` 作业会失败 —— 即 **main 的 CI 在 Windows 侧当前是红的**（Linux 侧看不出来） |
| 修复 | `#[cfg_attr(not(target_os = "linux"), allow(unused_variables))]`（**只静默告警，运行时行为逐平台不变**）+ 常量加 `#[cfg(target_os = "linux")]` |
| 复验 | 原生 Windows clippy → **exit 0**；Linux clippy / fmt / 全量测试全绿；Linux `abe-storage` **60 passed / 0 failed** |
| 归属 | **ABE-TD-024**（CI 失败修复） |

### 10.7 实施后状态（本轮实测）

| 项 | 基线（R1.0 记录） | 实施后 | 说明 |
| --- | --- | --- | --- |
| `cargo test --workspace --locked` | 897 passed / 0 failed | **909 passed / 0 failed / 0 ignored**（101 个 test result 块） | +12：适配器 7 个单测 + 真实 runtime E2E 5 个 |
| `cargo fmt --all --check` | **不通过**（REM-R1-F01） | **通过** | `cargo fmt --all` |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`（Linux） | 通过 | 通过 | — |
| 同上（**原生 Windows**） | 未取得证据 | **exit 101 → exit 0** | REM-R1-F06 的发现与修复 |
| `python3 -m unittest discover -s scripts/tests` | 1 项 FAIL | **85 项全绿** | CI 门禁自测恢复 |
| 四个治理门禁脚本 | 全 PASS | 全 PASS | — |
| 原生 Windows `cargo test -p abe-storage --locked` | 未取得证据 | **exit 0**；junction 负向 **5/5 通过**（read / write / delete / rename + 经词法遍历的 junction 文件） | ABE-TD-015 的核心判据 |
| 原生 Windows `cargo test --workspace --locked --no-fail-fast` | 未取得证据 | **exit 0**；**873 passed / 0 failed / 0 ignored**（101 个 test result 块）。同树 Linux 为 909 passed / 0 failed（同样 101 块），差 36 项为平台门控用例（Linux 专有挂载命名空间 / Unix 路径 vs Windows 专有路径） | ABE-TD-018 的双平台基线；**逐项差异归因仍未完成** |

### 10.8 本轮基线（实测，用于后续比对）

| 项 | 结果 |
| --- | --- |
| 基线 commit / tree | `790022045a7a4330e2965c537dc136fd714e4d5a` / `9438b5121217e3b4b003d8a7b3ec197c913fbe83` |
| `cargo test --workspace --locked` | **exit 0** — **897 passed / 0 failed / 0 ignored**（99 个 test result 块） |
| `scripts/check_assurance_register.py` | PASS（62 行） |
| `scripts/check_adr_consistency.py` | PASS（15 ADR；83 条证据引用依赖已登记例外） |
| `scripts/check_doc_consistency.py` | PASS |
| `scripts/check_workflow_yaml.py .github/workflows/ci.yml` | PASS |
| `python3 -m unittest discover -s scripts/tests` | **1 项 FAIL**（REM-R1-F01） |
| `cargo fmt --all --check` | **不通过**（REM-R1-F01） |

---

## 11. 立即可执行的第一步

以下 6 步按依赖顺序排列，**每步都已在本机验证过命令形态**。

| # | 动作 | 对应任务 | 预期产出 | 备注 |
| --- | --- | --- | --- | --- |
| 1 | `cargo fmt --all` 并复跑 `python3 -m unittest discover -s scripts/tests` | TD-024 | 测试套件**全绿** | 字节等价修复，不改语义；这是解除 CI 红的最小动作。⚠️ `cargo fmt -a` **不是合法命令**（实测报 `unexpected argument '-a' found`），正确写法是 `--all` |
| 2 | 建立真实 Hermes 事件采集器：调用 `hermes chat --format stream-json`，把 JSONL 落盘为 `*.jsonl` 夹具 | TD-001 | `evidence/runtime-integration/raw-stream/` 首批真实夹具 | 先落盘再解析，便于复现与复核 |
| 3 | 实现 JSONL → `RuntimeEvent` 映射，产出 `tool_use` / `tool_result` 的 `RuntimeEvent` | TD-001, TD-002 | 真实事件进入既有 collector 路径 | 复用 `crates/abe-conformance/src/collector.rs`，**不新增平行通道** |
| 4 | 以真实事件跑 `ProvenanceChain::from_execution`，确认链路 `Verified` | TD-004 | 8 阶段链取证 | 若为 `Partial`，按诊断码定位缺链 |
| 5 | 在原生 Windows（经 `cmd.exe`）复跑 junction 负向，确认四类操作均被拒 | TD-015 | `evidence/storage-safety/` Windows 原生输出 | 参照 R1.19 的执行方式 |
| 6 | 发起独立复核（TD-006 / TD-010 / TD-019 三条线并行），复核方须**未参与**对应实现 | TD-006, TD-010, TD-019 | `docs/reviews/` 新复核报告 | 复核方不得是实施方 |

> **本计划刻意未代做的事**：
> - 未执行 `cargo fmt --all`（REM-R1-F01）——这是 **TD-024 的交付物**，不是本计划的交付物；
>   把无关代码修复混入治理文档提交，正是 REV-019 §10.5 明确反对的做法。
> - 未创建任何 Runtime 接入实现代码——那是 TD-001 的工作。
> - 未修改 REV-019 权威副本与登记表状态——按规则 1 / 6 与 §3.4。
> - 未提交、未推送——按 CONTRIBUTING §8，提交与推送需维护者显式授权。

---

## 12. 风险与阻塞登记

| 项 | 类型 | 影响任务 | 当前处置 |
| --- | --- | --- | --- |
| Codex 认证未完成 | **用户专属步骤**（非本仓可闭环） | TD-005（部分） | 保留 `Not logged in` 事实，不降级为「不可用」或「已支持」；Hermes 已足以覆盖 TD-001 的验收 |
| main 分支保护未生效 | **外部能力阻塞**（登记表归属词） | TD-026 | 需维护者操作 GitHub 仓库设置；本仓代码侧无锚点 |
| Windows 无 `/proc/self/fd` | 平台限制 | TD-018 | 预期以「已知限制」收口，但**必须显式登记进正式文档** |
| ADR 证据例外 83 条 | 待核验 | TD-021 | `expiry=2027-06-30`；到期前须重新核验，不得默认沿用 |
| HERMES `--yolo` 关闭审批 | 证据语义限制 | TD-001, TD-005 | 证据轨迹须记录该开关取值，否则「无审批」不可区分 |
| T1 描述与代码不符（REM-R1-F02） | 证据链风险 | TD-006 | 复核以代码为准逐条更正；不自行改写历史复核报告 |

---

## 13. 变更记录

| 版本 | 日期 | 变更 | 依据 |
| --- | --- | --- | --- |
| R1.1 | 2026-12-26 | 实施首轮整改并记录实测结果：(1) **ABE-TD-024 部分完成** —— `cargo fmt --all` 修复 `crates/abe-conformance/src/test_support.rs:52`，`python3 -m unittest discover -s scripts/tests` 由 1 项 FAIL 恢复为 **85 项全绿**；原生 Windows `cargo clippy --workspace --all-targets --locked -- -D warnings` 实测 **exit 101**（REM-R1-F06），经 `#[cfg_attr(not(target_os = "linux"), allow(unused_variables))]` + 常量 cfg 化修复后 **exit 0**。(2) **ABE-TD-001/002/004 实施** —— 新增 Hermes 真实 Runtime 适配器（`crates/abe-cli/src/runtime_hermes.rs`）、采集工具（`crates/abe-cli/src/bin/abe-hermes-capture.rs`）与真实 runtime E2E（`crates/abe-cli/tests/hermes_real_runtime.rs`）；真实会话夹具 `fixtures/runtime/hermes/stream-2026-12-26-001.jsonl`（2 次工具调用，sha256 `074a8e4d…c5`）；**live 路径实测通过**（`ABE_HERMES_LIVE=1`，17.05s，真实 session id，provenance 链 `Verified`）；全量测试 897 → **909 passed / 0 failed**。(3) **REM-R1-F05** —— ABE-ENG-001 §5 冻结 22 crate 且无第三方 Runtime 适配器槽位，适配器因此落在 `abe-cli`（L7），**不改**任何冻结常量；提升为独立 L4 crate 需 ADR + 规范修订。(4) 修正本计划 §11 与 §10.1 中的 `cargo fmt -a`（**非法命令**，正确写法为 `--all`）。**独立复核已发起（ABE-REV-020），尚未裁定** | `crates/abe-cli/src/runtime_hermes.rs`、`crates/abe-cli/tests/hermes_real_runtime.rs`、`crates/abe-storage/src/sqlite_index.rs:77`/`:87`、`crates/abe-storage/tests/confinement_boundaries.rs:35`/`:39`；实测：Linux 全量 909/0、Linux clippy exit 0、原生 Windows clippy 101→0、原生 Windows `abe-storage` exit 0（junction 5/5）、`scripts/tests` 85 项全绿、四门禁 PASS；依据：REM-R1-F01/F05/F06 |
| R1.0 | 2026-12-26 | 建立整改执行基线：28 项任务（TD-001 ~ TD-028）含依赖 / 验收条件 / 证据要求；G1–G8 量化退出条件；任务状态阶梯与登记表词表对齐（否决 `INDEPENDENTLY_REVIEWED` 独立档位）；登记 4 条本轮实测发现（REM-R1-F01 ~ F04）；给出立即可执行的 6 步 | `docs/reviews/ABE-REV-019-INDEPENDENT-REVIEW_R1.0.md`；`docs/architecture/assurance-gaps.md` R1.25；本机实测（897/0、三门禁 PASS、fmt 失败、Hermes 真实调用可用、Windows `cmd.exe` 路径可用） |
