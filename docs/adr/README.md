# ABE 架构决策记录（ADR）

本目录记录 ABE 项目的架构决策（ADR）。ADR 编号与 ABE-ENG-001 §16 的
决策清单对应；已实现并评审通过的 ADR 是下游实现的判据来源。

## 状态说明

每个 ADR 的生命周期经过六个状态，必须按顺序推进，不可跳跃：

| 状态 | 含义 | 是否可作为实现判据 | 必须携带的证据 |
| --- | --- | --- | --- |
| `Proposed` | 已提出，尚未评审 | 否 | 无 |
| `Under Review` | 评审材料已成文，**等待人工评审人签署** | 否（签署前一律不得作为判据） | 评审材料（背景/评估/决策/后果/实施状态） |
| `Accepted` | 已通过评审并由评审人签署 | 是 | 评审记录（结论 / 评审人 / 日期） |
| `Implemented` | 决策已落地到代码（代码路径、提交哈希已登记） | 是（仅代码层面） | `code_path` + `commit` |
| `Tested` | 已有对应测试并通过（测试路径、CI 运行已登记） | 是（仅测试层面） | `test_path` + `ci_run` |
| `Verified` | 已有独立验证报告（验证报告路径、验证结论） | 是（验收层面） | `verification_report` |
| `Released` | 已随发行版本交付（发行版本号、发行说明） | 是（发布层面） | `release`（版本号 + 发行说明链接） |
| `Superseded` | 已被后续 ADR 取代 | 否（以取代者为准） | `superseded_by`（取代者 ADR 编号） |

状态转换必须按顺序进行：
`Proposed → Under Review → Accepted → Implemented → Tested → Verified → Released`，
不可跳级；`Accepted` 可直接转 `Superseded`（被更早的决策取代）；
任一状态进入 `Superseded` 后不得再回到其他活跃状态。

## 证据字段说明

每个 ADR 的「实施状态」表应在每一行携带以下字段：

| 字段 | 含义 | 示例 |
| --- | --- | --- |
| `code_path` | 实现该决策的代码文件路径（相对仓库根） | `crates/abe-ir/src/package.rs` |
| `commit` | 实现该决策的提交哈希（短哈希或完整哈希） | `1949cf8c` |
| `test_path` | 验证该决策的测试文件路径 | `crates/abe-ir/tests/package.rs` |
| `ci_run` | CI 验证该决策的作业/运行引用 | `.github/workflows/ci.yml#quality` |
| `verification_report` | 独立验证报告路径（如 QA 审计、安全扫描） | `docs/audits/ABE-AUD-002_...md` |
| `release` | 随发行版本交付的版本号 + 发行说明链接 | `v0.1.0` / `CHANGELOG.md#v0.1.0` |
| `issue` | 关联的 GitHub issue 编号 | `#22` |
| `milestone` | 关联的里程碑 | `ABE-AUD-002 R1.0` |
| `superseded_by` | 取代本 ADR 的后续 ADR 编号 | `ABE-ADR-013` |

**规则**：`Implemented` 行必须携带 `code_path` + `commit`；`Tested` 行必须携带 `test_path` + `ci_run`；`Verified` 行必须携带 `verification_report`；`Released` 行必须携带 `release`。缺少对应证据字段的状态行视为**未达成**，CI 门禁将拒绝。

## 签署规则

`结论 / 评审人 / 日期` 三栏必须由真人填写。
Agent 只能整理评审材料与结论**建议**，不得代签；未签署的 ADR 保持
`Under Review`。若实现已先于评审落地，必须在评审时显式确认该事实。

## 索引

