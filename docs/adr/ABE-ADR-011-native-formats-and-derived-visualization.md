# ABE-ADR-011 — 原生格式为权威产物，可视化为派生视图

- 状态：**Accepted**（已由评审人签署；可作为实现判据）
- 决策日期：2026-11-28
- 上位依据：ABE-ARCH-001 R1.0、ABE-ENG-001 R1.0（§3 逻辑分层、§4 技术选型、§5 Crate 职责、§6 仓库目录、§8 插件接口契约、§13 实施阶段、§17 风险清单、§18 首期交付清单）
- 关联决策：ABE-ADR-001（Canonical IR 权威性）、ABE-ADR-004（模型交换格式）、ABE-ADR-005（Backend 插件边界）、ABE-ADR-009（Conformance 四态）
- 配套规范：[ABE-VIS-001《可视化子系统总体设计方案 R1.0》](../specifications/ABE-VIS-001_Visualization_Subsystem_Architecture_R1.0.md)

## 背景

### 背景一：统一为 Mermaid 的风险

工程实施过程中收到一份外部建议，其核心主张是：

> 不要把所有建模方法统一输出为 Mermaid；应保留各建模方法的**原生格式**，
> 并把 Mermaid 作为统一的**轻量级可视化格式**，形成
> 「Canonical IR → Native Modeling Backend → Visualization & Exchange Backend」三层输出体系。

该建议同时提出大量新增后端（UML/XMI、SCXML、Structurizr DSL、DMN、PlantUML、Graphviz）
与一套新的仓库目录布局（`abe-modeling/…`）。

### 背景二：可视化子系统的独立化

随后收到第二份外部建议，主张把可视化建设为**独立子系统**
（ABE Visualization & Observability System），覆盖行为设计、执行、验证、安全与追溯五个方面，
并提出独立的 crate 划分（`abe-visualization` / `abe-observability` /
`abe-traceability` / `abe-assurance`）与前端工作台目录。

本 ADR 在背景一之上，同时处理背景二带来的两个新问题：

1. **「可视化」与「可观测性」的边界** —— 两者都是**读取侧**投影，
   但数据源与可信度性质不同，不应混为一个模块。
2. **覆盖度与符合性的混淆风险** —— 可视化天然要展示「哪些路径没被覆盖」，
   而 ABE 的 Conformance 四态表达的是「实际行为是否符合模型」。
   二者若混用，会重演「验证结论被过度解读 → 虚假安全感」的风险。

## 评估

### 与既有基线一致的部分（采纳）

| 建议 | 基线依据 | 结论 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Canonical IR 保持唯一权威事实源 | ABE-ADR-001；ENG-001 §1.1「Canonical IR 为唯一权威行为语义」 | 一致 |
| 各建模方法保留自身原生格式 | ENG-001 §4 技术选型表（MSC=ANTLR4 子集、SDL=OpenGEODE/SDL 子集、BPMN=BPMN 2.0 XML、Petri=PNML、形式化=TLA+/Alloy） | 一致 |
| Backend 须声明支持特性与信息损失 | ENG-001 §8.2 `BackendDescriptor`（`supported_ir_features` / `unsupported_features` / `mapping_types` / `known_semantic_losses`） | 一致 |
| 不得因可视化工具表达力不足而丢弃模型语义 | ENG-001 §8 映射类型与语义损失记录；§17 风险「模型转换伪无损 → 错误保证」 | 一致 |
| MSC / SDL 采用各自 ITU-T 规范（Z.120 / Z.100） | ENG-001 §4 MSC、SDL 两行 | 一致 |
| 可视化与可观测性应分离于建模语义 | ENG-001 §5 Crate 职责表 | 一致 |
| 预留 TLA+ / SCXML / XMI 等扩展 | | 一致（延后） | — | — | — | — |

### 与既有基线冲突的部分（不采纳）

| 建议 | 冲突点 | 处置 |
| --- | --- | --- |
| 新增 UML / SCXML / Structurizr / DMN / PlantUML / Graphviz 后端 crate | ENG-001 §5 的 R1.0 Crate 清单与 §18 首期交付清单把后端限定为 MSC / SDL / BPMN | **不新增后端 crate**；改为在 `abe-model` 内定义通用 `VisualizationBackend` 契约，使任意原生后端可接入可视化层 |
| 新增 `abe-visualization` / `abe-observability` / `abe-traceability` / `abe-assurance` crate | ENG-001 §5 的 R1.0 Crate 清单封闭（当前固定为 22 个 crate） | **不新增 crate**；职责映射到现有 crate（见决策 4） |
| 采用 `abe-modeling/…`、`backends/`、`specifications/` 目录布局 | ENG-001 §6 已冻结仓库目录（`crates/` / `schemas/` / `examples/` / `fixtures/` / `integrations/` / `tools/` / `docs/`） | **不重构仓库目录**；遵循 §6 |
| 三层输出体系止于建模层 | ENG-001 §3 的 L4 / L5 与 §7.2 / §7.3 / §12.3 要求「编译 → Runtime Contract → Evidence → Conformance」闭环 | 可视化产物**禁止**进入 Contract / Evidence / Conformance 链路 |
| 建立 `frontend/` 工作台目录 | | 延后至 Phase 2，届时**必须先补 ADR** | — | — | — | — |
| 声明为「R1.1 技术基线」 | 当前基线为 ABE-ENG-001 R1.0 | 作为 R1.1 前瞻输入记录，不变更 R1.0 基线 |

