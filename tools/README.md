# 外部工具

本目录管理 ABE 依赖的**外部工具**，不实现任何工具逻辑。

| 目录 | 工具 | 用途 |
| --- | --- | --- |
| `antlr/` | ANTLR4 | MSC 语法（首期以纯 Rust 子集解析实现，ANTLR 为后续方案） |
| `opengeode/` | OpenGEODE | SDL 语义映射与交叉校验 |
| `tla/` | TLA+ / TLC | 安全性、活性与并发性质验证 |
| `alloy/` | Alloy Analyzer | 结构关系与授权图验证 |
| `scripts/` | 脚本 | 版本锁定、可复现安装与校验 |

`scripts/` 下同时存放**仓库治理门禁**（不安装任何工具、不访问网络）：

| 脚本 | 用途 |
| --- | --- |
| `check-dispatch-baseline.sh` | 派发前基线门禁：主树干净、`.worktrees/` 已放行、`git add -A` 不卷入 worktree（ABE-GOV-03） |
| `abe-gate.sh` | 构建门禁包装：为本 checkout 解析独占 `CARGO_TARGET_DIR`（默认 `$HOME/abe-qa-build/<task-id>`），打印 worktree / HEAD / target dir，跑 fmt + clippy + test 并审计产物归属（ABE-BUG-02） |

要求（ABE-ENG-001 §4、§11）：

- 每个外部工具**必须**经 Adapter 接入，锁定版本，
  提供 capability declaration、timeout、resource limit、
  diagnostics normalization 与 reproducibility metadata。
- 外部工具安装方式**必须可复现**；不得依赖开发者机器上的未声明全局环境。
- 工具以**受限子进程**运行：超时、内存、文件系统与网络策略；
  默认不允许任意网络访问。
- 工具不可用时，验证结论必须是 `UNKNOWN` —— **不得**当作通过。
