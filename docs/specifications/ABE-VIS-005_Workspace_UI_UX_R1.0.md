# ABE-VIS-005 — ABE Visualization Workspace UI/UX 设计与交互规范 R1.0

- 规范编号：ABE-VIS-005
- 标题：ABE Visualization Workspace UI/UX 设计与交互规范 R1.0
- 状态：设计基线（本文）
- 上位依据：ABE-VIS-001 §4、§9 Phase 2；ABE-ADR-012 决策 1-10；ABE-ADR-011 决策 1/3/4/8/9；ABE-ENG-001 §5/§6/§14/§18
- 实现落点：`frontend/visualization-workspace/`（React + Vite + React Flow + ELK.js）；`crates/abe-cli/src/workspace.rs`（`WorkspaceBundle`）；`crates/abe-cli/src/main.rs`（`run_workspace_bundle`）；`.github/workflows/frontend.yml`
- 关联 ADR：ABE-ADR-012（前端 / 可视化工作台的引入决策，Accepted）

## 1. 范围与目的

本规范定义 ABE 可视化工作台的 UI/UX 设计约束、数据契约与交互行为。工作台是 **Phase 2 交互式模型工作台** 的前端载体，技术栈为 TypeScript + React + Vite + React Flow + ELK.js。

核心约束：**工作台是只读渲染载体，不写回 Canonical IR，不自计算任何判定（覆盖率 / 符合性 / 证据等级），不进入 Contract / Evidence / Conformance 链路。**

## 2. 规范引用

- ABE-VIS-001《可视化子系统总体设计方案 R1.0》§4（工作台设计）、§9 Phase 2
- ABE-ADR-012《前端 / 可视化工作台的引入决策》（Accepted，2026-11-29）
- ABE-ADR-011《原生格式与派生可视化》（Accepted）
- ABE-VIS-002《Renderer 接口规范 R1.0》
- ABE-VIS-003《Runtime Event、Execution Trace 与动态可视化数据规范 R1.0》

## 3. 只读约束（强制，非建议）

### 3.1 数据流单向

```
Canonical IR (Rust) → 只读 JSON bundle (abe-workspace-bundle/v0.1) → 前端（渲染 / 导航 / 筛选 / 导出）
```

方向单向，前端是叶子节点。**不得存在任何写回 Canonical IR 的通道。**

### 3.2 禁止行为

| 禁止项 | 依据 |
|--------|------|
| 解析 / 编辑 / 生成 / 提交 `CanonicalIrPackage` | ABE-ADR-012 决策 3 |
| 调用任何写 IR 的接口（POST / PUT / PATCH / DELETE） | ABE-ADR-012 决策 3 |
| 在 bundle 之外维护“前端侧模型状态”并回灌 IR | ABE-ADR-012 决策 3 |
| 计算或改写 Conformance 状态、覆盖率、Evidence 可信级别 | ABE-ADR-012 决策 7 |
| 以图形节点数当作覆盖率 | ABE-VIS-001 §3.5 |
| 将 `UNKNOWN` / `TIMEOUT` / `TOOL_ERROR` 映射为通过 | ABE-ADR-012 决策 7 |
| 将前端产出写入 Contract / Evidence / Conformance | ABE-ADR-011 决策 8/9 |

### 3.3 允许的编辑意图路径

前端只能将用户编辑意图转为 CLI 动作（`abe validate` / `abe model generate`），由 CLI 重写 IR 并走评审流程。“受控编辑模式”不在 R1.0 范围（ABE-VIS-001 §4.3）。

## 4. 只读 Bundle 契约：`abe-workspace-bundle/v0.1`

### 4.1 契约版本

Bundle 根对象必须携带 `bundle_schema_version` 字段，值固定为 `abe-workspace-bundle/v0.1`。缺少该字段的 bundle，前端必须拒绝加载，**不得静默降级**。

破坏性变更须升级版本并保留旧版本读取路径（与 `docs/architecture/versioning-and-migration-policy.md` 一致）。

### 4.2 Bundle 结构

```text
WorkspaceBundle {
    bundle_schema_version: String,           // "abe-workspace-bundle/v0.1"
    generator: BundleGenerator,              // name + version（abe 二进制版本）
    read_only: ReadOnlyContract,             // 只读合同声明
    models: Vec<WorkspaceModel>,             // 多模型导航数据面
    comparisons: Vec<ModelComparison>,       // 模型版本比较（Rust 侧计算）
    runtime_artifacts: Vec<EmbeddedArtifact>, // 可选：abe trace / abe assurance JSON 嵌入
}
```

`ReadOnlyContract` 必须携带：
- `authoritative_source`: 事实来源（Canonical IR）
- `bundle_role`: "read-only derived projection"
- `writes_back_to_ir`: `false`（恒为 false）
- `statements`: 可逐条在 UI 上展示的约束文本

### 4.3 节点与边的数据来源

所有模型字段均来自 `abe workspace bundle` 生成的只读 bundle。每个可选节点必须携带 `node_id` 与 `ir_element_ref`（IR-derived 视图恒为 `Some`）；每个视图必须携带 `source_ir_digest`（IR-derived）或 `source_facts_digest`（架构 / 依赖视图）。前端**不得**自行生成或重编 `node_id`。

前端 bundle 中 `nodes[].node_id` 的集合必须与 `abe visualize --json` 输出的集合相等（可用一致性 / 快照测试断言）。

## 5. 技术栈冻结

