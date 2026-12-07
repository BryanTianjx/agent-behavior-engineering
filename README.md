# ABE — Agent Behavior Engineering & Assurance System

独立的 Agent 行为建模、分析、验证、编译与可信保证基础设施。

> **ABE 不内嵌 Agent Loop**，不负责模型推理、任务调度、ToolCall 执行或外部副作用。
> 它以 **Canonical Behavior IR** 为唯一权威行为语义，以多范式 Backend 提供建模视图，
> 以 Validator / Verifier 提供分层保证，以 Behavior Compiler 生成 Runtime Contract，
> 以 Assurance 形成执行符合性闭环。

## 依据文档

| 审计报告 | 内容 |
| --- | --- |
| [工程审计报告索引](docs/audits/README.md) | ABE-AUD-001 至 ABE-AUD-005 审计报告、基线与整改 Issue 索引 |

| 文档 | 内容 |
| --- | --- |
| [ABE-ARCH-001](docs/specifications/ABE-ARCH-001_Agent_Behavior_Engineering_Assurance_Architecture_R1.0.pdf) | 总体架构设计与最终方案 R1.0 |
| [ABE-ENG-001](docs/specifications/ABE-ENG-001_Independent_Project_Architecture_Technology_Engineering_Spec_R1.0.pdf) | 独立项目总体架构、技术选型与工程实施规范 R1.0 |
| [ABE-IMPL-001](docs/specifications/ABE-IMPL-001_Agent_Behavior_Engineering_Assurance_Implementation_R1.0.pdf) | 实施路线图、工程分解与验收方案 R1.0 |
| [ABE Development & Release Roadmap R1.0](docs/roadmaps/ABE-Development-and-Release-Roadmap_R1.0.md) | E0–E6 能力路线与 R0–R3 发布里程碑、依赖顺序和 Release Gate |\n| [ABE-DES-001](docs/architecture/ABE-DES-001_Design-Principles-and-Architectural-Boundaries_R1.0.md) | 设计原则、职责边界、工程判据、收益与风险 R1.0（补充性设计基线） |
| [ABE-VIS-001](docs/specifications/ABE-VIS-001_Visualization_Subsystem_Architecture_R1.0.md) | 可视化子系统总体设计方案 R1.0 |

## 核心原则

- **Runtime-independent**：没有 Codex / Hermes / Claude 也能完成建模、静态验证与契约生成。
- **Model-neutral**：Canonical IR 不绑定任何外部工具 AST。
- **Canonical-IR-first**：MSC / SDL / BPMN 是派生视图，不是事实来源。
- **Evidence-driven**：结论必须绑定证据、来源可信度与假设边界。
- **Fail-closed**：验证缺失、工具不可用、超时与未知结论一律不得当作通过。

## 快速开始

```bash
# 构建与质量门禁
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo build --workspace
cargo test --workspace

# 端到端 PoC：验证 → 生成模型 → 跨模型检查 → 编译契约 → 运行时 → 符合性
./target/debug/abe validate --ir examples/tool-agent/canonical-ir.json
./target/debug/abe model generate --ir examples/tool-agent/canonical-ir.json --backend msc
./target/debug/abe model generate --ir examples/tool-agent/canonical-ir.json --backend sdl
./target/debug/abe model generate --ir examples/tool-agent/canonical-ir.json --backend bpmn
# 可视化：7 个视图 × 4 种格式（Mermaid / SVG / PNG / PDF）
./target/debug/abe visualize --ir examples/tool-agent/canonical-ir.json
./target/debug/abe visualize --ir examples/tool-agent/canonical-ir.json \
  --view all --format mermaid,svg,png,pdf --architecture-root .
# 只渲染架构 / 依赖视图（来源是 crates/*/Cargo.toml 的机器可读依赖事实）
./target/debug/abe visualize --view architecture,dependency --architecture-root .
# 打印节点级追溯索引（node_id ⇄ ir_element_ref）
./target/debug/abe visualize --ir examples/tool-agent/canonical-ir.json --view state --json

# 跨模型一致性检查（CV-002 / CV-003 / CV-004 / CV-009）
./target/debug/abe cross-check \
  --ir examples/tool-agent/canonical-ir.json \
  --msc examples/tool-agent/generated/msc/msc.tool-agent \
  --sdl examples/tool-agent/generated/sdl/sdl.tool-agent \
  --bpmn examples/tool-agent/generated/bpmn/bpmn.tool-agent \
  --contract examples/tool-agent/generated/tool-agent.contract.json

./target/debug/abe compile --ir examples/tool-agent/canonical-ir.json --target-runtime reference

# 参考 Runtime：强制执行契约（缺 capability / 非法状态会被拒绝）
./target/debug/abe run \
  --contract examples/tool-agent/generated/tool-agent.contract.json \
  --grant-capability tool.read

./target/debug/abe conformance \
  --contract examples/tool-agent/generated/tool-agent.contract.json \
  --events   examples/tool-agent/fixtures/success/events.json \
  --evidence examples/tool-agent/fixtures/success/evidence.json
```

