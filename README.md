# JIANMU（建木）— Agent Behavior Engineering

**JIANMU（建木）是 ABE 项目的产品品牌。**

> **Behavior by Design.** 让智能行为有章可循，让 Agent 执行可信可证。
>
> Agent Behavior Engineering & Assurance Platform

**面向自主 Agent 的行为建模、验证、契约编译与可信保证基础设施。**

ABE（Agent Behavior Engineering）将 Agent 的行为定义为可审查、可验证、可追溯的工程模型，并将模型转换为可供 Runtime 强制执行的行为契约，再通过执行事件与证据进行符合性分析。

> **ABE 不是 Agent Runtime，也不是 Agent Orchestrator。**
> ABE 不负责 LLM 推理、Agent Loop、任务规划与调度，也不直接执行外部 ToolCall 或业务副作用。它为 Agent 系统提供独立于具体模型和 Runtime 的行为工程与 Assurance 能力。

[品牌基础规范](docs/brand/JIANMU-BRAND-001_Brand-Foundation_R1.0.md) · [架构设计](docs/specifications/ABE-ARCH-001_Agent_Behavior_Engineering_Assurance_Architecture_R1.0.pdf) · [开发路线图](docs/roadmaps/ABE-Development-and-Release-Roadmap_R1.0.md) · [ADR](docs/adr/) · [工程审计](docs/audits/README.md)

---

## 项目状态

<em>当前项目处于持续工程开发阶段，不应视为生产就绪产品。</em>

| 维度 | 当前状态 |
| --- | --- |
| 项目定位 | 独立的 Agent 行为建模与 Assurance 基础设施 |
| 主要实现语言 | Rust |
| Workspace | 22 个 Crate |
| Canonical Behavior IR | 已建立 |
| 建模后端 | MSC、SDL、BPMN |
| 跨模型一致性检查 | CV-001 至 CV-010 已实现 |
| Contract Compiler / Reference Runtime | 基础能力已实现 |
| Evidence / Conformance | 基础能力已实现；可信验证仍有审计整改项 |
| 形式化验证 | Petri 分析已实现；TLA+ / Alloy CI 检查任务通过，但投影性质编码与工具工件完整性仍有审计整改项；未编码性质不得视为已验证 |
| 外部 Runtime Integration | 通用事件收集 / 适配基础组件、接入契约与样例已建立；面向真实第三方 Runtime 的 Collector / Adapter 尚未完成端到端验收 |
| 生产就绪状态 | **Not Ready** |

最新正式工程审计为 [ABE-AUD-005 R1.0](docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md)。该审计结论为 **NOT READY**，识别出 P0、P1 和 P2 整改项。审计报告记录了审计基线、代码证据、CI 运行结果及关联 GitHub Issues。请以审计报告和当前 CI 为准，不要仅依据本 README 的阶段标签判断质量门禁是否通过。

## ABE 解决什么问题

Agent 系统的行为通常散落在 Prompt、应用代码、工具定义、Runtime 状态和执行日志中。这使行为难以统一表达，也难以回答以下问题：

- Agent 在什么状态下可以执行某个动作？
- 动作之间有哪些前置条件、顺序约束和失败路径？
- 不同建模视图是否表达了相同的行为语义？
- 行为模型如何转换为 Runtime 可执行或可检查的契约？
- 实际执行是否符合预先定义的行为约束？
- 一项符合性结论依赖哪些事件、证据、信任假设和验证结果？

ABE 将这些问题拆分为可独立治理的工程阶段：

1. **定义行为**：使用 Canonical Behavior IR 表达权威行为语义。
2. **生成视图**：从 IR 派生 MSC、SDL、BPMN 等模型。
3. **验证模型**：执行 Schema、语义、跨模型和形式化检查。
4. **编译契约**：将已验证行为模型转换为 Runtime Contract。
5. **采集证据**：由 Runtime 集成层采集执行事件并形成 Evidence。
6. **检查符合性**：由 Consumer 根据契约、事件和可信证据得出 Conformance 结论。

## 设计原则

