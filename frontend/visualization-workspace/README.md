# ABE 交互式模型工作台（Phase 2）

ABE-VIS-001 §9 的 **Phase 2 载体**：React Flow + ELK.js 的只读模型工作台。
授权依据是 [`docs/adr/ABE-ADR-012-frontend-visualization-workspace.md`](../../docs/adr/ABE-ADR-012-frontend-visualization-workspace.md)
（`Accepted`，2026-11-29，BryanTianjx 签署）。当前阶段的交互式可视化范围以
[`ABE-ADR-014`](../../docs/adr/ABE-ADR-014-web-tui-visualization-architecture.md)
（`Accepted`，2026-12-26，维护者明确决策）为准；
[`ABE-VIS-005`](../../docs/specifications/ABE-VIS-005_Web_TUI_Visualization_Architecture_R1.0.md)
的「Web UI + TUI 双入口」提案已被 ADR-014 取代（Superseded / Historical）。

本目录仅包含浏览器 Web UI，不是桌面客户端，也不包含 TUI。TUI 的设计与实施不属于本目录。

**当前交付范围：TUI-only。** ADR-014 已把本阶段收敛为 TUI-only，Web UI 不属于当前阶段交付范围，本目录仅作为历史 / 实验性资产保留，不再作为当前交付物推进；也不建设桌面 GUI。本 README 描述的是该目录**现状**（ABE-ADR-012 的只读约束仍然有效），不是当前阶段的交付计划。

## 1. 只读约束（强制，非建议）

**可视化产物不是事实来源。** 本工作台**没有**、也不得有写回 Canonical IR 的通道：

| 依据 | 约束 | 本仓库中的落点 |
| --- | --- | --- |
| ABE-ADR-011 决策 1 | Canonical IR 是唯一权威行为语义，可视化为派生视图 | 所有模型字段来自 `abe workspace bundle` 的只读 bundle |
| ABE-VIS-001 §3.2 | 前端消费 IR / 派生视图，不得成为事实来源 | 唯一数据流 `Canonical IR → 只读 bundle → 前端`（单向，前端是叶子） |
| ABE-ADR-012 决策 3 | 前端不得解析 / 编辑 / 生成 / 提交 IR，不得调用写接口 | `npm run check:read-only` 断言源码无写请求、无 IR 写入模型 |
| ABE-ADR-012 决策 7 | 前端不得自算 Conformance / 覆盖率 / 证据等级 | 判定、覆盖率、诊断全部取自 Rust 侧产物，逐字渲染 |
| ABE-ADR-012 决策 9 | bundle 契约 `abe-workspace-bundle/v0.1`，无版本拒绝加载 | `src/bundle.ts` 在缺少版本或 `writes_back_to_ir != false` 时抛错 |

另：`PASS` 只表示**模型检查**未发现阻断级诊断，**不等于运行时正确**
（ABE-VIS-001 §3.5）。运行时与符合性结论须由 `abe trace` / `abe assurance` /
`abe conformance` 产出，工作台只展示、不重算。

## 2. 功能（对应 ABE-VIS-02 判据 2）

| 功能 | 界面位置 | 数据来源 |
| --- | --- | --- |
| 节点关系浏览 | 「节点关系」页：视图切换 + React Flow 画布 + ELK 布局 | `views[].artifact.nodes/edges` |
| 多模型导航 | 左侧模型列表（模型 / 版本 / 摘要 / 校验状态） | `models[]` |
| 模型版本比较 | 「版本比较」页：同包版本或跨模型，含元素普查增量与逐视图差异 | `comparisons[]`（Rust 侧计算） |
| 追溯关系展示 | 图上点选节点后的右侧面板 + 「追溯关系」页（跨视图反向索引） | `trace_index` / `nodes[].ir_element_ref` |
| 诊断与验证结果展示 | 「诊断与验证」页：状态、阻断/警告数、Schema 校验口径、诊断条目 | `validation` |

## 2.1 视图类型映射表（Issue #60）

前端不自行命名视图：`src/types.ts` 的 `VIEW_KIND_REGISTRY` 是**唯一**映射表，
每一行给出四个列——ViewKind、用户显示名、视图类别、artifact 形态。
表项与 Rust 侧 `abe_model::visualization::ViewKind`（7 个变体）一一对应，
`viewKindInfo()` 对未知 ViewKind **抛错**（fail-closed），不得静默映射为 MSC / SDL 原生视图。

