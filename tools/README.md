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
| `abe-cleanup-build.sh` | 收尾回收：删除**已完结卡**的独占 `CARGO_TARGET_DIR`（默认 `$HOME/abe-qa-build/<card-id>`）。回收资格由卡片状态判定（`done`/`archived` 才删，在途卡一律保留），不看 mtime、不看进程。门禁期间不清理（见纪律文档 §5.6） |

## 版本登记（tool lock manifest）

每个**已接入**的外部工具在 `tools/<tool>/tool.lock.json` 中登记锁定版本
（Schema：`abe.toolpin/v1`，类型见 `abe_core::toolpin`）。该文件是版本号的
**唯一事实来源**：Adapter 通过 `include_str!` 内嵌并解析它，代码中不写版本字面量。

| 工具 | 登记清单 | 锁定版本 |
| --- | --- | --- |
| TLC | `tools/tla/tool.lock.json` | 1.7.4（`tla2tools.jar`，sha1 已锁定） |
| Alloy Analyzer | `tools/alloy/tool.lock.json` | 6.2.0（校验值待首次安装时登记） |
| OpenGEODE | （尚未接入，见 `tools/opengeode/README.md`） | — |

清单被改成占位值（`pinned` / `latest` / `unknown` 等）时，解析会拒绝，
`external_tool_version` 记为 `None`，`abe verify` 相应输出 `UNKNOWN`。

```bash
tools/scripts/install-tool.sh tla     # 按 lock manifest 下载 + 校验
tools/scripts/verify-tool.sh tla      # 校验安装是否与登记一致（非 0 = 不可用）
```

要求（ABE-ENG-001 §4、§11）：

- 每个外部工具**必须**经 Adapter 接入，锁定版本，
  提供 capability declaration、timeout、resource limit、
  diagnostics normalization 与 reproducibility metadata。
- 外部工具安装方式**必须可复现**；不得依赖开发者机器上的未声明全局环境。
- 工具以**受限子进程**运行：超时、内存、文件系统与网络策略；
  默认不允许任意网络访问。
- 工具不可用时，验证结论必须是 `UNKNOWN` —— **不得**当作通过。