| ADR | 主题 | 生命周期状态 | 实施证据 | 评审记录 |
| --- | --- | --- | --- | --- |
| [ABE-ADR-001](ABE-ADR-001-canonical-ir-authority.md) | Canonical IR 权威性 | `Implemented` | `code_path=crates/abe-ir/src/package.rs, commit=1949cf8c, test_path=crates/abe-ir/tests/architecture.rs, ci_run=.github/workflows/ci.yml#quality, release=v0.1.0` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-002](ABE-ADR-002-modular-monolith.md) | 模块化单体或微服务 | `Implemented` | `code_path=crates/, commit=1949cf8c, test_path=crates/abe-core/tests/architecture.rs, ci_run=.github/workflows/ci.yml#quality, release=v0.1.0` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-003](ABE-ADR-003-project-storage.md) | 项目存储 | `Implemented` | `code_path=crates/abe-storage/src/file_store.rs, commit=1949cf8c, test_path=crates/abe-storage/tests/, ci_run=.github/workflows/ci.yml#quality, release=v0.1.0` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-004](ABE-ADR-004-model-exchange-format.md) | 模型交换格式 | `Implemented` | `code_path=crates/abe-transform/src/, commit=1949cf8c, test_path=crates/abe-transform/tests/, ci_run=.github/workflows/ci.yml#quality, release=v0.1.0` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-005](ABE-ADR-005-backend-plugin-boundary.md) | Backend 插件边界 | `Implemented` | `code_path=crates/abe-backend-*/src/, commit=1949cf8c, test_path=crates/abe-backend-*/tests/, ci_run=.github/workflows/ci.yml#quality, release=v0.1.0` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-006](ABE-ADR-006-formal-tool-execution.md) | 形式化工具运行方式 | `Implemented` | `code_path=crates/abe-formal-*/src/, commit=1949cf8c, test_path=crates/abe-formal-*/tests/, ci_run=.github/workflows/ci.yml#quality, release=v0.1.0` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-007](ABE-ADR-007-runtime-contract-responsibility.md) | Runtime Contract 责任 | `Implemented` | `code_path=crates/abe-contract/src/contract.rs, commit=1949cf8c, test_path=crates/abe-contract/tests/, ci_run=.github/workflows/ci.yml#quality, release=v0.1.0` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-008](ABE-ADR-008-evidence-trust-model.md) | Evidence 信任模型 | `Implemented` | `code_path=crates/abe-evidence/src/, commit=1949cf8c, test_path=crates/abe-evidence/tests/, ci_run=.github/workflows/ci.yml#quality, release=v0.1.0` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-009](ABE-ADR-009-conformance-four-state.md) | Conformance 四态 | `Tested` | `code_path=crates/abe-conformance/src/report.rs, commit=1949cf8c, test_path=crates/abe-conformance/tests/negative_trajectories.rs, ci_run=.github/workflows/ci.yml#quality, release=v0.1.0` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-010](ABE-ADR-010-mcp-interface-priority.md) | MCP 接口优先级 | `Implemented` | `code_path=crates/abe-cli/src/main.rs, commit=1949cf8c, test_path=crates/abe-cli/tests/, ci_run=.github/workflows/ci.yml#quality, release=v0.1.0` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-011](ABE-ADR-011-native-formats-and-derived-visualization.md) | 原生格式为权威产物，可视化为派生视图 | `Implemented` | `code_path=crates/abe-ir/src/package.rs, commit=1949cf8c, test_path=crates/abe-ir/tests/, ci_run=.github/workflows/ci.yml#quality, release=v0.1.0` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-012](ABE-ADR-012-frontend-visualization-workspace.md) | 前端 / 可视化工作台的引入决策 | `Implemented` | `code_path=crates/abe-cli/src/, commit=1949cf8c, test_path=crates/abe-cli/tests/, ci_run=.github/workflows/ci.yml#quality, release=v0.1.0` | 已签署（2026-11-29，BryanTianjx） |
| [ABE-ADR-013](ABE-ADR-013-action-constraint-state-derivation.md) | `action_constraints.allowed_in_states` 的推导口径 | `Implemented` | `code_path=crates/abe-conformance/src/report.rs, commit=1949cf8c, test_path=crates/abe-conformance/tests/reference_runtime_poc.rs, ci_run=.github/workflows/ci.yml#quality, release=v0.1.0` | 已签署（2026-12-06，BryanTianjx；实现先于评审落地，已在签署时追认，见 ADR §6.4） |
| [ABE-ADR-014](ABE-ADR-014-web-tui-visualization-architecture.md) | TUI-only 可视化交互架构 | `Accepted` | 当前阶段范围决策；尚无 TUI 实现证据 | 维护者明确决策（2026-12-26） |
| [ABE-ADR-015](ABE-ADR-015-native-model-artifact-readonly-preview.md) | 原生模型工件只读预览方案与安全边界 | `Proposed` | — | — |
| [ABE-ADR-016](ABE-ADR-016-wsl2-development-and-deployment.md) | WSL2 开发与本地部署环境基线 | `Accepted` | 环境范围决策；实施与验证证据待逐项建立 | 维护者明确决策（2026-12-26） |

> §16 清单为 ADR-001..010；ADR-011 是本仓库在 §16 之外顺延新增的第一条，
> ADR-012 是顺延的第二条，ADR-013 是顺延的第三条，ADR-014 是顺延的第四条（TUI-only 可视化交互架构），
> ADR-015 是顺延的第五条（原生模型工件只读预览方案），ADR-016 是顺延的第六条（WSL2 开发与本地部署环境基线）。

## 评审签署登记表

以下三栏由**人工评审人**填写。填写后需同步各 ADR 正文的状态行与
「评审记录 → 签署」，再更新上方索引的状态列。Agent 不得代填。

> 本表中既有 ADR 签署记录保持原样；ADR-014 属维护者明确决策（2026-12-26），不属于既有签署批次。签署依据与授权来源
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
| ABE-ADR-009 | Accepted（附整改条件：`INCONCLUSIVE` 不可达 —— 整改条件已于 `787700e` 闭环，见 ADR §5「`INCONCLUSIVE` 产生路径」行与 §6 整改闭环注记） | BryanTianjx | 2026-11-29 |
| ABE-ADR-010 | Accepted | BryanTianjx | 2026-11-29 |
| ABE-ADR-011 | Accepted | BryanTianjx | 2026-11-29 |
| ABE-ADR-012 | Accepted（附评审人裁定条件） | BryanTianjx | 2026-11-29 |
| ABE-ADR-013 | Accepted（附遗留待办，见 ADR §7） | BryanTianjx | 2026-12-06 |
| ABE-ADR-014 | Accepted | BryanTianjx | 2026-12-26 |

