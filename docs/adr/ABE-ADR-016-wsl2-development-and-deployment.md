# ABE-ADR-016 — WSL2 Development and Local Deployment Baseline

- 状态：**Accepted**（维护者明确决策；2026-12-26）
- 决策日期：2026-12-26
- 决策主题：将 WSL2 Ubuntu 确立为 ABE 的主要本地开发、验证与部署环境
- 上位依据：ABE-ADR-002（模块化单体）、ABE-ADR-006（形式化工具执行）、ABE-ADR-010（CLI/API 优先）
- 关联规范：[WSL2 开发与部署指南](../guides/wsl2-development-and-deployment.md)、[CONTRIBUTING.md](../../CONTRIBUTING.md)

## 1. 背景

ABE 主要由 Rust Workspace、CLI/API、外部形式化工具、工程脚本和本地集成服务组成。为减少 Windows / Linux 双重工具链、路径、权限和构建产物差异，项目需要确定唯一的主要本地工程环境。

维护者于 2026-12-26 明确要求将开发环境和部署环境调整为 WSL2。本 ADR 固化该决策，并定义本地环境、CI 环境与未来生产部署之间的边界。

## 2. 决策

### D1 — 主要开发环境

- 主要开发环境为 **Windows Host + WSL2 + Ubuntu**。
- 源码检出、Git 操作、Rustup / Rust toolchain、Cargo、构建、测试、格式化、Clippy、Fuzz / Mutation、形式化工具及工程脚本均在 WSL2 Linux distribution 内执行。
- Windows Host 负责承载终端、编辑器、文件浏览器和 WSL2 集成，不作为主要构建执行环境。
- Windows 原生构建只用于明确要求的跨平台兼容性验证，不与 WSL2 Linux 构建混为同一证据。

### D2 — 源码与构建产物位置

- ABE Git checkout 必须位于 WSL2 Linux 文件系统，例如 `~/src/agent-behavior-engineering`。
- 不将 `/mnt/c`、`/mnt/d` 等 Windows 挂载目录作为日常源码、Cargo registry cache 或 `target/` 构建目录。
- 每个并行 Git worktree 继续遵守独立 `CARGO_TARGET_DIR` 规则；不得跨 Linux / Windows 工具链共享 Cargo 构建产物。
- 文件访问可通过 Windows 的 WSL 文件访问能力进行，但工程命令应从 WSL2 Linux shell 发起。

### D3 — 本地部署环境

- ABE CLI、TUI（实现后）、REST API 服务、Runtime Adapter、测试依赖及开发期集成服务的主要本地运行 / 部署环境为 WSL2 Ubuntu。
- Linux 可执行文件、进程、文件权限、Unix socket、信号和路径语义以 WSL2 Linux 环境为准。
- 服务默认仅绑定 loopback（如 `127.0.0.1`）；需要 LAN 或外部访问时，必须另行评估 WSL2 网络模式、Windows 防火墙、身份认证和暴露面，不得因端口转发默认存在而假定服务安全可达。
- 本 ADR 规定的是本地开发、集成和本地部署环境；**不自动定义 R3 Production Release 的生产部署拓扑**。生产环境的 Linux 发行版、容器编排、网络、安全、持久化、备份和运维策略仍须单独设计与验收。

### D4 — CI 与跨平台验证

- GitHub Actions 的 Linux runner 是主要自动化验证基线；本地 WSL2 不替代原生 Linux CI。
- 现有 Windows runner / Windows 专项作业继续保留，用于验证 Windows 路径、文件系统、进程、权限和其他平台差异。
- 不得仅因本地开发环境统一为 WSL2 而删除 Windows CI、Windows Storage suite 或跨平台负向测试。
- CI runner 的平台矩阵和 Required Checks 变更必须独立评估，不由本 ADR 自动授权。

### D5 — 工具链与可复现性

- Rust 版本和组件以仓库 `rust-toolchain.toml` 为准；必须在 WSL2 内安装并记录实际版本。
- 外部工具（TLA+、Alloy、Graphviz 等）应按项目工具规范安装在 WSL2 环境，记录版本、来源和摘要；不得假定 Windows PATH 与 WSL2 PATH 自动一致。
- 环境相关测试必须记录发行版、WSL 版本、内核、Rust 工具链和外部工具版本。
- 不得将本机 WSL2 的成功执行直接描述为所有 Linux 发行版或生产环境均已验证。

## 3. 环境模型

```mermaid
flowchart TB
    WIN["Windows Host"]
    WSL["WSL2 Ubuntu"]
    SRC["Git Checkout / Worktrees"]
    RUST["Rust Toolchain / Cargo"]
    BUILD["Build / Test / Quality Gates"]
    LOCAL["ABE CLI / TUI / API / Local Adapters"]
    CI_LINUX["GitHub Actions: Linux Runner"]
    CI_WIN["GitHub Actions: Windows Runner"]

    WIN --> WSL
    WSL --> SRC
    SRC --> RUST
    RUST --> BUILD
    BUILD --> LOCAL
    BUILD --> CI_LINUX
    BUILD --> CI_WIN
```

## 4. 实施与验收状态

| 项目 | 状态 | 说明 |
| --- | --- | --- |
| WSL2 Ubuntu 作为主要开发环境 | Accepted | 维护者明确决策；规范已确立，尚需逐项核验仓库脚本与文档 |
| WSL2 Ubuntu 作为本地部署环境 | Accepted | 适用于本地 CLI / TUI / API / Adapter 与集成服务 |
| 源码位于 WSL2 Linux filesystem | Required | 不以 Windows mounted filesystem 作为日常 checkout / build 根目录 |
| Linux CI 主要基线 | 保持 | 原生 GitHub Linux runner 继续提供 CI 证据 |
| Windows CI 兼容性验证 | 保持 | 不因 WSL2 决策而删除 |
| R3 生产部署拓扑 | 未决 | 需独立部署架构和运维验收 |

本 ADR 的 Accepted 表示环境决策已批准，不代表仓库已具备完整的 WSL2 bootstrap、部署自动化或生产部署能力。相关脚本、测试和文档必须有独立证据后才能标记 Implemented / Tested / Verified。

## 5. 影响与约束

- README、CONTRIBUTING、Quick Start 和 Roadmap 必须统一 WSL2 作为主要本地开发 / 部署环境。
- 本地命令示例默认使用 Linux shell、Linux 路径和 Linux 可执行文件。
- Windows 专项测试继续在原生 Windows CI / runner 上执行，不得用 WSL2 结果替代。
- 不在本次决策中引入 Docker Desktop、特定容器运行时或特定生产发行版依赖。
- 不在本次决策中自动修改 GitHub Actions 平台矩阵、分支保护或发布工作流。

## 6. 决策记录

- 决策来源：维护者于 2026-12-26 明确要求开发环境和部署环境调整为 WSL2。
- 决策结论：Accepted。
- 决策责任人：BryanTianjx（仓库维护者）。
- 日期：2026-12-26。
