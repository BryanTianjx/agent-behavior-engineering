# 贡献指南

## 开发前置

```bash
rustup show           # 确认工具链版本与 rust-toolchain.toml 一致
cargo build --workspace
cargo test --workspace
```

## 提交前质量门禁（必须全绿）

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo build --workspace
cargo test --workspace
```

在派发 worktree 里（`.worktrees/<task-id>`）不要直接跑上面的裸命令：多个 worktree 共享同一个
`target/` 时会串用构建产物，门禁结论不可信。改用包装脚本，它会给本 checkout 分配独占的
`CARGO_TARGET_DIR`（默认 `$HOME/abe-qa-build/<task-id>`）并审计产物归属：

```bash
tools/scripts/abe-gate.sh
```

规则与判定见 [docs/guides/worktree-dispatch-discipline.md](docs/guides/worktree-dispatch-discipline.md) §5。

## 收尾：回收本卡的构建目录

每张卡都会留下一个独占的 `CARGO_TARGET_DIR`（默认 `$HOME/abe-qa-build/<card-id>`，
单卡 3–8 GB）。`cargo clean` 扫不到它们 —— 它们不是工作区的 `target/`。卡完成后请回收：

```bash
tools/scripts/abe-cleanup-build.sh --dry-run   # 先看清单，不删
tools/scripts/abe-cleanup-build.sh             # 执行回收
```

脚本按**卡片状态**决定回收资格：`done` / `archived` 的卡才回收，在途卡一律保留
（不看 mtime、不看进程）。判定规则与安全闸门见纪律文档 §5.6。

## 架构约束

这些约束由规范冻结，**修改前必须先走 ADR**：

1. **依赖方向单向**（ABE-ENG-001 §5.1）。Domain / IR 不得依赖 API、Storage、
   具体 Backend 或第三方 CLI。违反会破坏「Model-neutral」与「Runtime-independent」原则。
2. **Canonical IR 是唯一权威行为语义来源**（ABE-ADR-001）。
   Backend 只能产出派生视图，不得反向定义 IR 语义。
3. **外部工具必须经 Adapter 接入**，锁定版本，声明 capability、timeout、
   resource limit、diagnostics normalization 与 reproducibility metadata。
4. **禁止执行模型文件中的脚本、宏、任意命令或生成代码**（ABE-ENG-001 §11）。
5. **UNKNOWN / TIMEOUT / TOOL_ERROR 不得映射为通过**。
   缺失验证报告时门禁必须 fail-closed。
6. **转换必须声明映射类型、假设与语义损失**，不得隐式丢弃语义。
7. **证据可信度不得由 Agent 自行声明提升**；信任等级由验证策略决定。

## 提交信息

```
<type>(<scope>): <summary>
```

`type`：`feat` / `fix` / `docs` / `test` / `refactor` / `chore` / `perf`。

## 版本化

- IR Schema 版本、Behavior 版本、Profile 版本、Backend 版本、Rule Set 版本、
  Contract 版本各自独立演进（ABE-ENG-001 §15）。
- 破坏性语义变更升级主版本，并提供迁移说明与差异报告。
- 历史项目不得自动使用最新 Schema 重新解释。

## ADR

重大设计决策必须先写 ADR（见 [docs/adr/](docs/adr/)），评审通过后才动代码。
