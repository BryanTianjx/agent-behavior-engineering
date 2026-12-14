# ABE-ADR-015 — 原生模型工件只读预览方案与安全边界

- 状态：**Proposed**（待评审，不作为实现判据）
- 决策日期：2026-12-07
- 上位依据：ABE-ARCH-001 R1.0、ABE-ENG-001 R1.0（§3 逻辑分层、§5 Crate 职责、§17 风险清单）、ABE-ADR-011（原生格式为权威产物）、ABE-ADR-012（前端/可视化工作台）、ABE-ADR-014（Web UI + TUI 可视化架构，待签署）
- 关联决策：ABE-ADR-011、ABE-ADR-012、ABE-ADR-014
- 配套规范：ABE-VIS-001《可视化子系统总体设计方案 R1.0》§5 技术选型

## 背景

ABE-VIS-001 R1.0 §5.1 原推荐技术栈中，桌面 UI 为「Tauri 2 + React + TypeScript」，图形导出为「SVG / PNG / PDF」。用户 PR #84 已明确：

1. **取消 Tauri 2 桌面客户端方向**，不建设桌面应用；
2. 采用 **Web UI（React + TypeScript + Vite）+ Rust TUI（Ratatui + Crossterm）** 双入口；
3. Web UI、TUI 共享 Rust 后端和统一 API，不各自实现模型与验证逻辑；
4. 保留 Mermaid、React Flow、ELK.js、Cytoscape.js、PlantUML、Structurizr DSL 的专业分工。

因此，VIS-001 §5.1 中关于 Tauri 的技术栈建议已过期，需重新评估**原生模型工件（MSC / SDL / BPMN 源文件）**的只读预览方案，并与 Web UI + TUI 双入口保持一致。

## 评估范围

原生模型工件是指由 `abe-model` 各 `ModelBackend` 产出的权威格式文件：
- MSC（消息时序图，`.msc`）
- SDL（规格与描述语言，`.sdl`）
- BPMN（业务流程建模，`.bpmn` / `.bpmn.xml`）

这些工件与 Mermaid 派生视图的区别（ABE-ADR-011）：
- 原生工件是**权威产物**，格式由建模方法本身定义，ABE 只负责产出与校验，不做语义转换丢失；
- Mermaid 是**派生视图**（`is_derived_view = true`），可丢失语义（`known_semantic_losses` 必填）。

只读预览的核心约束（ABE-ADR-011、ABE-ADR-012）：
- 可视化产物**不得**进入 Runtime Contract / Evidence / Conformance 链路；
- 前端工作台**只读**，无写回 Canonical IR 的通道；
- 原生工件内容视为不可信输入，不得执行其中的脚本、宏或任意命令。

## 候选方案比较

| 方案 | 说明 | 优点 | 缺点 | 风险 |
|------|------|------|------|------|
| **A. 文本源码预览**（首选） | 原样展示 MSC/SDL/BPMN 源文本，带语法高亮、行号、折行、查找 | 100% 保真，无语义丢失；内容净化简单（纯文本）；无脚本执行风险；Mime 明确（text/plain 或 对应建模方法 MIME） | 非图形化，复杂模型难以一眼理解；无交互布局 | 极低 |
| **B. SVG 静态呈现** | 将原生工件渲染为 SVG 图片嵌入页面 | 图形化，直观；可缩放 | 原生 MSC/SDL/BPMN 到 SVG 的渲染需外部工具（Graphviz/PlantUML 等），引入外部依赖和信任边界；SVG 可能携带脚本/外链，需内容净化 | 中（外部渲染工具、SVG XSS） |
| **C. 原生工件直接下载** | 提供文件下载链接，由用户本地工具打开 | 无需前端渲染，保真；无前端安全风险 | 无法在工作台内直接预览，体验割裂 | 低 |
| **D. iframe 嵌入原生查看器** | 在 iframe 中加载第三方 MSC/SDL/BPMN 查看器 | 交互丰富 | 引入第三方代码运行，CSP 与资源隔离困难；违反「只读、可离线检查」原则 | 高 |

## 安全边界分析

### MIME 与内容类型

原生工件按其建模方法归类：
- MSC: `text/x-msc`（或 `application/msc`，视具体方法而定）
- SDL: `text/x-sdl`
- BPMN: `application/bpmn20+xml`

前端仅按文本方式展示，不按 `text/html` 渲染，避免浏览器按 HTML 解析。

### 内容净化

- 方案 A（文本源码预览）：无需净化，纯文本按 `text/plain` 展示，浏览器不执行任何内容；
- 方案 B（SVG）：必须移除 `<script>`、`<link>`、`<img>` 外链、`on*` 事件属性、`javascript:` URI，或改用 `object`/`embed` 沙箱 + `sandbox` 属性；建议直接放弃方案 B，避免净化复杂度；
- 方案 C（下载）：无前端净化需求，但下载后由用户本地工具打开，安全责任在用户端。

