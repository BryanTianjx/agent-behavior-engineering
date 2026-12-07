# 派发 worktree 与派发前基线纪律

依据 ABE-GOV-03。本文件规定 Kanban 卡在仓库内执行时的工作区形态与开工门禁，
是「卡片怎么落地、落地后怎么收口」的唯一成文判据。

## 1. 核心原则：worktree 是派发产物，不是仓库内容

Kanban 以 project 建卡时，会在 `<repo>/.worktrees/<task-id>` 创建 worktree，
分支名为 `abe/<task-id>`（**确定性**：只由 task-id 推导，不含时间戳、随机后缀或
执行者名字，因此同一张卡重跑始终落在同一条分支上）。

纪律条目：

- **worktree 不入库**。`.worktrees/` 由 `.gitignore` 中的 `/.worktrees/` 放行
  （忽略），所以 worktree 内的任何内容都不会被 `git add -A` 卷入提交，
  也不会出现在 `git status` 的未跟踪列表里。
- 卡片的提交只落在 `abe/<task-id>` 分支上；主树的工作区与 `main` 分支不被污染。
- `.worktrees/` 下的目录**不是仓库内容**，不得被 `git add`、不得被复制进
  `examples/`、`fixtures/`、`docs/` 等入库目录，也不得作为证据资产的存放位置
  （证据用卡面「命令 + 真实输出」，或提交进分支的文本文件）。

## 2. 派发前基线核查清单

派发一张卡（以及 Agent 开始动手）之前，主树必须处于**已提交且干净**的状态。
判据是两条，缺一不可：**git status --porcelain -uall 输出 0 行**，且 **worktree 不入库**。
清单逐条执行，任一条不满足则不得开工，先把主树收拾干净或把问题记在卡面上。

| # | 检查项 | 命令 | 通过判据 |
| --- | --- | --- | --- |
| 1 | 主树干净 | `git status --porcelain -uall` | **`git status --porcelain -uall` 输出 0 行** |
| 2 | `.worktrees/` 已放行 | `git check-ignore -v .worktrees/` | 返回匹配规则 `.gitignore:<n>:/.worktrees/` |
| 3 | `git add -A` 不卷入 worktree | `git add -A --dry-run \| grep -c '\.worktrees/'` | `0` |
| 4 | 基线事实已知 | `git rev-parse --abbrev-ref HEAD; git rev-parse --short HEAD` | 分支与 HEAD 记录在卡面「基线事实」 |
| 5 | 基线测试数已知 | `cargo test --workspace 2>&1 \| grep -E '^test result: ok\. [0-9]+ passed' \| awk '{s+=$4} END {print s}'` | 用例数写入卡面，收口时不得低于该值 |
| 6 | worktree 从基线 HEAD 起 | `git worktree add .worktrees/<task-id> -b abe/<task-id> <基线 HEAD>` | 新 worktree 的 HEAD 等于卡面基线 HEAD |
| 7 | 构建目录独占 | `tools/scripts/abe-gate.sh --print-env` | 打印 `PASS: 构建产物隔离`，且 `CARGO_TARGET_DIR` 不在任何 checkout 内（见 §5） |

上述 1–3 条已固化为一键门禁（见 §4），其余条目是卡面必填的基线事实。

## 3. 收口：worktree 分支的合并由维护者显式批准

- **worktree 分支的合并由维护者显式批准**。卡片把实现逐步 commit 到
  `abe/<task-id>` 分支上，收口只到「提交 + 命令与真实输出证据」为止。
- 仓库内**不得存在自动合并路径**：不得有自动执行 `git merge`、`git push`、
  `gh pr merge`、`git rebase` 后推送的脚本、Makefile 目标或 CI job。
  CI（`.github/workflows/ci.yml`）只做质量门禁与产物生成，不做合并。
- `push` / `merge` / `release` 需要维护者单独授权，且不在本纪律的授权范围内；
  「卡面写了一半的纪律」或「CI 绿了」都不构成合并批准。
- 维护者批准合并时，由维护者在主树上执行合并与推送，并记录合并后的 HEAD。

## 4. 可执行门禁

```bash
# 派发前门禁：主树干净 + .worktrees/ 已放行 + git add -A 不卷入 worktree
tools/scripts/check-dispatch-baseline.sh
# 通过时退出码 0，并打印基线 HEAD；不通过时退出码 1，并逐条列出失败项

# 构建门禁：独占 CARGO_TARGET_DIR + fmt + clippy + test + 产物归属审计（见 §5）
tools/scripts/abe-gate.sh
```

两个脚本都只做只读检查（`abe-gate.sh` 只写自己的 target dir 与日志），
不执行 `add` / `commit` / `merge` / `push`。

## 5. 构建产物隔离：每个 checkout 独占 `CARGO_TARGET_DIR`

