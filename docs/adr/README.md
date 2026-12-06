# ABE 架构决策记录（ADR）

本目录记录 ABE 项目的架构决策（ADR）。ADR 编号与 ABE-ENG-001 §16 的
决策清单对应；已实现并评审通过的 ADR 是下游实现的判据来源。

## 状态说明

| 状态 | 含义 | 是否可作为实现判据 |
| --- | --- | --- |
| `Proposed` | 已提出，尚未评审 | 否 |
| `Under Review` | 评审材料已成文，**等待人工评审人签署** | 否（签署前一律不得作为判据） |
| `Accepted` | 已通过评审并由评审人签署 | 是 |
| `Rejected` | 评审后拒绝 | 否（不得据以实现） |
| `Superseded` | 已被后续 ADR 取代 | 否（以取代者为准） |

**签署规则**：`结论 / 评审人 / 日期` 三栏必须由真人填写。
Agent 只能整理评审材料与结论**建议**，不得代签；未签署的 ADR 保持
`Under Review`。若实现已先于评审落地，必须在评审时显式确认该事实。

## 索引

| ADR | 主题 | 状态 | 评审记录 |
| --- | --- | --- | --- |
| [ABE-ADR-001](ABE-ADR-001-canonical-ir-authority.md) | Canonical IR 权威性 | `Accepted` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-002](ABE-ADR-002-modular-monolith.md) | 模块化单体或微服务 | `Accepted` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-003](ABE-ADR-003-project-storage.md) | 项目存储 | `Accepted` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-004](ABE-ADR-004-model-exchange-format.md) | 模型交换格式 | `Accepted` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-005](ABE-ADR-005-backend-plugin-boundary.md) | Backend 插件边界 | `Accepted` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-006](ABE-ADR-006-formal-tool-execution.md) | 形式化工具运行方式 | `Accepted` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-007](ABE-ADR-007-runtime-contract-responsibility.md) | Runtime Contract 责任 | `Accepted` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-008](ABE-ADR-008-evidence-trust-model.md) | Evidence 信任模型 | `Accepted` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-009](ABE-ADR-009-conformance-four-state.md) | Conformance 四态 | `Accepted` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-010](ABE-ADR-010-mcp-interface-priority.md) | MCP 接口优先级 | `Accepted` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-011](ABE-ADR-011-native-formats-and-derived-visualization.md) | 原生格式为权威产物，可视化为派生视图 | `Accepted` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-012](ABE-ADR-012-frontend-visualization-workspace.md) | 前端 / 可视化工作台的引入决策 | `Accepted` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-013](ABE-ADR-013-action-constraint-state-derivation.md) | `action_constraints.allowed_in_states` 的推导口径 | `Accepted` | 已签署（2026-12-06，BryanTianjx；实现先于评审落地，已在签署时追认，见 ADR §6.4） |

> §16 清单为 ADR-001..010；ADR-011 是本仓库在 §16 之外顺延新增的第一条，
> ADR-012 是顺延的第二条，ADR-013 是顺延的第三条（见「编号约定」）。

## 评审签署登记表

以下三栏由**人工评审人**填写。填写后需同步各 ADR 正文的状态行与
「评审记录 → 签署」，再更新上方索引的状态列。Agent 不得代填。

> 本表已于 2026-11-29 由维护者 BryanTianjx 签署定稿。签署依据与授权来源
> 逐份记录在各 ADR 的「签署来源与授权依据」小节；结论口径逐份取自该 ADR
> 自己的「结论建议」节，其中 ADR-006 附隔离手段注记、ADR-008 与 ADR-009
> 附整改条件、ADR-012 附评审人裁定条件（规范滞后按「ADR 先行」处理并登记
> ENG-001 R1.1 修订待办；不采纳 Tauri 的 VIS-001 §5.1 偏差已获确认）。

| ADR | 结论（Accepted / Rejected） | 评审人署名 | 日期 |
| --- | --- | --- | --- |
| ABE-ADR-001 | Accepted | BryanTianjx | 2026-11-29 |
| ABE-ADR-002 | Accepted | BryanTianjx | 2026-11-29 |
| ABE-ADR-003 | Accepted | BryanTianjx | 2026-11-29 |
| ABE-ADR-004 | Accepted | BryanTianjx | 2026-11-29 |
| ABE-ADR-005 | Accepted | BryanTianjx | 2026-11-29 |
| ABE-ADR-006 | Accepted（附隔离手段注记） | BryanTianjx | 2026-11-29 |
| ABE-ADR-007 | Accepted | BryanTianjx | 2026-11-29 |
| ABE-ADR-008 | Accepted（附整改条件：GAP-EV-01/02） | BryanTianjx | 2026-11-29 |
| ABE-ADR-009 | Accepted（附整改条件：`INCONCLUSIVE` 不可达） | BryanTianjx | 2026-11-29 |
| ABE-ADR-010 | Accepted | BryanTianjx | 2026-11-29 |
| ABE-ADR-011 | Accepted | BryanTianjx | 2026-11-29 |
| ABE-ADR-012 | Accepted（附评审人裁定条件） | BryanTianjx | 2026-11-29 |
| ABE-ADR-013 | Accepted（附遗留待办，见 ADR §7） | BryanTianjx | 2026-12-06 |

## 治理文档

| 文档 | 内容 | 状态 |
| --- | --- | --- |
| [证据策略](../architecture/evidence-policy.md) | 证据等级、来源分级、完整性校验、完成判定边界 | 生效 |
| [依赖方向约束](../architecture/dependency-direction.md) | 依赖只指向同层或更低层；分层表 + 架构测试强制；门禁与依赖视图同源 | 生效 |
| [版本兼容与迁移策略](../architecture/versioning-and-migration-policy.md) | 八类版本对象的独立演进规则、执行期版本固定、迁移报告要求 | 生效 |
| [ABE-ENG-001 R1.1 修订登记](../architecture/ABE-ENG-001-R1.1-revision-register.md) | 由 ABE-ADR-012 触发的规范修订登记：§5 / §6 / §14 / §18 四处条款的修订前后对照、处置方式、生效边界（R1.0 PDF 不改写）与完成判据；标识 `ABE-ENG-001-R1.1-REG` | 登记完成（R1.1 正文未修订） |

## 配套规范

| 规范 | 内容 | 状态 |
| --- | --- | --- |
| [ABE-VIS-001](../specifications/ABE-VIS-001_Visualization_Subsystem_Architecture_R1.0.md) | 可视化子系统总体设计方案 R1.0 | 设计基线 |

## 编号约定

ADR 编号与 ENG-001 §16 的清单一致；§16 之外新增的决策顺延编号，
并在本文档索引中登记。ADR-011 即为 §16 之外的第一条顺延决策，
ADR-012 为第二条顺延决策（前端 / 可视化工作台的引入，见
[ABE-ADR-012](ABE-ADR-012-frontend-visualization-workspace.md)），
ADR-013 为第三条顺延决策（`allowed_in_states` 推导口径，见
[ABE-ADR-013](ABE-ADR-013-action-constraint-state-derivation.md)）。
