---
文档类型：结构化发现表（派生索引）
来源：docs/reviews/ABE-REV-019-INDEPENDENT-REVIEW_R1.0.md（独立复核 R1.0，冻结基线 52dc1c4）
本表建立日期：2026-12-26
对应执行基线：docs/assurance/remediation/ABE-REMEDIATION-PLAN-R1.md
---

# REV-019 发现表（派生索引）

## 0. 本表的性质

本表**不是**新的审计结论，而是把 REV-019 复核报告的判定，**逐条落到**
（a）登记表的具体行、（b）GitHub Issue、（c）本阶段的 28 项整改任务。

判定词表沿用 REV-019 §3 的四类判定，**四类均非「已修复」**：

```plaintext
CONFIRMED | NOT REPRODUCED | DESIGN GAP | INSUFFICIENT EVIDENCE
```

按登记表 §7 规则 1 与 §7 规则 6：整改方**不得**自行把任何条目升级为 `VERIFIED` / `已闭环`；
升级必须有独立于实现方的复核产物，并写明被复核的 commit sha。

## 1. Issue 判定 → 登记表行 → 整改任务

| Issue | 判定（REV-019 §3） | 登记表行（来源锚点） | 对应整改任务 |
| --- | --- | --- | --- |
| #111 冻结基线并执行独立复核 | `CONFIRMED` | 无独立登记行；对应登记表 §4「登记表同步状态」 | ABE-TD-023（维护者签署）、ABE-TD-027（双仓库核对）、ABE-TD-028（工作区检查） |
| #112 Evidence Trust 与消费者验证 | `DESIGN GAP`（T1 已整改，待独立复核） | `docs/audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md` §12 **ABE-002**；`docs/audits/ABE-AUD-002_全面工程审计与整改基线_R1.0.md` §4 **ABE-AUD-002-F02**；`docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F04** / **AUD3-F05**；`docs/audits/ABE-AUD-004_Full_Engineering_Audit_R1.0.md` §5 **AUD4-F08**；`docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md` §5 **AUD5-F04** | ABE-TD-006 ~ ABE-TD-009 |
| #113 Provenance chain 与真实 Runtime E2E | `INSUFFICIENT EVIDENCE`（**唯一未关闭 P0**） | `docs/audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md` §12 **ABE-009**；`docs/audits/ABE-AUD-002_全面工程审计与整改基线_R1.0.md` §4 **ABE-AUD-002-F07**；`docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F13**；`docs/audits/ABE-AUD-004_Full_Engineering_Audit_R1.0.md` §5 **AUD4-F09**；`docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md` §5 **AUD5-F11** | ABE-TD-001 ~ ABE-TD-005 |
| #114 Durable Execution 崩溃一致性与幂等恢复 | `DESIGN GAP`（T2 已整改，待独立复核） | `docs/audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md` §12 **ABE-007**；`docs/audits/ABE-AUD-002_全面工程审计与整改基线_R1.0.md` §4 **ABE-AUD-002-F06**；`docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F06** | ABE-TD-010 ~ ABE-TD-014 |
| #115 Storage 路径约束与 TOCTOU | `DESIGN GAP`（T3 Linux 已整改，Windows 待实跑） | `docs/audits/ABE-AUD-002_全面工程审计与整改基线_R1.0.md` §4 **ABE-AUD-002-F08**；`docs/audits/ABE-AUD-003_全面工程审计与整改基线_R1.0.md` §3 **AUD3-F11** / **AUD3-F12**；`docs/audits/ABE-AUD-004_Full_Engineering_Audit_R1.0.md` §5 **AUD4-F05** / **AUD4-F06**；`docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md` §5 **AUD5-F03** | ABE-TD-015 ~ ABE-TD-018 |
| #116 SBOM / License / 形式化保证发布门禁 fail-closed | `DESIGN GAP`（T4 已整改，待独立复核） | `docs/audits/ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md` §12 **ABE-010** / **ABE-012**；`docs/audits/ABE-AUD-002_全面工程审计与整改基线_R1.0.md` §4 **ABE-AUD-002-F10**；`docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md` §5 **AUD5-F06** / **AUD5-F09** / **AUD5-F10** | ABE-TD-019 ~ ABE-TD-023 |

> 表中每条登记表行的**当前状态与归属**以 `docs/architecture/assurance-gaps.md`（当前 R1.25）为准，本表不复制其状态列。

## 2. 各 Issue 的「关闭所需」条件

| Issue | REV-019 §3 记载的关闭所需 | 本阶段对应产出 |
| --- | --- | --- |
| #111 | 维护者签署 | 闭环报告签署段 + 复核报告登记进 `docs/reviews/README.md` 清单 |
| #112 | 独立复核报告 + 密码学路径取证 | `ABE-EVIDENCE-TRUST-REVIEW-R1`（P1 工作包证据区） |
| #113 | 真实第三方 Runtime E2E 套件 | `ABE-RUNTIME-INTEGRATION-E2E-REPORT` + 可重复执行的 E2E 测试集 |
| #114 | 故障注入复跑 + 规范成文 | `ABE-DURABLE-EXECUTION-VERIFICATION-REPORT` + exactly-once / at-least-once 规范条文 |
| #115 | Windows 原生负向复跑证据 | `ABE-WINDOWS-STORAGE-SAFETY-REPORT` |
| #116 | 发布清单格式逐项验证 | `ABE-RELEASE-ASSURANCE-REPORT` |

## 3. 判定词与门禁的对应关系

```mermaid
flowchart LR
    subgraph REV["REV-019 判定"]
        D1["DESIGN GAP<br/>#112 / #114 / #115 / #116"]
        D2["INSUFFICIENT EVIDENCE<br/>#113"]
        D3["CONFIRMED<br/>#111"]
    end

    subgraph REG["登记表状态上限"]
        R1["IMPLEMENTED + 待重新验证<br/>整改已落地但无独立复核"]
        R2["OPEN + 外部能力阻塞<br/>依赖真实 Runtime / Windows / 仓库设置"]
        R3["复核产物已交付<br/>等维护者签署"]
    end

    subgraph NEXT["本阶段任务"]
        T1["P1 Evidence Trust<br/>ABE-TD-006 ~ 009"]
        T2["P2 Durable Execution<br/>ABE-TD-010 ~ 014"]
        T3["P3 Storage Safety<br/>ABE-TD-015 ~ 018"]
        T4["P4 Release Assurance<br/>ABE-TD-019 ~ 023"]
        T5["P0 Runtime Integration<br/>ABE-TD-001 ~ 005"]
        T6["P5 CI & Governance<br/>ABE-TD-024 ~ 028"]
    end

    D1 --> R1
    D2 --> R2
    D3 --> R3
    R1 --> T1
    R1 --> T2
    R1 --> T3
    R1 --> T4
    R2 --> T5
    R3 --> T6
```

## 4. 本表不重复的内容

- **不复述 REV-019 的验证方法与实测数字** → 见权威副本 §1.2 / §2。
- **不复述每条登记表行的证据锚点与状态** → 见 `docs/architecture/assurance-gaps.md` §4。
- **不复述复核独立性规则** → 见 `docs/reviews/README.md`。
- **不复述任务验收条件** → 见 `docs/assurance/remediation/ABE-REMEDIATION-PLAN-R1.md`。