依据 ABE-BUG-02（实测来源 ABE-TEST-01 / t_cab90ccd D4）。同一 board 上派发是并发的：
`kanban.db` 的 `task_runs` 里就有多个 run 的 `started_at` 完全相同。共享 `target/` 时 cargo 的
path 依赖指纹无法稳定区分来源 checkout，**门禁可能跑的是别人的二进制**。

### 5.1 实测症状

在 `.worktrees/t_cab90ccd` 内设 `CARGO_TARGET_DIR=/mnt/o/ABE/target`（主仓 target）后：

| # | 症状 | 证据 |
| --- | --- | --- |
| 1 | 用例数不符 | `cargo test -p abe-validator --test fixture_matrix` 只跑出 5 个用例，本分支源码有 6 个 |
| 2 | 跑的是别的 worktree 的二进制 | `target/debug/deps/fixture_matrix-<hash>.d` 中含 `# env-dep:CARGO_MANIFEST_DIR=/mnt/o/ABE/.worktrees/t_5c70c10a/crates/abe-validator` |
| 3 | 构建/加载期崩溃 | `cargo test --workspace` 出现 `Inconsistency detected by ld.so ... elf_machine_rela_relative`，退出码 101 |

结论：这类 target dir 上的「全绿」不是门禁证据 —— 它可能把另一个 worktree 的二进制结果
当成本分支结果。

### 5.2 规则

- **一个 checkout 一个 target dir**。主仓与每个 `.worktrees/<task-id>` 各自独占；禁止复用，
  也禁止「只读地借用」别人的构建缓存（指纹会命中别人的产物）。
- 默认位置 `$ABE_QA_BUILD_ROOT/<task-id>`，`ABE_QA_BUILD_ROOT` 默认 `$HOME/abe-qa-build`；
  本机即 `/home/bryan/abe-qa-build/<task-id>`。
- **必须放在本机 ext4 上**，不能放 `/mnt/o`：那是 9p 挂载（`stat -f -c %T` 报 `v9fs`），
  构建慢，且该盘实测只剩约 0.8–1.5 GiB 可用，放不下一次干净构建。
- target dir **不得落在任何 checkout 内**：`<repo>/target`、`.worktrees/*/target` 都算违规。
- 卡面「验收命令」必须写成 `tools/scripts/abe-gate.sh`（或显式 `CARGO_TARGET_DIR=<独占目录>`）。
  裸 `cargo test --workspace` 不作为门禁证据。

### 5.3 门禁包装 `tools/scripts/abe-gate.sh`

```bash
tools/scripts/abe-gate.sh              # fmt + clippy + test + 产物归属审计
tools/scripts/abe-gate.sh --print-env  # 只打印 worktree / branch / HEAD / CARGO_TARGET_DIR 与隔离判定
tools/scripts/abe-gate.sh --audit      # 只审计现有 target dir 的产物归属
tools/scripts/abe-gate.sh --keep-going # 三条门禁都跑完再汇总
tools/scripts/abe-gate.sh -- cargo test -p abe-ir --test integration   # 跑指定命令
```

开始前固定打印 `worktree / branch / HEAD / task / CARGO_TARGET_DIR / 文件系统`；任一门禁失败
退出码 1，日志落在 `$CARGO_TARGET_DIR/abe-gate-logs/`。隔离判定 fail-closed：

| target dir | 判定 |
| --- | --- |
| `$HOME/abe-qa-build/<task-id>`（ext4，`.abe-gate-owner` 与当前 checkout 一致） | 通过 |
| 落在 `<repo>` 或 `.worktrees/<other>` 内 | 拒绝 |
| 已被另一个 checkout 登记（`.abe-gate-owner` 不一致） | 拒绝 |
| 非空且无 owner 标记（来历不明） | 拒绝 |
| 9p / drvfs / cifs 挂载盘（`/mnt/*`） | 拒绝 |

`--audit` 读 `{debug,release}/deps/*.d` 里的 `# env-dep:CARGO_MANIFEST_DIR=`；任何一条指向
别的 checkout 即 FAIL —— 这正是 D4 中「跑的是 t_5c70c10a 的二进制」的直接指纹。
排障时接管他处目录或挂载盘需显式 `--allow-foreign-target` / `--allow-nonlocal-fs`，两者都会打 WARN。

CI（`.github/workflows/ci.yml`）保持裸 `cargo` 三步不变：runner 是每次全新分配的独占机器，
不存在跨 checkout 共享，且 `Swatinem/rust-cache` 依赖默认 `target/` 路径。本脚本针对的是
「一台机器上多 worktree 并发」这个本地/派发场景。

### 5.4 归属标记

`abe-gate.sh` 在 target dir 根写 `.abe-gate-owner`（内容为 checkout 绝对路径）。同一目录第二次
被别的 checkout 打开时直接拒绝 —— 即使两个 worker 恰好解析出同一个路径，也不会悄悄共享。

### 5.5 派发时是否强制注入 `CARGO_TARGET_DIR`：评估结论

