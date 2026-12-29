# 工程审计报告索引

本目录保存 ABE 仓库的正式工程审计报告、审计发现和整改基线。审计报告记录各自的代码 commit 与 CI 证据；较新的报告不会覆盖或改写历史审计基线。

| 审计编号 | 报告 | 基线 / 主题 | 状态 |
|---|---|---|---|
| ABE-AUD-001 | [ABE-AUD-001 Agent Behavior Engineering Audit R1.0](./ABE-AUD-001-agent-behavior-engineering-audit-report-r1.0.md) | 初始架构与工程审计 | 历史 |
| ABE-AUD-002 | [ABE-AUD-002 全面工程审计与整改基线 R1.0](./ABE-AUD-002_全面工程审计与整改基线_R1.0.md) | 早期工程审计与整改 | 历史 |
| ABE-AUD-003 | [ABE-AUD-003 全面工程审计与整改基线 R1.0](./ABE-AUD-003_全面工程审计与整改基线_R1.0.md) | Runtime / Evidence / CI / Storage 专项扩展审计 | 历史基线 |
| ABE-AUD-004 | [ABE-AUD-004 Full Engineering Audit R1.0](./ABE-AUD-004_Full_Engineering_Audit_R1.0.md) | main @ `4e8f8fae0bd4087176eadca7ba2cc94f5d88d918` | 历史基线 |
| ABE-AUD-005 | [ABE-AUD-005 Full Engineering Audit R1.0](./ABE-AUD-005_Full_Engineering_Audit_R1.0.md) | main @ `506146941cf7342706c75caee1da08c8fd1c9550` | 历史基线（被 ABE-AUD-006 取代） |
| ABE-AUD-006 | [ABE-AUD-006 全面工程与安全审计 R1.0](./ABE-AUD-006_Full_Engineering_Audit_R1.0.md) | main @ `a808e9caa16bd91263b484af10e6f89a95f4f92a` | 历史基线（被 ABE-AUD-007 取代） |
| ABE-AUD-007 | [ABE-AUD-007 独立技术审计 R1.0](./ABE-AUD-007_Independent_Technical_Audit_R1.0.md) | main @ `31c9e130750b2e37fa87240dbc19d6b47a0e10b0` | **最新审计；NOT READY FOR PRODUCTION；整改开放** |

> ABE-AUD-007 的逐条整改响应登记见
> [`docs/assurance/remediation/ABE-REMEDIATION-AUDIT-R2-RESPONSE.md`](../assurance/remediation/ABE-REMEDIATION-AUDIT-R2-RESPONSE.md)；
> 整改状态以 [`docs/assurance/remediation/ABE-REMEDIATION-TRACKER-R1.md`](../assurance/remediation/ABE-REMEDIATION-TRACKER-R1.md) 为唯一实时来源。

## 审计治理规则

1. 每份报告必须记录审计时的 main commit SHA；不能把历史报告中的行号或 CI 结论直接视为当前事实。
2. 新报告应复核既有 Issues，并明确标记为新发现、历史遗留、已修复、回归或待验证风险。
3. 既有 Issue 已覆盖同一整改范围时，优先补充证据，不创建重复 Issue。
4. CI job 的 `skipped`、`not run`、`warning-only` 不得记为 PASS。
5. 报告中的安全风险必须区分已复现漏洞、确认的实现缺口和待验证风险。
6. 审计分支不自动合并；PR、merge、release 和 Issue 关闭均由维护者显式授权。