| 原则 | 工程含义 |
| --- | --- |
| **Canonical-IR-first** | Canonical Behavior IR 是唯一权威行为语义来源；MSC / SDL / BPMN 是派生视图。 |
| **Runtime-independent** | 建模、静态验证和契约生成不依赖某个特定 Agent Runtime。 |
| **Model-neutral** | IR 不绑定外部建模工具的 AST 或内部数据结构。 |
| **Separation of Concerns** | 行为建模、验证、编译、Runtime 执行、证据采集和符合性判断具有明确边界。 |
| **Evidence-driven** | 结论必须能够追溯到证据、来源、验证过程和适用假设。 |
| **Consumer-verified Trust** | Evidence 的可信等级必须由 Consumer 根据 Producer 身份、签名、完整性、关联关系和 Trust Policy 独立验证；不得采信 Producer 自报等级。 |
| **End-to-end Provenance** | IR、Contract、Execution、Runtime Event、Evidence 与 Conformance Verdict 必须保持可验证关联；链路缺失时降低结论，不得推断补齐。 |
| **Fail-closed** | UNKNOWN、TIMEOUT、TOOL_ERROR、SKIPPED、NOT RUN 或证据缺失均不得被解释为 PASS / VERIFIED。 |
| **Explicit Semantics** | 转换必须显式声明映射关系、假设和语义损失，不得静默丢弃行为语义。 |
| **Capability-oriented** | 契约声明所需能力；实际授权和能力执行由外部 Runtime / Security 层负责。 |

本节为现有架构规范与已签署 ADR 的原则摘要，不表示 [ABE-DES-001 R1.0](docs/architecture/ABE-DES-001_Design-Principles-and-Architectural-Boundaries_R1.0.md) 已成为正式 Accepted 基线。该文档当前状态为 **Under Review**，技术评审建议 Conditional Acceptance，仍待维护者签署及整改闭环；如有冲突，以正式上位规范和已签署 ADR 为准。

## 架构概览

```text
             Agent / Application / Runtime
                         |
             Runtime Adapter / Collector
                  (integration boundary)
                         |
             Runtime Events + Evidence
                         |
             Consumer Verification
                         |
                Conformance Analysis
                         ^
                         |
Canonical Behavior IR --+----------------------+
       |                 |                      |
       v                 v                      v
   Validator       Model Backends          Analyzer
       |            MSC / SDL / BPMN      Petri / TLA+ / Alloy
       |                 |                      |
       +-----------------+----------------------+
                         |
                  Behavior Compiler
                         |
                  Runtime Contract
                         |
                Reference Runtime
```

上图表达目标职责边界，不代表所有外部 Runtime 集成和可信证据链路均已完成。执行事件由外部 Runtime 及其 Adapter / Collector 产生和采集，ABE 负责接收、校验、关联与符合性判定。仓库已有通用 Collector / Adapter 基础组件，但尚无 Hermes、Codex 或 Claude 等真实第三方 Runtime Hook 的端到端验收。Reference Runtime 用于验证 ABE 契约及参考语义，不能替代真实第三方 Runtime 的集成验收。

### 关键架构边界

- Canonical IR 是行为语义事实来源；Backend 不得反向成为 IR 的事实来源。
- Domain / IR 层不得依赖 API、Storage、具体 Backend 或第三方 CLI。
- 外部工具必须通过受控 Adapter 接入，并声明版本、能力、超时、资源限制和可复现信息。
- 模型文件及外部工具输出均视为不可信输入；不得执行模型中携带的脚本、宏或任意命令。
- Evidence Digest 可用于内容完整性校验，但不能单独证明 Producer 身份或签名真实性。
- Runtime 自报字段不能替代 Consumer 独立验证。

## 核心能力