- 现状：Hermes 派发只向 worker 注入固定的 `HERMES_KANBAN_TASK / HERMES_KANBAN_BOARD /
  HERMES_KANBAN_DB / HERMES_KANBAN_RUN_ID / HERMES_KANBAN_CLAIM_LOCK /
  HERMES_KANBAN_WORKSPACE / HERMES_KANBAN_WORKSPACES_ROOT / HERMES_PROFILE /
  HERMES_SESSION_SOURCE`（及 `TERMINAL_*`），`hermes kanban create` 没有 `--env` 之类
  的逐卡环境变量入口，配置里也没有对应开关。派发进程的环境对全部 worker 是同一个值，
  因此「在派发层按卡注入不同 `CARGO_TARGET_DIR`」目前**不可实现**（需要 Hermes 侧改动，
  不在本仓授权范围）。
- 本仓能做的强制手段有两条，且已落地：卡面验收命令固定为 `abe-gate.sh`；脚本对共享 /
  挂载盘 / 来历不明的 target dir 一律 fail-closed。二者叠加后，即使 worker 想复用别人的
  构建目录也会在门禁第一行被拒，而不是产出一份「看起来全绿」的假证据。
- 若后续 Hermes 支持逐卡环境变量，优先注入 `CARGO_TARGET_DIR=$HOME/abe-qa-build/<task-id>`，
  与本脚本的默认值保持一致。

### 5.6 收尾：卡完成后回收其独占 target dir

§5.2 的「一个 checkout 一个 target dir」规则有一个必然副作用：**每张卡结束后都会留下一个
完整的 Rust 构建树**。这些目录不是工作区的 `target/`，`cargo clean` 永远扫不到它们。

实测代价（2026-12-07）：`$HOME/abe-qa-build` 累积 **28 个目录 / 98 GB**，单卡 3–8 GB。
累积到该量级时，WSL 的 `ext4.vhdx` 会把宿主 C: 盘压到 94% 满。

**收尾动作**：卡进入终态（`done` / `archived`）后，回收它的独占 target dir。

```bash
tools/scripts/abe-cleanup-build.sh --dry-run   # 先看清单，不删
tools/scripts/abe-cleanup-build.sh             # 执行回收
```

**回收资格由卡片状态决定，不由 mtime、也不由「当前没有 cargo 进程」决定**：

| 目标目录 | 判定 | 动作 |
| --- | --- | --- |
| 匹配到一张 `done` / `archived` 的卡 | 已完结 | **删除** |
| 匹配到任何非终态卡（`todo`/`ready`/`running`/`blocked`/`review`/`scheduled`/`triage`） | 在途 | **保留** |
| 多个卡同名匹配，其中任一在途 | 有歧义 | **保留**（保守胜出） |
| 匹配不到任何卡 | 来源不明 | **保留**（`--all` 可显式回收） |

为什么不能用 mtime 或进程检查代替状态判定：worker 卡在 LLM 回合里时几分钟不写任何文件，
mtime 会严重滞后；`ps` 只能证明「此刻没有在编译」，不等于「这张卡已完结」。

**目录名 → 卡的归属**：target dir 常常按主题命名而非卡片 id（实测有 `issue22`、`baseline`、
`verify-vA`、`audit-pr16`、`wip`、`digest-check` 等）。脚本按卡片 id 与卡片标题派生的别名集
（`issue<N>` / `issue-<N>`、`<ticket>-<n>`、标题关键词）做**精确匹配**（大小写折叠后全等，
不做子串匹配），因此一个卡的目录绝不会被归到另一张卡名下。

**安全闸门**（任一不满足即拒绝执行，且不删除任何内容）：

- 看板数据库必须可读。`HERMES_KANBAN_DB` 显式指向的文件不存在时**直接失败**，
  绝不回退到别的看板 —— 否则会用错误的状态做删除判定。
- 构建根必须位于 `$HOME` 之下（`/mnt/*`、`/` 等一律拒绝）。
- 构建根必须在本机 ext4 上（9p/drvfs/cifs 一律拒绝，与 §5.2 一致）。
- 每个目录删除后立即做存在性复核，仍存在则计入失败并如实上报，不计入释放量。

**与 §6 的关系**：`abe-gate.sh` 不清理 target dir（并发安全，见 §6）。本脚本是**独立、显式调用**
的收尾步骤，两者不冲突：门禁期间不清理，收尾时按状态清理。

## 6. 边界（明确不做）

- 不自动 commit / push / merge / release（卡片内的逐步 commit 由卡面单独授权）。
- 不删除、不清理、不 `git worktree prune` 任何既有 worktree。
- 不改动 Kanban 侧的 worktree 派生逻辑（那是 Hermes 侧行为）。
- 不引入新的 crate。
- `abe-gate.sh` 不清理 target dir（不 `cargo clean`）：清理会毁掉并发 worker 的缓存与证据。
  收尾回收由 `abe-cleanup-build.sh` 单独承担（见 §5.6），且只回收终态卡的目录。
