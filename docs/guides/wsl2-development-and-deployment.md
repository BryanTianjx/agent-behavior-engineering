# WSL2 开发与本地部署指南

> 规范依据：[ABE-ADR-016](../adr/ABE-ADR-016-wsl2-development-and-deployment.md)  
> 适用范围：Windows Host + WSL2 + Ubuntu 的本地开发、测试、集成和本地部署。

## 1. 环境职责

| 层 | 职责 | 执行原则 |
| --- | --- | --- |
| Windows Host | 终端宿主、编辑器、文件浏览器、WSL2 宿主能力 | 不作为主要构建 / 部署执行环境 |
| WSL2 Ubuntu | 源码、Git、Rust、Cargo、外部工具、测试和本地服务 | ABE 主要本地工程环境 |
| GitHub Actions Linux | 自动化 Linux 构建与验证 | 原生 Linux CI 基线，不等同于 WSL2 |
| GitHub Actions Windows | Windows 平台兼容性回归 | 保留 Windows 专项测试 |

本指南中的“部署环境”指开发期、本地集成和本地运行部署。生产部署拓扑不由 WSL2 本地环境决策自动确定。

## 2. 安装与检查 WSL2

在 Windows PowerShell 中检查：

```powershell
wsl --status
wsl --list --verbose
```

确认目标 Ubuntu distribution 的 VERSION 为 2。若系统尚未安装 WSL，可按 Microsoft 官方 WSL 安装流程安装 WSL2 和 Ubuntu；不要在本指南中固定未经项目验证的 Windows / WSL 内核版本。

进入 Ubuntu 后检查 Linux 环境：

```bash
uname -a
cat /etc/os-release
wsl.exe --version
```

记录 Ubuntu 发行版版本、WSL 版本和内核版本，便于复现环境差异。

### 2.1 自动初始化与环境自检

完成仓库检出后，建议先执行 [WSL2 Bootstrap 初始化与自检指南](wsl2-bootstrap.md)：

```bash
bash tools/scripts/wsl2-bootstrap.sh
```

该脚本以仓库的 `rust-toolchain.toml` 和外部工具 `tool.lock.json` 为版本事实来源，安装基础 Ubuntu 工程依赖、Rust 组件、Java、Graphviz，并复用 TLA+ / Alloy 的既有校验门禁。只检查、不安装时执行：

```bash
bash tools/scripts/wsl2-bootstrap.sh --check-only
```

Alloy checksum 未可信登记前会明确报告 WARN，保持 fail-closed；这不代表 Alloy 验证可用或通过。详细参数和限制见 Bootstrap 指南。

## 3. 源码检出与目录约束

建议在 WSL2 Linux 文件系统内创建源码目录：

```bash
mkdir -p ~/src
cd ~/src
git clone https://github.com/BryanTianjx/agent-behavior-engineering.git
cd agent-behavior-engineering
```

**不要**把日常 checkout 放在 `/mnt/c`、`/mnt/d` 等 Windows 挂载目录。避免在同一个 checkout 上混用 Windows Git / Cargo 与 WSL2 Git / Cargo。Windows 编辑器可通过 WSL 集成访问 Linux 文件，但构建和测试命令必须在 WSL2 shell 中执行。

检查路径：

```bash
pwd
findmnt -T .
```

源码应位于 WSL2 Linux 文件系统，而非 DrvFS / Windows mounted filesystem。

## 4. Rust 工具链

Rust 版本以仓库根目录 `rust-toolchain.toml` 为准，不在本指南中重复固定版本：

```bash
rustup show
rustc --version
cargo --version
rustfmt --version
cargo clippy --version
```

如果工具链或组件缺失，在 WSL2 中按仓库 toolchain 文件安装。不要把 Windows 上安装的 Rust toolchain 当作 WSL2 的工具链。

## 5. 构建与质量门禁

在仓库根目录执行：

```bash
cargo build --workspace --locked
cargo test --workspace --locked
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
```

并行 worktree 必须为每个 checkout 分配独立的 `CARGO_TARGET_DIR`，按 [Worktree Dispatch Discipline](worktree-dispatch-discipline.md) 与 [CONTRIBUTING](../../CONTRIBUTING.md) 执行。不要跨 worktree 或跨 Windows / Linux 工具链共享 Cargo target。

## 6. 外部工程工具

TLA+、Alloy、Graphviz 和其他外部工具应在 WSL2 内安装和执行。每次可复现验证至少记录：

- 工具名称、版本和发行来源；
- 可执行文件路径及其 SHA-256（项目门禁要求时）；
- 命令行参数、超时和资源限制；
- 输入文件摘要、退出码和输出工件；
- 对应 Git commit 与 CI run（若属于 CI 验证）。

不要假定 Windows PATH 会自动映射为 WSL2 PATH。外部工具缺失、超时或未执行必须按对应规范记录为 UNKNOWN / NOT RUN，不得视为 PASS。

## 7. 本地部署与服务运行

- CLI、TUI（实现后）、REST API、Runtime Adapter 和开发期集成依赖均在 WSL2 Ubuntu 内运行。
- 本地服务默认只监听 loopback 地址（例如 `127.0.0.1`）；确需 LAN 或远程访问时，先评估 WSL2 网络模式、Windows 防火墙、身份认证和数据暴露风险。
- 不把 Windows 端口转发或 localhost 互通视为稳定的部署契约；需要固定访问路径时，应在部署配置和验收测试中显式声明。
- 服务进程的启动、停止、日志、信号处理和文件权限应按 Linux 语义管理。
- 当前仓库没有由本 ADR 自动引入的 Docker / Compose 部署要求；如后续需要容器化，须另行定义镜像、卷、网络、权限、供应链和备份策略。

## 8. Windows 与 CI 边界

本地开发基线转为 WSL2，不等于取消 Windows 支持或 Windows 验证：

- Linux CI runner 继续作为主要自动化验证基线。
- Windows CI / 专项测试继续覆盖 Windows 路径、文件系统、进程和权限差异。
- WSL2 测试结果不能替代原生 Windows runner 的测试结果。
- Windows 原生二进制只用于明确的兼容性测试，不作为日常本地构建与部署产物。

## 9. 环境信息采集模板

提交涉及环境差异的 Issue / PR 时，可记录：

```text
Host OS:
WSL version:
WSL kernel:
Linux distribution:
Linux kernel:
Rust toolchain:
Cargo:
External tools:
Repository filesystem:
CARGO_TARGET_DIR:
Command:
Exit code:
Commit:
CI run:
```

## 10. 生产部署边界

WSL2 是本项目当前明确的本地开发、验证和本地部署环境。它不自动构成 R3 Production Release 的生产环境推荐。生产部署需要单独评估 Linux 发行版、服务管理、容器策略、网络隔离、密钥管理、持久化、备份恢复、监控、升级和回滚。