| 能力域 | 主要职责 | 当前实现说明 |
| --- | --- | --- |
| Canonical Behavior IR | 统一表达 Agent 行为、状态、动作、迁移和约束 | 基础模型与 Schema 已建立 |
| Schema / Semantic Validation | 结构校验、语义规则、诊断与负向测试 | 已实现，持续补充规则和测试 |
| Model Backends | 生成和解析 MSC、SDL、BPMN 模型视图 | 三类 Backend 已进入工程实现 |
| Cross-model Validation | 检查 IR 与多种模型视图之间的一致性 | CV-001…CV-010 已实现 |
| Analysis / Formal Methods | Petri 网分析、TLA+、Alloy 工具链接入 | 外部形式化工具真实执行仍需验收 |
| Behavior Compiler | 将行为模型编译为 Runtime Contract 和映射信息 | 基础能力已实现 |
| Reference Runtime | 为 Contract 提供参考执行语义 | 不等同于真实外部 Runtime |
| Evidence / Conformance | 组织执行事件、证据并检查符合性 | 基础能力已实现；信任验证存在未关闭审计项 |
| Storage / Project | 项目包、工件和相关数据管理 | 已实现；安全边界持续审计 |
| CLI / API | 提供命令行和服务接口 | 已建立 |
| Visualization | 从模型派生结构化可视化视图 | CLI 静态图形导出已实现；当前交互式可视化交付范围为 TUI-only，TUI 尚待实施；Web UI 不属于当前阶段交付范围 |
| Runtime Integrations | 对接外部 Agent Runtime 并采集执行事实 | 通用基础组件、接入契约与样例已存在；真实第三方 Runtime Hook / Adapter 尚未完成端到端验收 |

## 开发阶段与发布路线

ABE 使用两条相互独立的进度轴：

- **E0–E6 能力阶段**：描述架构能力的建设进度。
- **R0–R3 发布里程碑**：描述产品交付和发布成熟度。

阶段能力已实现，不代表相关安全、可信性或生产发布门禁已经通过。

| 能力阶段 | 主题 | 当前状态 |
| --- | --- | --- |
| E0 | Repository Bootstrap | 完成 |
| E1 | IR Foundation | 完成 |
| E2 | Modeling PoC | 完成 |
| E3 | Assurance PoC | 进行中；TLA+ / Alloy CI 检查任务已通过，但性质编码覆盖与工具工件完整性仍需整改验收 |
| E4 | Contract & Runtime | 基础能力完成；仍有审计整改项 |
| E5 | Evidence & Conformance | 基础能力完成；可信验证闭环仍有审计整改项 |
| E6 | Integration Release | 进行中；通用 Collector / Adapter 基础组件已存在，真实第三方 Runtime Hook / Adapter 的端到端证据尚未建立 |

| 发布里程碑 | 目标 |
| --- | --- |
| R0 — Developer Preview | 可安装、可运行、可复现的核心建模与契约工具 |
| R1 — Assurance Preview | 具备可复核的信任语义、验证深度和证据质量 |
| R2 — Production Candidate | 至少一个真实 Runtime 的端到端可信符合性验证 |
| R3 — Production Release | 完成独立审计、发布供应链、兼容性和运维治理 |

详细范围、依赖关系和退出条件见 [ABE Development & Release Roadmap](docs/roadmaps/ABE-Development-and-Release-Roadmap_R1.0.md)。

## 快速开始

### 环境要求

- **主要开发与本地部署环境：Windows 11 + WSL2 + Ubuntu。** 源码检出、Rust 工具链、构建、测试、静态分析及本地服务均在 WSL2 Linux 环境中执行。
- Rust toolchain：以仓库根目录的 `rust-toolchain.toml` 为准。
- Cargo：随 Rust toolchain 安装。
- Git：在 WSL2 内用于获取源码和执行版本管理。
- TLA+ / Alloy：仅在需要执行相应形式化验证时安装；工具缺失或未执行时，结果不能视为验证通过。
- CI 仍以原生 Linux runner 为主要验证基线，并保留 Windows runner 做跨平台兼容性回归；CI 平台矩阵不因本地开发环境调整而缩减。

完整环境准备、源码目录、构建、测试和本地部署约束见 [WSL2 开发与部署指南](docs/guides/wsl2-development-and-deployment.md)。

### 获取源码并构建

```bash
git clone https://github.com/BryanTianjx/agent-behavior-engineering.git
cd agent-behavior-engineering

rustup show
cargo build --workspace
cargo test --workspace
```

### 运行 CLI

构建完成后，可通过 Workspace 生成的 `abe` 可执行文件运行命令。以下示例以仓库根目录为当前工作目录：