| 层 | 技术 | 版本约束 |
|-----|------|----------|
| 语言 | TypeScript | 必须与 `package.json` 锁定版本一致 |
| 框架 | React | ^19.2.0 |
| 构建工具 | Vite | ^7.2.4 |
| 图形渲染 | React Flow | ^12.9.0 |
| 布局引擎 | ELK.js | ^0.11.0 |
| 测试 | Vitest | ^3.2.4 |
| 类型检查 | TypeScript (`tsc --noEmit`) | ^5.9.3 |

**不采纳**：Tauri 2 桌面壳（ABE-ADR-012 决策 4，延后至后续 ADR）；Cytoscape.js / PlantUML / Structurizr（不进入 v1）。

新增图形库须先修订本规范。

## 6. 页面与交互

### 6.1 节点关系浏览（「节点关系」页）

- 视图切换 + React Flow 画布 + ELK 布局；
- 数据来源：`views[].artifact.nodes / edges`；
- 节点点选后显示右侧面板（节点属性、`ir_element_ref`、源 IR 摘要）。

### 6.2 多模型导航

- 左侧模型列表：模型名 / 版本 / 摘要 / 校验状态；
- 数据来源：`models[]`。

### 6.3 模型版本比较（「版本比较」页）

- 同包版本或跨模型比较，含元素普查增量与逐视图差异；
- 数据来源：`comparisons[]`（由 Rust 侧计算，前端仅渲染）。

### 6.4 追溯关系展示

- 图上点选节点后的右侧面板：节点级 IR 定位；
- 「追溯关系」页：跨视图反向索引；
- 数据来源：`trace_index` / `nodes[].ir_element_ref`。

### 6.5 诊断与验证结果展示（「诊断与验证」页）

- 状态、阻断 / 警告数、Schema 校验口径、诊断条目；
- 数据来源：`validation`（Rust 侧 `Validator` 产物，前端逐字渲染）。

### 6.6 运行时与动态视图

- 可嵌入 `runtime_artifacts` 中的 `abe trace` / `abe assurance` JSON；
- 前端仅展示，不重算运行时符合性。

## 7. 追溯锚点透传（ABE-ADR-012 决策 8）

- 每个可选节点必须携带 `node_id` 与 `ir_element_ref`；
- 每个视图必须携带 `source_ir_digest` 或 `source_facts_digest`;
- 前端 UI 必须显示 `source_ir_digest`（组件快照测试断言该文本存在）。

## 8. 质量门禁

| 门禁 | 命令 | 说明 |
|------|------|------|
| 类型检查 | `npm run typecheck` | `tsc --noEmit` |
| 单元测试 | `npm run test` | vitest：bundle 契约校验 10 项 |
| 只读断言 | `npm run check:read-only` | 断言源码无写请求、无 IR 写入模型 |
| 静态构建 | `npx vite build` | 产物为 `dist/` 静态站点，不入库 |
| 完整验证 | `npm run verify` | typecheck + test + check:read-only + build |

### 8.1 CI 集成

`.github/workflows/frontend.yml`，触发条件 `paths: ['frontend/**']`，与 Rust 门禁并行，**不替代、不放宽** Rust 门禁（ABE-ADR-012 决策 5）。前端缺失或构建失败时，CLI + 静态导出链路（`abe visualize`）必须仍然可用，且是唯一权威的产物来源。

## 9. 分发

- 构建产物 `dist/` 为静态站点，**不入库**（`.gitignore` 覆盖）；
- 作为 release 附件归档（`abe-workspace-<version>.tar.gz`），**不是** Cargo 产物，**不进入** `cargo install` 路径；
- 前端不在 Cargo workspace members 内（`ls crates \| wc -l` 仍为 22）；
- `grep -rn "frontend" Cargo.toml` 无输出。

## 10. 规范符合性要求

1. **只读**：前端不得有任何 IR 写入路径（`grep -rnE 'method: *(POST\|PUT\|PATCH\|DELETE)' frontend/` 结果为空）。
2. **Bundle 版本必填**：无 `bundle_schema_version` 的 bundle 前端必须拒绝加载。
3. **节点集合一致**：前端 bundle 中 `nodes[].node_id` 集合必须与 `abe visualize --json` 输出相等。
4. **源摘要显示**：UI 必须显示 `source_ir_digest`。
5. **不自计算判定**：前端不得计算 Conformance 状态、覆盖率、证据等级。
6. **技术栈封闭**：`package.json` dependencies 仅含 React Flow / ELK.js / React / ReactDOM 及必需项。
7. **不入 workspace**：前端不作为 Cargo crate，`ls crates \| wc -l` → 22。

## 11. 实施状态

| 项 | 状态 | 落点 |
|-----|------|------|
| React Flow + ELK.js 工作台 | 已实现 | `frontend/visualization-workspace/src/` |
| 只读 bundle 契约 v0.1 | 已实现 | `crates/abe-cli/src/workspace.rs:24` `BUNDLE_SCHEMA_VERSION` |
| `abe workspace bundle` CLI | 已实现 | `crates/abe-cli/src/main.rs:1172` `run_workspace_bundle` |
| 前端 CI job | 已实现 | `.github/workflows/frontend.yml` |
| Bundle 契约校验（10 项 vitest） | 已实现 | `frontend/visualization-workspace/src/bundle.test.ts` |
| 只读断言 | 已实现 | `frontend/visualization-workspace/scripts/check-read-only.mjs` |

---\n本规范由 ABE-VIS-001 §12 第 5 份配套规范生成，对应 ABE-ADR-012 决策 1-10 的 UI/UX 形式化。