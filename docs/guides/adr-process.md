# ADR 流程

## 何时必须写 ADR

以下改动**必须**先写 ADR 并评审通过，再动代码：

- 新增 / 删除 / 重命名 crate，或调整 crate 之间的依赖方向；
- 变更 Canonical IR 的核心语义字段或 Schema 版本策略；
- 新增或替换 Backend / Verifier / 可视化后端；
- 变更映射类型、语义损失记录方式或验证分层；
- 变更 Runtime Contract、Evidence 或 Conformance 的判定规则；
- 引入新的外部工具依赖或改变其隔离方式。

## ADR 必备内容

1. **背景** —— 触发该决策的问题与约束，附依据条款。
2. **评估** —— 逐条列出候选方案，以及每个方案**与既有基线的冲突点**。
3. **决策** —— 可执行的判据，不是散文描述。
4. **后果** —— 正面收益、代价、以及引入的风险与缓解手段。
5. **实施状态** —— 哪些已落地、哪些延后、延后到哪个版本；每一行必须携带代码路径、提交哈希、测试路径、CI 运行、验证报告、发行版本等证据字段（见下表）。

## ADR 生命周期状态

每个 ADR 的生命周期经过六个状态，必须按顺序推进，不可跳跃：

| 状态 | 含义 | 是否可作为实现判据 | 必须携带的证据字段 |
| --- | --- | --- | --- |
| `Proposed` | 已提出，尚未评审 | 否 | 无 |
| `Under Review` | 评审材料已成文，等待人工评审人签署 | 否（签署前一律不得作为判据） | 评审材料（背景/评估/决策/后果/实施状态/评审记录） |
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

## 评审判据

一份 ADR 通过评审的条件：

- 冲突点被**显式列出**并给出处置结论（采纳 / 不采纳 / 延后 + 原因）；
- 不采纳的方案说明了**为什么不违反**既有基线，或说明需要哪条新基线；
- 决策条目可被下游实现直接翻译成「可做 / 不可做」的判据；
- 后果一节包含至少一条风险及其缓解手段。

## 状态与签署

签署三栏（结论 / 评审人 / 日期）**必须由真人填写**。Agent 可以整理评审材料
和结论**建议**，但不得代签；未签署的 ADR 一律停留在 `Under Review`。
若实现先于评审落地，必须在评审记录中显式标注，由评审人确认是否追认。

## 编号

ADR 编号与 ABE-ENG-001 §16 的决策清单一致；清单之外新增的决策顺延编号，
并在 `docs/adr/README.md` 索引中登记。

## 自动化门禁

CI 运行 ADR 一致性检查（见 `docs/adr/README.md`「自动化门禁」节）对所有
ADR 文件执行以下校验，失败即阻断合并：

1. **状态合法性**：`§5 实施状态` 表中每行的状态字段必须属于上述八种合法状态。
2. **证据完备性**：`Implemented` 行必须携带 `code_path` + `commit`；`Tested` 行必须携带 `test_path` + `ci_run`；`Verified` 行必须携带 `verification_report`；`Released` 行必须携带 `release`。
3. **代码路径存在**：`Implemented` 行声明的 `code_path` 必须在仓库中存在。
4. **测试路径存在**：`Tested` 行声明的 `test_path` 必须在仓库中存在。
5. **被替代不可再当前**：状态为 `Superseded` 的 ADR，其 `§5 实施状态` 不得再出现 `Implemented`/`Tested`/`Verified`/`Released` 行，且必须携带 `superseded_by` 字段。
6. **索引一致性**：`docs/adr/README.md` 索引表中的状态列必须与各 ADR 正文 `§5 实施状态` 表中的最高状态一致。
