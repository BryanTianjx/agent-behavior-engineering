#!/usr/bin/env bash
# ABE-GOV-03 pre-dispatch baseline gate (read-only).
#
# Checks (per docs/guides/worktree-dispatch-discipline.md §2):
#   1. git status --porcelain -uall outputs 0 lines (clean main tree)
#   2. .worktrees/ is allowed by .gitignore (git check-ignore -v matches a rule)
#   3. git add -A --dry-run does not include .worktrees/ entries (worktrees are not committed)
#
# Pass: exit code 0, and prints the baseline branch / HEAD.
# Fail: exit code 1, listing each failed check.
#
# This script is read-only: it does not run add / commit / merge / push / worktree changes.

set -u

repo_root=$(git rev-parse --show-toplevel 2>/dev/null) || {
    echo "FAIL: current directory is not inside a git work tree" >&2
    exit 2
}
cd "$repo_root" || exit 2

fail=0
echo "repo: $repo_root"

# 1. Main tree clean
dirty=$(git status --porcelain -uall)
if [ -n "$dirty" ]; then
    echo "FAIL: main tree is not clean; git status --porcelain -uall is non-empty:"
    printf '%s\n' "$dirty" | sed 's/^/  /'
    fail=1
else
    echo "PASS: git status --porcelain -uall outputs 0 lines"
fi

# 2. .worktrees/ allowed by .gitignore
ignore_rule=$(git check-ignore -v .worktrees/ 2>/dev/null)
if [ -n "$ignore_rule" ]; then
    echo "PASS: .worktrees/ is allowed -> $ignore_rule"
else
    echo "FAIL: .worktrees/ is not allowed by .gitignore (worktrees would be treated as untracked directories)"
    fail=1
fi

# 3. git add -A does not pull in worktrees
add_dry_run=$(git add -A --dry-run 2>/dev/null)
leak=$(printf '%s\n' "$add_dry_run" | grep -c '\.worktrees/')
if [ "$leak" -eq 0 ]; then
    echo "PASS: git add -A --dry-run has no .worktrees/ entries (0)"
else
    echo "FAIL: git add -A --dry-run contains $leak .worktrees/ entries (committing worktrees is broken)"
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