### 需要澄清的术语边界

「可观测性」在平台语境下通常指 metrics / logs / traces 的采集与查询；
而本决策中的「可观测」指的是**把行为语义与执行轨迹呈现给人看**。

两者在 ABE 中的落点不同：

| 概念 | 数据源 | 落点 |
| --- | --- | --- |
| 行为可观测（本文含义） | Canonical IR、原生模型、Runtime Event、Evidence | `abe-model::visualization` |
| 运行时遥测 | metrics / logs / traces | ABE-ENG-001 §4「可观测性：tracing + OpenTelemetry」 |

ABE-ENG-001 §4 已明确：「Trace 用于诊断关联，不自动等同审计证据」。
因此可视化子系统的命名采用 **Visualization**，不使用 Observability ——
避免与 §4 的 tracing 选型产生概念重叠。

## 决策

1. **原生格式为权威产物。** MSC / SDL / BPMN 等后端继续以各自的原生格式产出模型；
   Canonical IR 仍是唯一权威行为语义来源（ABE-ADR-001）。

2. **新增可视化层作为派生视图。** 在 `abe-model` 中定义 `VisualizationBackend` trait
   与 `ViewKind`（sequence / state / flowchart），首期实现 `MermaidBackend`。
   可视化产物由 `ModelArtifactKind::Mermaid` 标识，恒为 `Projection` 映射。

3. **语义损失必须显式声明。** `VisualizationDescriptor.known_semantic_losses` 为必填项；
   Mermaid 后端必须列出 MSC 的 loop/alt/par、SDL 的过程与信号语义、
   BPMN 的补偿与定时事件等不可表达构造。渲染时必须把损失清单呈现给使用者。

4. **可视化不得进入保证链路。** Runtime Contract、Evidence Envelope、Conformance 报告
   只消费原生模型与 Canonical IR；可视化产物仅用于人工审阅与文档。
   依据：ENG-001 §7.2、§7.3。

5. **不新增 crate；职责映射到现有 crate。** 可视化子系统的各关注点在 R1.0 落点：

   | 关注点 | R1.0 落点 |
   | --- | --- |
   | 图形展示（Renderer 契约） | `abe-model::visualization` |
   | 模型工件存储 | `abe-storage`（`FileStore` / `SqliteIndex`） |
   | Runtime 事件与轨迹 | `abe-conformance`（`RuntimeEvent`） |
   | 证据存储 | `abe-evidence`（`EvidenceEnvelope`） |
   | 对象关联（追溯索引） | `abe-project`（`ArtifactGraph`） |
   | 符合性与偏差判定 | `abe-conformance`（`ConformanceEngine`） |
   | 验证报告 | `abe-formal-tla` / `abe-formal-alloy` |
   | 对外查询接口 | `abe-api`（L7） |

   新增 crate 须先走 ADR 评审，不得以「可视化需要」为由绕过 ENG-001 §5。

6. **不新增后端 crate。** UML/XMI、SCXML、Structurizr、DMN、PlantUML、Graphviz 等
   延后至 R1.1+，届时以 `VisualizationBackend` / `ModelBackend` 契约接入，
   不改动 Canonical IR 既有语义（ENG-001 §13 扩展性要求）。

7. **派生视图必须可回溯核对。** 所有可视化产物必须携带 `source_ir_digest`
   （源 IR 摘要），使使用者可以核对「这张图对应哪个版本的哪份 IR」。

8. **覆盖度与符合性必须分离。** 可视化展示的「未覆盖路径」（`Uncovered`）
   是**覆盖度**指标，**不是**符合性判定，**不得**进入
   `ConformanceReport.status`。ABE 的四态
   （`CONFORMANT` / `NON_CONFORMANT` / `PARTIAL` / `INCONCLUSIVE`）
   表达符合性，不表达覆盖度。
   依据：ENG-001 §8.3、§17「验证结论被过度解读 → 虚假安全感」。

9. **禁止把图形指标当作验证结论。** 图形节点数量**不得**当作测试覆盖率；
   模型检查通过**不得**等同于实际 Runtime 已经正确 ——
   `UNKNOWN` / `TIMEOUT` / `TOOL_ERROR` 不得映射为通过。

10. **SDL 交换格式的取舍留待 R1.1。** SDL-PR 与 SDL-CIF 的选择需在 SDL 后端实现
    交换链路时评估；R1.0 仅冻结文本子集。

11. **阶段顺序不得打乱主线。** 可视化子系统的 Phase 1 / Phase 2 可与
    E1 / E2 并行（只消费已存在的 IR 与原生模型）；
    Phase 3 依赖 E4 / E5 产出的事件与证据契约，Phase 4 依赖 Conformance 完整实现，
    两者**必须后置**。依据：ENG-001 §13
    「不要因形式化工具集成先行而延迟 IR 和端到端执行契约」。