### CSP（内容安全策略）

- Web UI 的 CSP 应禁止 `unsafe-eval`、`unsafe-inline`、外联脚本；
- 原生工件若作为 `text/plain` 服务，浏览器不会将其视为可执行内容，CSP 风险极低；
- 若提供 SVG 预览，需为该资源单独设置更严格的 CSP（`sandbox`、`object-src 'none'`、`script-src 'none'`）。

### 资源隔离

- Web UI：原生工件只读，不与工作台的 React 渲染上下文混合；不嵌入第三方查看器 iframe；
- TUI：纯终端文本输出，无图形渲染，无外部资源加载，风险最低。

### 下载策略

- 原生工件已作为 Bundle 中的 `runtime_artifacts` 或 `artifact` 字段嵌入，带 `sha256` 摘要，支持完整性校验；
- 支持按需下载原文件，文件名带来源标识（如 `model.msc`），不自动打开，由用户选择本地工具。

## 首期推荐方案与拒绝方案

### 推荐方案：A（文本源码预览）+ C（直接下载）

**Web UI（React + TypeScript + Vite）**：
- 在工作台中以「只读文本源码预览」标签页展示原生工件内容；
- 使用 `<pre><code>` 或类似只读文本组件，按建模方法做语法高亮（若有对应高亮规则）；
- 提供「下载原文件」按钮，带 `sha256` 摘要显示，供用户本地用 Graphviz/PlantUML 等工具打开；
- 明确标注「原生模型工件（权威产物）」，与 Mermaid 派生视图（Interactive Graph Projection）在 UI 上可区分。

**Rust TUI（Ratatui + Crossterm）**：
- 终端中以纯文本滚动展示原生工件内容；
- 支持 `q` 退出、`/` 查找；不渲染图形，无外部依赖。

### 拒绝方案：B（SVG 静态呈现）、D（iframe 第三方查看器）

- **拒绝 B**：原生 MSC/SDL/BPMN 到 SVG 需外部渲染工具，引入未审查的依赖和执行边界；SVG 内容净化复杂，与 ABE「fail-closed、最小信任」原则不符；
- **拒绝 D**：iframe 嵌入第三方查看器意味着在工作台内执行外部代码，违反「只读、可离线检查、无副作用」原则，CSP 与资源隔离难以满足。

## 对 ADR-012 / VIS-001 的影响

- ABE-ADR-012 §3（决策 1：允许且仅允许一个前端目录 `frontend/visualization-workspace/`）不受影响；
- ABE-VIS-001 R1.0 §5.1 中「Desktop UI: Tauri 2」已由 ABE-ADR-014 取消，本 ADR 不再提及 Tauri；
- 本 ADR **不改变** Canonical IR 权威性、原生格式为权威产物、可视化为派生视图的核心边界（ABE-ADR-011）；
- 本 ADR **不新增 crate**，前端仍为非 Cargo 资产，不列入 `[workspace] members`。

## 验收判据

| # | 判据 | 验证方式 |
|---|------|----------|
| C1 | Web UI 可原样展示 MSC/SDL/BPMN 源文本，带语法高亮 | 前端组件渲染原生工件文本，不丢失字符 |
| C2 | UI 上原生工件与 Mermaid 派生视图可区分（标签/徽标） | GraphView 显示「Native model artifact」vs「Interactive Graph Projection」 |
| C3 | 提供带 sha256 摘要的原文件下载 | 下载链接指向 artifact，摘要与 Rust 侧 `content_digest` 一致 |
| C4 | 不在工作台内嵌入第三方 iframe 查看器或执行外部脚本 | 代码审计：无 `<iframe>` 指向外部查看器，无 `dangerouslySetInnerHTML` 渲染原生工件 |
| C5 | TUI 可在终端以纯文本滚动展示原生工件内容 | TUI 组件渲染原生工件文本，无图形渲染库依赖 |

## 附录：与 ABE-ADR-014 的关系

ABE-ADR-014（Web UI + TUI 可视化架构）已明确双入口、共享 Rust 后端、取消 Tauri。本 ADR 是 ABE-ADR-014 在「原生模型工件预览」维度上的具体化，与 ADR-014 的技术选型一致（Web UI: React + TypeScript + Vite；TUI: Rust + Ratatui + Crossterm）。

本 ADR 为 Proposed 状态，等待评审人签署后方作为实现判据。


## 5. 实施状态

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| 原生模型工件只读预览决策 | Proposed | — | — | — | — | — |
