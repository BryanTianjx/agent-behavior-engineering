# ABE 架构决策记录（ADR）

本目录记录 ABE 项目的架构决策（ADR）。ADR 编号与 ABE-ENG-001 §16 的
决策清单对应；已实现并评审通过的 ADR 是下游实现的判据来源。

## 状态说明

- `Proposed`：待评审，尚未作为实现判据。
- `Accepted`：已通过评审，构成实现约束。
- `Superseded`：已被后续 ADR 取代。

## 索引

| ADR | 主题 | 状态 |
| --- | --- | --- |
| [ABE-ADR-001](ABE-ADR-001-canonical-ir-authority.md) | Canonical IR 权威性 | 待补充（源自 ENG-001 §16） |
| [ABE-ADR-002](ABE-ADR-002-modular-monolith.md) | 模块化单体或微服务 | 待补充（源自 ENG-001 §16） |
| [ABE-ADR-003](ABE-ADR-003-project-storage.md) | 项目存储 | 待补充（源自 ENG-001 §16） |
| [ABE-ADR-004](ABE-ADR-004-model-exchange-format.md) | 模型交换格式 | 待补充（源自 ENG-001 §16） |
| [ABE-ADR-005](ABE-ADR-005-backend-plugin-boundary.md) | Backend 插件边界 | 待补充（源自 ENG-001 §16） |
| [ABE-ADR-006](ABE-ADR-006-formal-tool-execution.md) | 形式化工具运行方式 | 待补充（源自 ENG-001 §16） |
| [ABE-ADR-007](ABE-ADR-007-runtime-contract-responsibility.md) | Runtime Contract 责任 | 待补充（源自 ENG-001 §16） |
| [ABE-ADR-008](ABE-ADR-008-evidence-trust-model.md) | Evidence 信任模型 | 待补充（源自 ENG-001 §16） |
| [ABE-ADR-009](ABE-ADR-009-conformance-four-state.md) | Conformance 四态 | 待补充（源自 ENG-001 §16） |
| [ABE-ADR-010](ABE-ADR-010-mcp-interface-priority.md) | MCP 接口优先级 | 待补充（源自 ENG-001 §16） |
| [ABE-ADR-011](ABE-ADR-011-native-formats-and-derived-visualization.md) | 原生格式为权威产物，可视化为派生视图 | Proposed |

## 配套规范

| 规范 | 内容 | 状态 |
| --- | --- | --- |
| [ABE-VIS-001](../specifications/ABE-VIS-001_Visualization_Subsystem_Architecture_R1.0.md) | 可视化子系统总体设计方案 R1.0 | 设计基线 |

## 编号约定

ADR 编号与 ENG-001 §16 的清单一致；§16 之外新增的决策顺延编号，
并在本文档索引中登记。
