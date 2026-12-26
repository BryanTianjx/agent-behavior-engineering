# ABE WSL2 Bootstrap 初始化与自检

本指南对应 `tools/scripts/wsl2-bootstrap.sh`，以 [ABE-ADR-016](../adr/ABE-ADR-016-wsl2-development-and-deployment.md) 为环境决策依据。

## 1. 目标与边界

脚本统一初始化/检查：

- Ubuntu 工程依赖：编译工具链、CMake、Ninja、OpenSSL headers、Git、Python 3、下载与归档工具；
- Rust：严格读取仓库根目录 `rust-toolchain.toml`，安装指定 toolchain 及声明的组件；
- Java：安装并检查 Java 11+，供 TLA+ TLC 和 Alloy 使用；
- TLA+：调用现有 `tools/scripts/install-tool.sh tla` 与 `verify-tool.sh tla`；
- Alloy：检查 `tool.lock.json` 的 checksum 门禁，不绕过未锁定 checksum；
- Graphviz：检查 `dot` 并执行实际 PNG 渲染 smoke test；
- 环境：WSL2 kernel、Linux 文件系统、Git/Cargo workspace、Cargo target 隔离。

脚本不修改 Git 工作区状态，不执行 add/commit/push/merge，不修改 CI、分支保护或全局 shell profile。它不安装 OpenGEODE，因为该工具当前尚未作为 ABE 外部运行时接入。

## 2. 使用

在 WSL2 Ubuntu 的 ABE 仓库根目录执行：

```bash
bash tools/scripts/wsl2-bootstrap.sh
```

只做环境自检，不安装软件：

```bash
bash tools/scripts/wsl2-bootstrap.sh --check-only
```

初始化后增加 Cargo workspace 元数据和编译检查；实际编译会委托现有 `abe-gate.sh` 分配独立的 per-checkout/worktree `CARGO_TARGET_DIR`，不会绕过构建产物隔离：

```bash
bash tools/scripts/wsl2-bootstrap.sh --cargo-check
```

跳过某个安装阶段：

```bash
bash tools/scripts/wsl2-bootstrap.sh --skip-apt
bash tools/scripts/wsl2-bootstrap.sh --skip-rust
bash tools/scripts/wsl2-bootstrap.sh --skip-formal
```

`--allow-non-wsl` 仅用于受控脚本测试，不应作为真实 WSL2 开发机的常规选项。

## 3. 版本与供应链原则

| 组件 | 版本来源/安装策略 | 验证方式 |
| --- | --- | --- |
| Rust | 根目录 `rust-toolchain.toml` | `rustup`, `rustc`, `cargo`, 组件清单 |
| TLA+ TLC | `tools/tla/tool.lock.json` | 既有下载脚本的 SHA-256 校验 + `verify-tool.sh` |
| Alloy Analyzer | `tools/alloy/tool.lock.json` | checksum 未登记时拒绝安装/执行，不降级绕过 |
| Java | Ubuntu APT 的默认 headless JRE（发行版提供版本，最低要求 Java 11） | `java -version`，最低要求 11 |
| Graphviz | Ubuntu APT | `dot -V` + 实际图形渲染 |
| 其他工程依赖 | Ubuntu APT 仓库 | `dpkg-query` 包安装状态 |

**Alloy 当前状态是有意的 fail-closed：**其锁文件的 checksum 值为 `null`。脚本不会调用一个会把未校验产物放入安装目录的替代流程，也不会把 Alloy 报告为已安装/可用。补齐可核验 checksum 后，再运行初始化脚本即可走既有安装与验证路径。Alloy 相关验证在此之前必须保持 `UNKNOWN`。

## 4. Cargo 构建目录隔离

脚本不会设置一个跨 worktree 共用的全局 `CARGO_TARGET_DIR`。ABE 已有 `tools/scripts/abe-gate.sh` 会为当前 checkout/task 分配独占 target 目录并执行产物归属审计。日常验证优先使用：

```bash
tools/scripts/abe-gate.sh --print-env
tools/scripts/abe-gate.sh
```

不要将 Cargo target 放在 `/mnt/c`、`/mnt/d` 或仓库内部共享目录，也不要让主 checkout 与并行 worktree 共用 target。

## 5. 退出状态

- `0`：必需环境检查通过；可能伴随显式 WARN（例如 Alloy checksum 尚未锁定）。
- `1`：一个或多个必需检查失败。
- `2`：命令行参数或仓库前置条件错误。

`PASS WITH WARNINGS` 不代表 Alloy 验证通过。工具缺失或未校验时，ABE 的正式验证结论仍应为 `UNKNOWN`，不得把环境初始化状态等同于 Assurance 通过。
