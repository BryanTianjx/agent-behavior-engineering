#!/usr/bin/env bash
# ABE-GOV-03 派发前基线门禁（只读）。
#
# 检查项（依据 docs/guides/worktree-dispatch-discipline.md §2）：
#   1. git status --porcelain -uall 输出 0 行（主树干净）
#   2. .worktrees/ 被 .gitignore 放行（git check-ignore -v 命中规则）
#   3. git add -A --dry-run 不包含 .worktrees/ 条目（worktree 不入库）
#
# 通过：退出码 0，并打印基线分支 / HEAD。
# 不通过：退出码 1，逐条列出失败项。
#
# 本脚本只读：不执行 add / commit / merge / push / worktree 变更。

set -u

repo_root=$(git rev-parse --show-toplevel 2>/dev/null) || {
    echo "FAIL: 当前目录不在 git 工作区内" >&2
    exit 2
}
cd "$repo_root" || exit 2

fail=0
echo "repo: $repo_root"

# 1. 主树干净
dirty=$(git status --porcelain -uall)
if [ -n "$dirty" ]; then
    echo "FAIL: 主树不干净，git status --porcelain -uall 非空："
    printf '%s\n' "$dirty" | sed 's/^/  /'
    fail=1
else
    echo "PASS: git status --porcelain -uall 输出 0 行"
fi

# 2. .worktrees/ 被 .gitignore 放行
ignore_rule=$(git check-ignore -v .worktrees/ 2>/dev/null)
if [ -n "$ignore_rule" ]; then
    echo "PASS: .worktrees/ 已放行 -> $ignore_rule"
else
    echo "FAIL: .worktrees/ 未被 .gitignore 放行（worktree 会被当成未跟踪目录）"
    fail=1
fi

# 3. git add -A 不卷入 worktree
add_dry_run=$(git add -A --dry-run 2>/dev/null)
leak=$(printf '%s\n' "$add_dry_run" | grep -c '\.worktrees/')
if [ "$leak" -eq 0 ]; then
    echo "PASS: git add -A --dry-run 不含 .worktrees/ 条目（0 条）"
else
    echo "FAIL: git add -A --dry-run 含 $leak 条 .worktrees/ 条目（worktree 不入库被破坏）"
    printf '%s\n' "$add_dry_run" | grep '\.worktrees/' | sed 's/^/  /'
    fail=1
fi

if [ "$fail" -eq 0 ]; then
    echo "baseline: branch=$(git rev-parse --abbrev-ref HEAD) head=$(git rev-parse --short HEAD)"
    echo "RESULT: PASS"
else
    echo "RESULT: FAIL"
fi

exit "$fail"