## 治理文档

| 文档 | 内容 | 状态 |
| --- | --- | --- |
| [证据策略](../architecture/evidence-policy.md) | 证据等级、来源分级、完整性校验、完成判定边界 | 生效 |
| [依赖方向约束](../architecture/dependency-direction.md) | 依赖只指向同层或更低层；分层表 + 架构测试强制；门禁与依赖视图同源 | 生效 |
| [版本兼容与迁移策略](../architecture/versioning-and-migration-policy.md) | 八类版本对象的独立演进规则、执行期版本固定、迁移报告要求 | 生效 |
| [ABE-ENG-001 R1.1 修订登记](../architecture/ABE-ENG-001-R1.1-revision-register.md) | 由 ABE-ADR-012 触发的规范修订登记：§5 / §6 / §14 / §18 四处条款的修订前后对照、处置方式、生效边界（R1.0 PDF 不改写）与完成判据；标识 `ABE-ENG-001-R1.1-REG` | 登记完成（R1.1 正文未修订） |
| [ABE-DES-001 设计原则与架构边界](../architecture/ABE-DES-001_Design-Principles-and-Architectural-Boundaries_R1.0.md) | 汇总 Canonical IR、Runtime 边界、Enforcement、Evidence Trust、Provenance、Fail-Closed 与 Conformance 判据；不替代上位规范或 ADR | 补充性设计基线（待评审） |
| [独立复核记录集](../reviews/README.md) | 独立复核产物归档：ABE-REV-012-F03（Linux PASS / Windows 未执行）、AUD5-F02/F09 首轮、AUD5-F09 R2（PASS）；含原件缺失与 sha256 记录 | 生效（R1.16 入库） |

## 设计原则评审

| 文档 | 结论 | 状态 |
|---|---|---|
| [ABE-DES-001 Architecture Review R1.0](../reviews/ABE-DES-001_Architecture-Review_R1.0.md) | P03 / P05 原则与 ADR 一致但仅参考 Runtime 实现；P06 / P07 目标原则成立、实现仍有审计缺口 | Conditional Acceptance 技术建议；待维护者签署 |

> 该评审记录不改变 ABE-ADR-007 / 008 / 009 的签署状态，不关闭 ABE-AUD-003 Issue，也不构成对 P06 / P07 实现完成的确认。

## 配套规范

| 规范 | 内容 | 状态 |
| --- | --- | --- |
| [ABE-VIS-001](../specifications/ABE-VIS-001_Visualization_Subsystem_Architecture_R1.0.md) | 可视化子系统总体设计方案 R1.0 | 历史设计基线；§5.1 技术栈建议由 ADR-014 / VIS-005 取代 |
| [ABE-VIS-005](../specifications/ABE-VIS-005_Web_TUI_Visualization_Architecture_R1.0.md) | Web UI + TUI 双入口历史提案；已被 ADR-014 TUI-only 决策取代 | Superseded / Historical |

## 编号约定

ADR 编号与 ENG-001 §16 的清单一致；§16 之外新增的决策顺延编号，
并在本文档索引中登记。ADR-011 即为 §16 之外的第一条顺延决策，
ADR-012 为第二条顺延决策（前端 / 可视化工作台的引入，见
[ABE-ADR-012](ABE-ADR-012-frontend-visualization-workspace.md)），
ADR-013 为第三条顺延决策（`allowed_in_states` 推导口径，见
[ABE-ADR-013](ABE-ADR-013-action-constraint-state-derivation.md)），
ADR-014 为第四条顺延决策（TUI-only 可视化交互架构，见
[ABE-ADR-014](ABE-ADR-014-web-tui-visualization-architecture.md)），
ADR-015 为第五条顺延决策（原生模型工件只读预览方案，见
[ABE-ADR-015](ABE-ADR-015-native-model-artifact-readonly-preview.md)）。

## 自动化门禁

CI 运行 `docs/guides/adr-consistency-check.sh`（或等价 Rust 检查）对所有
ADR 文件执行以下校验，失败即阻断合并：

1. **状态合法性**：`§5 实施状态` 表中每行的状态字段必须属于上述六种合法状态。
2. **证据完备性**：`Implemented` 行必须携带 `code_path` + `commit`；`Tested` 行必须携带 `test_path` + `ci_run`；`Verified` 行必须携带 `verification_report`；`Released` 行必须携带 `release`。
3. **代码路径存在**：`Implemented` 行声明的 `code_path` 必须在仓库中存在。
4. **测试路径存在**：`Tested` 行声明的 `test_path` 必须在仓库中存在。
5. **被替代不可再当前**：状态为 `Superseded` 的 ADR，其 `§5 实施状态` 不得再出现 `Implemented`/`Tested`/`Verified`/`Released` 行，且必须携带 `superseded_by` 字段。
6. **索引一致性**：`docs/adr/README.md` 索引表中的状态列必须与各 ADR 正文 `§5 实施状态` 表中的最高状态一致。
