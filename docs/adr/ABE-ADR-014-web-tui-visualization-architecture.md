# ABE-ADR-014 — TUI-only 可视化交互架构

- 状态：**Accepted**（维护者已明确决策；2026-12-26）
- 决策主题：当前阶段仅交付 TUI 交互界面；Web Visualization 不纳入当前阶段交付；不建设 Desktop GUI
- 决策日期：2026-12-26
- 上位依据：ABE-ADR-001（Canonical IR 权威性）、ABE-ADR-010（CLI/API 优先）、ABE-ADR-011（原生格式权威、可视化派生）
- 历史方案：[ABE-ADR-012](ABE-ADR-012-frontend-visualization-workspace.md)、[ABE-VIS-005](../specifications/ABE-VIS-005_Web_TUI_Visualization_Architecture_R1.0.md)
- 关联规范：[ABE-VIS-001 R1.0](../specifications/ABE-VIS-001_Visualization_Subsystem_Architecture_R1.0.md)

## 1. 背景与范围

此前文档分别提出 Web Visualization、TUI 双入口和桌面客户端等方向，造成当前交付范围不一致。维护者于 2026-12-26 明确决定：**当前阶段只实现 TUI**。

本 ADR 统一当前产品范围。该决策约束当前阶段的产品交付与工程优先级，不要求删除仓库中既有 Web 前端资产，也不把历史 Web 方案描述为当前交付能力。

## 2. 决策

### D1 — 当前阶段 TUI-only

- TUI 是当前阶段唯一的交互式可视化界面交付目标。
- Web Visualization / Web UI 不属于当前阶段的开发、验收或发布范围；不为其安排当前阶段交付里程碑。
- 现有 `frontend/visualization-workspace/` 资产保留为历史/实验性仓库资产，不视为当前阶段受支持的产品界面，不要求继续开发或发布。
- 是否在未来阶段重新启用 Web UI，必须由维护者另行评估并形成新的明确决策；不得将其作为默认路线或隐含承诺。
- 不建设 Tauri、Electron、原生桌面 GUI 或其他 Desktop GUI 客户端。

### D2 — CLI 与静态导出继续保留

- CLI 是 ABE 的基础工程接口和自动化入口。
- `abe visualize` 生成的 Mermaid、SVG、PNG、PDF 等静态派生工件继续保留。
- CLI 静态导出不等同于 Web Visualization，也不构成桌面 GUI。
- 非交互环境、CI 和脚本调用必须能够在不启动 TUI 的情况下使用 CLI。

### D3 — TUI 的架构位置

TUI 是 Presentation / Interaction Layer，通过 Application Services 调用 ABE 能力。TUI 不得直接承载领域规则、验证规则或可信判定。

```mermaid
flowchart TB
    USER["Engineer"]
    TUI["ABE TUI"]
    APP["Application Services"]
    CORE["Domain / Canonical IR"]
    COMPILER["Compiler"]
    RUNTIME["Runtime Services"]
    EVIDENCE["Evidence / Provenance"]
    ASSURANCE["Assurance / Conformance"]

    USER --> TUI
    TUI --> APP
    APP --> CORE
    APP --> COMPILER
    APP --> RUNTIME
    APP --> EVIDENCE
    APP --> ASSURANCE
```

- TUI 负责命令编排、交互状态、结果呈现、导航和诊断展示。
- Application Services 负责用例编排、输入校验、权限边界和领域服务调用。
- Domain / IR、Compiler、Runtime、Evidence、Provenance、Assurance 与 Conformance 不依赖 TUI。
- 不为尚未批准的 Web UI 预先引入多客户端抽象、共享前端状态层或额外服务层。

### D4 — TUI 能力范围

按工程优先级逐步交付以下终端工作流：

1. **Project / Workspace Explorer**：项目、模型与工件列表、状态摘要。
2. **Model Explorer**：Canonical IR 与原生模型结构的只读浏览。
3. **Graph / Relationship Viewer**：终端文本化图形、节点关系和引用导航；复杂图形继续使用静态导出。
4. **Traceability**：IR 元素、模型工件、Contract、Execution、Runtime Event 与 Evidence 的关联查询。
5. **Execution Monitor**：执行状态、事件时间线、任务进度和诊断。
6. **Evidence Viewer**：Evidence / Provenance 摘要、来源和验证状态展示。
7. **Conformance / Assurance Dashboard**：展示后端产生的权威结果、未决项和证据引用。

上述能力是 TUI 的目标范围，不代表当前均已实现。每项能力必须绑定代码路径、测试和 CI 证据后才能标记完成。

### D5 — 权威性与安全边界