## 仓库结构

```
abe/
├── Cargo.toml              # Cargo Workspace（22 个 crate）
├── rust-toolchain.toml     # 工具链锁定
├── .cargo/config.toml      # 可复现构建配置
├── crates/                 # 22 个 crate，依赖方向严格分层
├── schemas/                # Canonical IR / Profile / Contract / Evidence 的 JSON Schema
├── examples/               # tool-agent / research-agent / durable-toolcall
├── fixtures/               # valid / invalid / expected-diagnostics / golden
├── integrations/           # runtime-contract / codex / hermes / claude / generic
├── tools/                  # 外部工具（antlr / opengeode / tla / alloy）
└── docs/                   # specifications / adr / guides / architecture
```

## Crate 分层

依赖方向严格单向，**Domain / IR 不得依赖 API、Storage、具体 Backend 或第三方 CLI**
（ABE-ENG-001 §5.1）：

```
L0  abe-core
     ├── abe-domain  abe-diagnostics
L2       ├── abe-ir  abe-model  abe-contract  abe-evidence
L3            ├── abe-schema  abe-validator  abe-transform
L4                 ├── abe-backend-msc/sdl/bpmn  abe-analysis-petri  abe-formal-tla/alloy
L5                      ├── abe-compiler  abe-conformance  abe-project
L6                           └── abe-storage
L7                                └── abe-api  abe-cli
```

`abe-model` 另含**可视化层**（`VisualizationBackend`）：原生格式为权威产物，
Mermaid 等仅为派生视图（见 [ABE-ADR-011](docs/adr/ABE-ADR-011-native-formats-and-derived-visualization.md)）。

## CLI 命令

| 命令 | 用途 |
| --- | --- |
| `abe init` | 创建项目骨架（生成 `abe.project.yaml`） |
| `abe validate` | Schema + 语义验证（`--strict`、`--json`） |
| `abe model generate` | 生成 MSC / SDL / BPMN 原生模型视图 |
| `abe model check` | 解析 / 检查模型 |
| `abe cross-check` | 跨模型一致性检查（CV-002/003/004/009） |
| `abe run` | 运行参考 Runtime（强制执行契约并产出事件与证据） |
| `abe visualize` | 派生可视化视图：7 视图（sequence/state/flowchart/activity/workflow/architecture/dependency）× 4 格式（mermaid/svg/png/pdf），节点可回溯到 IR |
| `abe verify` | 形式化验证（`--verifier tla\|alloy`） |
| `abe compile` | 生成 Runtime Contract + Mapping Manifest |
| `abe conformance` | 执行轨迹符合性检查 |
| `abe report` | 汇总 Assurance 报告 |

## 当前状态

工程基线（E0 Repo Bootstrap）已达成：干净环境构建与测试通过，仓库结构、CI 与文档模板就位。

| 阶段 | 状态 |
| --- | --- |
| E0 Repo Bootstrap | ✅ 完成 |
| E1 IR Foundation | ✅ 完成（IR / Schema / Validator / 负向 Fixture 矩阵已实现） |
| E2 Modeling PoC | ✅ 完成（三 Backend + Cross-model Validator CV-001…CV-010 全部 10 条已实现） |
| E3 Assurance PoC | 🟡 进行中（TLA+ / Alloy 工具链已锁版并登记摘要；投影语义完备性已补强。**真实工具尚未在本机执行过**，`abe verify` 仍返回 `UNKNOWN`） |
| E4 Contract & Runtime | ✅ 完成（Compiler + 参考 Runtime 强制执行已实现） |
| E5 Evidence & Conformance | ✅ 完成（Evidence / Conformance 四态 + 负向检测面已实现） |
| E6 Integration Release | 🟡 进行中（`integrations/` 下 codex / hermes / claude / generic / runtime-contract 五套接入契约与样例已落地；**尚无采集器/适配器**，这些目录的 `enforced_features` 为空） |

**未实现的部分明确标注为未实现**：`formal verify` 在外部工具未安装时返回 `UNKNOWN`，
绝不当作通过（fail-closed）。`integrations/*/` 目前只有接入契约与样例，没有真实采集器，
因此符合性结论不会因此判定任何外部 Runtime 符合。

## 贡献与治理

见 [CONTRIBUTING.md](CONTRIBUTING.md)、[SECURITY.md](SECURITY.md)、
[docs/adr/](docs/adr/) 与 [CHANGELOG.md](CHANGELOG.md)。

默认**不自动 commit、push、merge 或 release**；由维护者显式批准。

## 许可证

Apache-2.0，见 [LICENSE](LICENSE)。