| ViewKind | 用户显示名 | 视图类别 | artifact 形态 |
| --- | --- | --- | --- |
| `sequence` | Sequence / Interaction | ir_derived | 派生图形投影（Interactive Graph Projection） |
| `state` | State Machine | ir_derived | 派生图形投影（Interactive Graph Projection） |
| `flowchart` | Flowchart | ir_derived | 派生图形投影（Interactive Graph Projection） |
| `activity` | Activity | ir_derived | 派生图形投影（Interactive Graph Projection） |
| `workflow` | Workflow | ir_derived | 派生图形投影（Interactive Graph Projection） |
| `architecture` | Architecture | engineering_facts | 派生图形投影（Interactive Graph Projection） |
| `dependency` | Dependency | engineering_facts | 派生图形投影（Interactive Graph Projection） |

**原生工件与派生投影的区分**：原生模型工件（如 MSC / SDL / BPMN）由 `is_native_artifact`
标志区分，画布与视图切换器据此标注「Native model artifact」或
「Interactive Graph Projection」，任何 React Flow 关系图都**不得**显示为原生模型编辑器。

> 契约边界：Bundle v0.1 **不携带**模型的原生工件族（MSC / SDL / BPMN 等）字段，
> 因此该族无法出现在视图级映射表中；新增该字段属于契约升级，需要另立版本与 ADR
> （见 Issue #60 的非目标约束）。工作台据此只区分「原生工件」与「派生投影」两态。

## 3. 运行

前置：仓库根目录已构建 CLI（`cargo build -p abe-cli`）。

```bash
cd frontend/visualization-workspace
npm ci                 # 安装锁定版本的依赖
npm run data           # 由 Canonical IR 生成只读 bundle（需要 abe 二进制）
npm run dev            # http://localhost:5173
```

> **WSL 环境要求：`node` 与 `npm` 必须来自同一套工具链。**
> 若 `command -v node npm` 显示 `npm` 指向 Windows 版（`/mnt/c/Program Files/nodejs/npm`），
> 则 `npm run` 会经由 `cmd.exe` 执行脚本，表现为「'tsc' 不是内部或外部命令」（其实依赖已装好），
> 且 `ABE_BIN=/home/...` 这类 WSL 路径对脚本不可见。先把与 node 同目录的 npm 前置到 PATH 再装：
>
> ```bash
> export PATH="$(dirname "$(command -v node)"):$PATH"
> rm -rf node_modules && npm ci --no-audit --no-fund
> ```
>
> 验收信号：`ls node_modules/.bin | grep -c '\.cmd$'` 应为 `0`（POSIX shim）。

abe 二进制不在默认 `target/debug/` 时，用 `ABE_BIN` 指定：

```bash
ABE_BIN=/path/to/abe npm run data
```

一条命令跑齐四项门禁（typecheck + vitest + 只读断言 + 构建）：`npm run verify`。

`npm run data` 调用的就是 Rust 侧的只读子命令：

```bash
abe workspace bundle \
  --model examples/tool-agent/canonical-ir.json \
  --model examples/durable-toolcall/canonical-ir.json \
  --model examples/research-agent/canonical-ir.json \
  --model frontend/visualization-workspace/fixtures/tool-agent-v2.canonical-ir.json \
  --out frontend/visualization-workspace/public/workspace-bundle.json
```

`fixtures/tool-agent-v2.canonical-ir.json` 是 `examples/tool-agent` 的 v0.2.0 变体
（同 `package_id`，改 `behavior_version` 与一个状态名），用于演示**同包版本比较**。

bundle 是派生数据，**不入库**（`.gitignore`）；缺失时 UI 显式报错并提示生成方式，
不会退回到「猜一份模型状态」。

## 4. 质量门禁

```bash
npm run typecheck       # tsc --noEmit
npm run test            # vitest：8 个测试文件 / 78 项（含 bundle 契约校验与组件渲染测试）
npm run check:read-only # 只读断言（判据 3，可在 CI 执行）
npx vite build          # 静态站点产物 dist/
```

CI：`.github/workflows/frontend.yml`，触发条件 `paths: ['frontend/**']`，
与 Rust 门禁并行且**不替代、不放宽** Rust 门禁（ABE-ADR-012 决策 5）。

## 5. 目录

```
frontend/visualization-workspace/
├── fixtures/              # 版本比较演示用的第二版本 IR（只读输入）
├── scripts/
│   ├── build-bundle.mjs   # 生成只读 bundle（仅调用读接口）
│   └── check-read-only.mjs# 只读断言（CI 可执行）
├── src/
│   ├── bundle.ts          # 契约校验（版本必填 / 禁写回 / 锚点必填 / artifact kind 已知）
│   ├── types.ts           # 只读侧类型
│   ├── layout.ts          # ELK 布局（只决定像素位置）
│   └── components/        # 导航、图、追溯、比较、诊断
└── package.json
```

前端**不是** Cargo crate，不在 `[workspace] members` 内（`ls crates | wc -l` 仍为 22），
也不引入 Tauri / Electron 等桌面运行时（ABE-ADR-012 决策 2、4）；本目录只负责 Web 客户端。