```bash
# 查看命令帮助
./target/debug/abe --help

# 校验 Canonical IR
./target/debug/abe validate \
  --ir examples/tool-agent/canonical-ir.json

# 从 IR 生成 MSC / SDL / BPMN 模型视图
./target/debug/abe model generate \
  --ir examples/tool-agent/canonical-ir.json \
  --backend msc

./target/debug/abe model generate \
  --ir examples/tool-agent/canonical-ir.json \
  --backend sdl

./target/debug/abe model generate \
  --ir examples/tool-agent/canonical-ir.json \
  --backend bpmn

# 编译 Runtime Contract
./target/debug/abe compile \
  --ir examples/tool-agent/canonical-ir.json \
  --target-runtime reference
```

本项目的主要本地开发与运行基线为 WSL2 Ubuntu；请在 WSL2 shell 中使用 Linux 可执行文件路径。Windows 原生二进制仅用于明确指定的兼容性验证，不作为主要本地构建或部署路径。各命令的完整参数以 `abe <command> --help` 和仓库示例为准。

### 运行质量门禁

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo build --workspace
cargo test --workspace
```

在多个 Git worktree 并行开发时，不要直接复用共享的 Cargo `target/` 目录执行门禁。请使用仓库提供的隔离构建脚本：

```bash
tools/scripts/abe-gate.sh
```

具体规则见 [CONTRIBUTING.md](CONTRIBUTING.md) 和 [Worktree Dispatch Discipline](docs/guides/worktree-dispatch-discipline.md)。

## CLI 命令概览

| 命令 | 用途 |
| --- | --- |
| `abe init` | 初始化 ABE 项目 |
| `abe validate` | 执行 IR Schema 与语义验证 |
| `abe model generate` | 生成 MSC / SDL / BPMN 模型视图 |
| `abe model check` | 解析并检查模型 |
| `abe cross-check` | 执行跨模型一致性检查 |
| `abe compile` | 编译 Runtime Contract 和映射信息 |
| `abe run` | 运行参考 Runtime |
| `abe verify` | 执行 Petri 分析或 TLA+ / Alloy 验证；结果取决于性质是否编码及工具实际执行情况 |
| `abe conformance` | 根据 Contract、事件和 Evidence 检查符合性 |
| `abe trace` | 从 Runtime Events 重建执行时间线与动态视图 |
| `abe assurance` | 汇总符合性、覆盖率、信任保证和行为偏差分析 |
| `abe workspace bundle` | 生成只读工作台 Bundle |
| `abe schema` | 生成 Canonical IR Schema 兼容性报告并执行门禁 |
| `abe report` | 汇总 Assurance 报告 |
| `abe serve` | 启动 ABE REST API 服务 |
| `abe visualize` | 生成派生可视化视图 |

命令列表和参数可能随版本演进；请以当前构建产物的 CLI Help 为准。

## 仓库结构

```text
.
├── Cargo.toml
├── rust-toolchain.toml
├── .cargo/
├── crates/                 # 22 个 Rust Workspace Crate
├── frontend/               # 非 Cargo 前端资产（visualization-workspace）
├── schemas/                # IR、Profile、Contract、Evidence 等 Schema
├── examples/               # 可运行示例与行为模型
├── fixtures/               # 正向、负向、诊断和 Golden Fixtures
├── integrations/           # Runtime 接入契约与样例
├── tools/                  # 外部工具及工程脚本
├── docs/
│   ├── architecture/       # 架构设计
│   ├── adr/                # Architecture Decision Records
│   ├── audits/             # 正式工程审计与整改基线
│   ├── guides/             # 开发与使用指南
│   ├── roadmaps/           # 开发路线与发布里程碑
│   └── specifications/     # 项目规范与技术规格
├── CONTRIBUTING.md
├── SECURITY.md
├── CHANGELOG.md
├── LICENSE
└── NOTICE
```

### Workspace 分层

当前 Workspace 包含以下 22 个 Crate：

- **基础语义**：`abe-core`、`abe-domain`、`abe-diagnostics`
- **行为模型**：`abe-ir`、`abe-model`、`abe-schema`、`abe-validator`、`abe-transform`
- **建模与分析**：`abe-backend-msc`、`abe-backend-sdl`、`abe-backend-bpmn`、`abe-analysis-petri`、`abe-formal-tla`、`abe-formal-alloy`
- **执行与保证**：`abe-compiler`、`abe-contract`、`abe-evidence`、`abe-conformance`
- **项目与接口**：`abe-project`、`abe-storage`、`abe-api`、`abe-cli`

依赖方向和 crate 职责以各 Crate 的 `Cargo.toml`、模块文档及架构规范为准。新增依赖或调整分层边界必须遵循 ADR 治理。

## 质量、安全与审计

ABE 将测试结果、CI 状态和安全结论视为工程证据，而不是文档声明。

- **测试**：单元测试、集成测试、Schema Fixtures、跨模型检查及平台专项测试。
- **静态质量**：Rust formatting、Clippy、依赖审计及其他静态检查。
- **Fuzz / Mutation**：用于验证输入边界和测试有效性；只有实际执行并产生可审查报告才算有效证据。
- **形式化验证**：工具未安装、未执行、超时或返回 UNKNOWN 时，不得标记为通过。
- **供应链**：SBOM、许可证检查和外部工具制品校验必须使用真实输入并 fail-closed。
- **分支治理**：CI 运行成功不等于 GitHub 已启用 Required Status Checks；分支保护状态应单独核验。

### 最新审计

- [ABE-AUD-005 Full Engineering Audit R1.0](docs/audits/ABE-AUD-005_Full_Engineering_Audit_R1.0.md)
- [审计报告索引](docs/audits/README.md)
- [GitHub Issues](https://github.com/BryanTianjx/agent-behavior-engineering/issues)

审计报告中的未关闭问题是当前整改基线。不得将报告中的风险描述扩大为未经复现的漏洞，也不得将待验证项表述为已修复。

## 设计与工程文档

| 文档 | 说明 |
| --- | --- |
| [ABE-ARCH-001](docs/specifications/ABE-ARCH-001_Agent_Behavior_Engineering_Assurance_Architecture_R1.0.pdf) | 总体架构设计 |
| [ABE-ENG-001](docs/specifications/ABE-ENG-001_Independent_Project_Architecture_Technology_Engineering_Spec_R1.0.pdf) | 项目架构、技术选型与工程规范 |
| [ABE-IMPL-001](docs/specifications/ABE-IMPL-001_Agent_Behavior_Engineering_Assurance_Implementation_R1.0.pdf) | 实施方案与工程分解 |
| [ABE-DES-001](docs/architecture/ABE-DES-001_Design-Principles-and-Architectural-Boundaries_R1.0.md) | 设计原则与架构边界 |
| [ABE-VIS-001](docs/specifications/ABE-VIS-001_Visualization_Subsystem_Architecture_R1.0.md) | 可视化子系统总体设计（历史基线；当前交互界面范围以 ADR-014 为准） |
| [ABE-VIS-005](docs/specifications/ABE-VIS-005_Web_TUI_Visualization_Architecture_R1.0.md) | Web UI + TUI 双入口方案（已由 TUI-only 决策取代，仅保留历史记录） |
| [ABE-ADR-014](docs/adr/ABE-ADR-014-web-tui-visualization-architecture.md) | 当前 TUI-only 可视化范围与架构决策 |
| [Development & Release Roadmap](docs/roadmaps/ABE-Development-and-Release-Roadmap_R1.0.md) | 能力路线与发布里程碑 |
| [Architecture Decision Records](docs/adr/) | 架构决策及其演进记录 |
| [Engineering Audit Reports](docs/audits/) | 工程审计、风险发现与整改证据 |
| [ABE-ENG-001 R1.1 修订登记](docs/architecture/ABE-ENG-001-R1.1-revision-register.md) | 规范修订登记（`ABE-ENG-001-R1.1-REG`）：§5/§6/§14/§18 修订前后对照与生效边界。**R1.1 正文未修订、未发布，当前主线规范仍为 R1.0** |

## 参与贡献

欢迎通过 Issue 和 Pull Request 参与讨论、报告问题和提交改进。

提交变更前请阅读：

- [CONTRIBUTING.md](CONTRIBUTING.md)：开发环境、质量门禁、架构约束和提交规范。
- [SECURITY.md](SECURITY.md)：安全边界和漏洞报告方式。
- [CHANGELOG.md](CHANGELOG.md)：重要变更记录。
- [docs/adr/](docs/adr/)：重大架构决策流程。

涉及 Canonical IR 语义、依赖分层、Runtime Contract、Evidence Trust 或外部工具接入边界的变更，必须先完成相应设计评审和 ADR 更新。

## 许可证

本项目采用 [Apache License 2.0](LICENSE)。
