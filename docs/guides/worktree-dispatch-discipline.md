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
```

脚本只做只读检查，不执行 `add` / `commit` / `merge` / `push`。

## 5. 边界（明确不做）

- 不自动 commit / push / merge / release（卡片内的逐步 commit 由卡面单独授权）。
- 不删除、不清理、不 `git worktree prune` 任何既有 worktree。
- 不改动 Kanban 侧的 worktree 派生逻辑（那是 Hermes 侧行为）。
- 不引入新的 crate。