12. **详细设计另行成文。** 可视化子系统的总体架构、数据模型、
    功能域划分、阶段路线与非功能需求见
    [ABE-VIS-001 R1.0](../specifications/ABE-VIS-001_Visualization_Subsystem_Architecture_R1.0.md)。
    本 ADR 只冻结**边界与判据**。

## 后果

- **正面**：满足「不因可视化表达力不足而伪造无损转换」的风险约束；
  保留后续切换专业 MSC / SDL 工具而不推翻核心架构的退路；
  可视化输出与原生输出在类型层面即可区分，不会被误当作权威模型；
  覆盖度与符合性分离，避免指标误导。
- **代价**：新增一层接口与一个 Mermaid 实现；每个可视化后端都必须维护
  语义损失声明；覆盖面（`Uncovered`）需要独立于 Conformance 的指标承载。
- **风险与缓解**：
  - 可视化与原生模型可能出现理解偏差 → 缓解手段是所有可视化产物
    必须携带源 IR 摘要（`source_ir_digest`），可回溯核对；
    渲染时打印损失清单。
  - 可视化被误当作验证证据 → 缓解手段是类型层面禁止其进入 Contract / Evidence 链路；
    决策 8、9 明确覆盖度与符合性边界。

## 实施状态

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| `abe-model::visualization::VisualizationBackend` 契约 | Implemented | `crates/abe-model/src/visualization/mod.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| `abe-model::visualization::MermaidBackend` | Implemented | `crates/abe-model/src/visualization/mermaid.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| `ModelArtifactKind::Mermaid` | Implemented | `crates/abe-model/src/artifact.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| `is_derived_view` 显式标记 | Implemented | `crates/abe-model/src/visualization/mod.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| `known_semantic_losses` 必填 | Implemented | `crates/abe-model/src/visualization/mod.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| `source_ir_digest` 回溯锚点 | Implemented | `crates/abe-model/src/visualization/mermaid.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| `abe visualize` CLI 命令 | Implemented | `crates/abe-cli/src/main.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| ABE-VIS-001 可视化子系统总体设计方案 R1.0 | Implemented | `docs/specifications/ABE-VIS-001_Visualization_Subsystem_Architecture_R1.0.md` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| `DiagramNode` / `DiagramEdge` 数据类型 | Implemented | `crates/abe-model/src/visualization/diagram.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| Runtime 事件采集与轨迹存储 | Implemented | `crates/abe-conformance/src/events.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| Model-to-Runtime Mapping Engine | Implemented | `crates/abe-conformance/src/runtime.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| Comparison Engine（覆盖度 / 符合性分离） | Implemented | `crates/abe-conformance/src/analysis.rs` | 1949cf8c | .github/workflows/ci.yml#quality | | v0.1.0 |
| 可视化工作台前端 | |  | — | — | — | — |
| UML / SCXML / Structurizr / DMN / PlantUML / Graphviz 后端 | |  | — | — | — | — |
| SDL-CIF 交换格式 | |  | — | — | — | — |

## 评审记录

### 评审范围与依据

- 评审对象：本 ADR 第「决策」节 12 条决策。
- 评审判据：`docs/guides/adr-process.md`「评审判据」四条。
- 证据来源：仓库实测（`crates/abe-model/src/visualization/`、`crates/abe-cli`）、ENG-001 §3 / §5 / §8.2 / §13 / §17。

### 评审判据核对

| 判据 | 核对结果 | 说明 |
| --- | --- | --- |
| 冲突点被显式列出并给出处置 | | 「与既有基线冲突的部分（不采纳）」表逐条给出处置 | — | — | — | — |
| 不采纳方案说明为何不违反基线 | | 逐条引用 §5 crate 清单、§6 目录、§7.2 / §7.3 保证链路 | — | — | — | — |
| 决策条目可翻译为「可做 / 不可做」 | ✅ | 决策 4、8、9 为禁止性判据（可视化不得进入 Contract / Evidence / Conformance） |
| 后果含至少一条风险及缓解 | ✅ | 「风险与缓解」两条：理解偏差 → `source_ir_digest`；误当证据 → 类型层禁止 + 决策 8/9 |

### 结论建议（Agent 整理，**不是**评审结论）

12 条决策均有实现落点或在「实施状态」中显式延后，未发现与 ENG-001 R1.0 冲突的条目。**建议 Accepted**（延后项按决策 11 的阶段顺序推进）。该建议不构成评审结论。

### 签署

| 项 | 值 |
| --- | --- |
| 结论（Accepted / Rejected） | Accepted |
| 评审人署名 | BryanTianjx |
| 日期 | 2026-11-29 |

### 签署来源与授权依据

- 签署人：BryanTianjx（项目维护者，本仓库 `git config user.name` 的作者身份）。
- 签署依据：维护者在本轮工程会话中明确指示「t_ddd55fe2 收口 签署」，
  授权按本 ADR「结论建议」节所建议的口径定稿。
- 结论口径：Accepted。
- 说明：「结论建议」是评审材料整理方给出的**建议**，不构成评审结论；
  本节所载结论、署名与日期由签署人本人作出并对其负责。