- Canonical IR 与各建模后端的原生格式仍是权威模型资产；图形和 TUI 视图均为派生呈现。
- TUI 不得自行计算或更改 Conformance、Evidence Trust、Provenance、覆盖率或形式化验证结论。
- UNKNOWN、TIMEOUT、TOOL_ERROR、SKIPPED、NOT RUN 和证据缺失不得被呈现为 PASS / VERIFIED。
- TUI 不得绕过 Application Services 直接访问内部存储、数据库或运行时事件总线。
- 所有状态必须保留来源、版本和适用范围；证据缺失时应显式显示未知或不可验证状态。

### D6 — 技术与依赖约束

- TUI 优先复用 Rust Workspace 与现有 `abe-cli` / `abe-api` 能力。
- Ratatui + Crossterm 可作为 TUI 实现技术候选；具体依赖与 crate 边界按现有 Workspace 架构治理。
- 本 ADR 不授权新增 Cargo crate；如确需新增，必须另行评估 Workspace crate 数量、依赖方向、架构测试和发布影响。
- TUI 必须支持终端尺寸变化、无颜色/有限颜色终端、非交互 CI、用户中断和错误恢复。
- 不引入 Web 专属依赖、浏览器运行时或桌面容器作为 TUI 的前置条件。

## 3. 对既有决策和文档的影响

| 既有内容 | 处置 |
| --- | --- |
| ABE-ADR-011 | 保持有效；原生格式权威、可视化为派生视图的原则不变 |
| ABE-ADR-012 | 保留为 Web 前端历史引入决策；其 Web UI 不构成当前阶段交付承诺，当前范围以本 ADR 为准 |
| ABE-VIS-001 R1.0 | 保留历史总体设计；与当前交互界面范围冲突的内容以本 ADR 为准 |
| ABE-VIS-005 R1.0 | 双入口提案被本 ADR 取代，保留作历史设计记录，不作为当前实施依据 |
| `frontend/visualization-workspace/` | 保留现有资产；当前不要求开发、维护、验收或随当前阶段发布 |
| CLI 静态可视化 | 继续支持，属于 CLI 工具能力，不属于 GUI |
| Rust Workspace / Domain | 保持 UI-agnostic，不因 TUI 引入反向依赖 |

## 4. 验收判据

1. README、Roadmap、ADR 与 Visualization 规范统一声明当前阶段 TUI-only。
2. 当前阶段的可视化交付、测试和里程碑不依赖 Web UI 或浏览器运行时。
3. TUI 通过 Application Services 访问领域能力，不直接实现领域规则。
4. CLI 和静态导出在无 TUI、无交互终端环境中仍可独立运行。
5. TUI 不自行推导或伪造 Assurance / Conformance / Evidence Trust 结论。
6. 终端尺寸、颜色能力、非交互 CI、用户中断、错误和缺失数据均有明确行为与测试。
7. 核心领域、编译、运行、证据和保证能力可在无 TUI 的环境中独立构建与测试。

## 5. 实施状态

| 项 | 状态 | 证据 / 说明 |
| --- | --- | --- |
| ABE-ADR-014 决策 | Accepted | 当前阶段 TUI-only 范围决策，维护者明确授权（2026-12-26） |
| CLI 静态可视化导出 | 已有 | `abe visualize` 与现有模型可视化实现；按实际 CI 结果持续验证 |
| Web Visualization | 不在范围 | 既有前端目录保留为历史/实验性资产，不纳入当前阶段 |
| TUI | 未实现 | Ratatui + Crossterm 技术方案尚需实现证据 |
| TUI → Application Services 调用边界 | 不在范围 | 作为实现约束，在 TUI 实施时通过依赖方向测试和架构测试验证 |
| TUI 终端兼容性与交互测试 | 未实现 | 覆盖 resize、无颜色终端、非交互 CI、中断和错误恢复 |
| TUI 展示权威 Assurance 状态 | 未实现 | 复用后端结果，不在展示层重新计算 |

## 6. 风险与缓解

- **TUI 范围膨胀**：按 D4 的工作流分阶段实现，不扩展为通用桌面环境。
- **展示层复制领域逻辑**：所有状态通过 Application Services / 现有权威接口读取，增加边界测试。
- **终端能力差异**：提供纯文本降级、终端能力检测和非交互模式。
- **历史 Web 资产造成范围误读**：README、Roadmap 和本 ADR 明确标注其非当前交付状态。
- **过早抽象多客户端架构**：在 Web UI 未获重新批准前，不建设多客户端适配框架。

## 7. 决策记录

- 决策来源：维护者在 2026-12-26 明确作出的产品范围决定，并授权直接更新 `main` 文档。
- 决策结论：Accepted。
- 决策责任人：BryanTianjx（仓库维护者）。
- 日期：2026-12-26。

## 8. 后续变更规则

未来若需重新纳入 Web UI，必须提交独立的范围变更评估，至少说明用户需求、维护成本、API / 安全边界、CI 与供应链影响、与 TUI 的功能重叠以及发布责任。未经该决策，不得将 Web UI 恢复为当前阶段任务。
