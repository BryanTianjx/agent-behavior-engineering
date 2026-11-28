#!/usr/bin/env bash
# ABE-BUG-02 构建门禁包装：先为当前 checkout 解析**独占**的 CARGO_TARGET_DIR，
# 再跑 fmt / clippy / test，最后审计产物归属。
#
# 背景：主仓与各 `.worktrees/*` 共享同一个 `target/` 时，path 依赖的指纹无法稳定
# 区分来源 checkout，构建产物会互相覆盖/复用，门禁可能跑的是**别的 worktree 的
# 二进制**（实测：fixture_matrix 只跑出 5 个用例而源码有 6 个；`.d` 文件的
# `# env-dep:CARGO_MANIFEST_DIR=` 指向另一个 worktree；并伴随 ld.so 崩溃）。
# 纪律文档：docs/guides/worktree-dispatch-discipline.md §6。
#
# 用法：
#   tools/scripts/abe-gate.sh                  # 默认三条门禁 + 产物归属审计
#   tools/scripts/abe-gate.sh --keep-going     # 任一条失败也把其余跑完，最后汇总
#   tools/scripts/abe-gate.sh --print-env      # 只打印解析结果与隔离判定，不跑 cargo
#   tools/scripts/abe-gate.sh --audit          # 只审计现有 target dir 的产物归属
#   tools/scripts/abe-gate.sh --task <id>      # 显式任务 id（默认 $HERMES_KANBAN_TASK，其次分支名 abe/<id>）
#   tools/scripts/abe-gate.sh --target-dir <d> # 显式 target dir（仍受隔离判定约束）
#   tools/scripts/abe-gate.sh --allow-foreign-target   # 仅排障用：允许接管他处的 target dir
#   tools/scripts/abe-gate.sh --allow-nonlocal-fs      # 仅排障用：允许 9p/drvfs/cifs 上的 target dir
#   tools/scripts/abe-gate.sh -- cargo test -p abe-ir  # `--` 之后作为单条命令执行，不跑默认门禁
#
# 目标目录默认：$ABE_QA_BUILD_ROOT/<task-id>，ABE_QA_BUILD_ROOT 默认 $HOME/abe-qa-build
# （放在本地 ext4 上：/mnt/o 是 9p 挂载，构建慢，且共享写会放大产物串用）。
#
# 退出码：0 全部通过；1 有门禁失败或隔离判定失败；2 用法/环境错误。
# 本脚本不写仓库内容，不执行 add / commit / merge / push / worktree 变更。

set -u
set -o pipefail

usage() {
    sed -n '2,29p' "$0" | sed 's/^# \{0,1\}//'
}

die() {
    echo "FAIL: $*" >&2
    exit 2
}

opt_task=""
opt_target_dir=""
keep_going=0
mode="run"          # run | print-env | audit
allow_foreign=0
allow_nonlocal_fs=0
custom_cmd=()

while [ $# -gt 0 ]; do
    case "$1" in
        --task) [ $# -ge 2 ] || die "--task 需要一个参数"; opt_task=$2; shift 2 ;;
        --target-dir) [ $# -ge 2 ] || die "--target-dir 需要一个参数"; opt_target_dir=$2; shift 2 ;;
        --keep-going) keep_going=1; shift ;;
        --print-env) mode="print-env"; shift ;;
        --audit) mode="audit"; shift ;;
        --allow-foreign-target) allow_foreign=1; shift ;;
        --allow-nonlocal-fs) allow_nonlocal_fs=1; shift ;;
        -h|--help) usage; exit 0 ;;
        --) shift; custom_cmd=("$@"); break ;;
        *) die "未知参数：$1（用 --help 看用法）" ;;
    esac
done

repo_root=$(git rev-parse --show-toplevel 2>/dev/null) || die "当前目录不在 git 工作区内"
cd "$repo_root" || die "无法进入仓库根目录"

branch=$(git rev-parse --abbrev-ref HEAD)
head=$(git rev-parse HEAD)
short_head=$(git rev-parse --short HEAD)

# 所有已注册 checkout（主仓 + 各派发 worktree），用于隔离判定与产物审计。
mapfile -t all_worktrees < <(git worktree list --porcelain | awk '/^worktree /{print substr($0, 10)}')

task_id=$opt_task
if [ -z "$task_id" ]; then
    task_id=${HERMES_KANBAN_TASK:-}
fi
if [ -z "$task_id" ]; then
    case "$branch" in
        abe/*) task_id=${branch#abe/} ;;
        *) task_id="local-$short_head" ;;
    esac
fi

build_root=${ABE_QA_BUILD_ROOT:-$HOME/abe-qa-build}
target_dir=${opt_target_dir:-$build_root/$task_id}
case "$target_dir" in
    /*) ;;
    *) target_dir="$repo_root/$target_dir" ;;
esac
if [ "$mode" = "audit" ]; then
    [ -d "$target_dir" ] || die "target dir 不存在：$target_dir"
else
    mkdir -p "$target_dir" || die "无法创建 target dir：$target_dir"
fi
target_dir=$(cd "$target_dir" && pwd -P) || die "无法解析 target dir：$target_dir"

env_target=${CARGO_TARGET_DIR:-}
export CARGO_TARGET_DIR="$target_dir"

log_dir=${ABE_GATE_LOG_DIR:-$target_dir/abe-gate-logs}

# ---- 隔离判定（fail-closed）------------------------------------------------

is_under() { # is_under <path> <root>
    case "$1/" in
        "$2"/*) return 0 ;;
        *) return 1 ;;
    esac
}

resolve_check_fail=0
fail_msg=()

# 1. target dir 不得落在任何 checkout 内部（含 `<repo>/target` 与各 `.worktrees/*`）。
#    嵌套时（.worktrees/x ⊆ 主仓）只报最深的那个，避免同一条问题重复三遍。
deepest=""
for wt in "${all_worktrees[@]}"; do
    if is_under "$target_dir" "$wt"; then
        if [ -z "$deepest" ] || [ ${#wt} -gt ${#deepest} ]; then
            deepest=$wt
        fi
    fi
done
if [ -n "$deepest" ]; then
    fail_msg+=("target dir 落在 checkout 内：$target_dir ⊆ $deepest —— 共享 checkout 的 target/ 正是本卡要禁止的串用来源")
    resolve_check_fail=1
fi

# 2. target dir 归属标记：同一目录只能被一个 checkout 使用（--audit 只读，不写标记）。
owner_file="$target_dir/.abe-gate-owner"
if [ "$mode" = "audit" ]; then
    if [ -f "$owner_file" ]; then
        echo "owner:           $(cat "$owner_file" 2>/dev/null)"
    else
        echo "owner:           （无归属标记；审计只读，不写入）"
    fi
elif [ -f "$owner_file" ]; then
    owner=$(cat "$owner_file" 2>/dev/null || true)
    if [ "$owner" != "$repo_root" ]; then
        if [ "$allow_foreign" -eq 1 ]; then
            echo "WARN: 接管他处 target dir（owner=$owner），已用 --allow-foreign-target 放行"
            printf '%s\n' "$repo_root" > "$owner_file"
        else
            fail_msg+=("target dir 已被另一个 checkout 占用：owner=$owner，本 checkout=$repo_root（换 --target-dir，或确认无并发后加 --allow-foreign-target）")
            resolve_check_fail=1
        fi
    fi
elif [ -n "$(ls -A "$target_dir" 2>/dev/null | grep -v '^abe-gate-logs$' || true)" ]; then
    if [ "$allow_foreign" -eq 1 ]; then
        echo "WARN: target dir 非空且无归属标记，已用 --allow-foreign-target 接管"
        printf '%s\n' "$repo_root" > "$owner_file"
    else
        fail_msg+=("target dir 非空但没有归属标记（可能是别的 checkout 遗留）：$target_dir（清空它，或加 --allow-foreign-target）")
        resolve_check_fail=1
    fi
else
    printf '%s\n' "$repo_root" > "$owner_file"
fi

# 3. 文件系统：只允许本地盘；/mnt/* 的 9p/drvfs 挂载不在推荐路径上。
fs_type=$(stat -f -c %T "$target_dir" 2>/dev/null || echo unknown)
case "$fs_type" in
    9p|v9fs|drvfs|cifs|smb|smb2|smb3)
        if [ "$allow_nonlocal_fs" -eq 1 ]; then
            echo "WARN: target dir 在 $fs_type 上（--allow-nonlocal-fs 已放行）"
        else
            fail_msg+=("target dir 位于 $fs_type（网络/挂载盘）：$target_dir —— 请放到本地 ext4（默认 \$HOME/abe-qa-build/<task-id>）")
            resolve_check_fail=1
        fi
        ;;
esac

avail=$(df -h "$target_dir" 2>/dev/null | awk 'NR==2{print $4}')
avail=${avail:-unknown}

echo "worktree:        $repo_root"
echo "branch:          $branch"
echo "HEAD:            $head"
echo "task:            $task_id"
echo "CARGO_TARGET_DIR: $target_dir"
echo "target fs:       $fs_type（可用 $avail）"
echo "gate logs:       $log_dir"
if [ -n "$env_target" ] && [ "$env_target" != "$target_dir" ]; then
    case "$env_target" in
        "$repo_root"/*) echo "ignored env:     CARGO_TARGET_DIR=$env_target（落在 checkout 内，已替换）" ;;
        *) echo "ignored env:     CARGO_TARGET_DIR=$env_target（已替换为本卡独占目录）" ;;
    esac
fi

if [ "$resolve_check_fail" -ne 0 ]; then
    if [ "$mode" = "audit" ]; then
        echo "NOTE: 隔离判定未通过（--audit 只读，继续审计产物归属）："
        for m in "${fail_msg[@]}"; do
            echo "  - $m"
        done
    else
        echo "RESULT: FAIL（构建产物隔离判定未通过）"
        for m in "${fail_msg[@]}"; do
            echo "  - $m"
        done
        exit 1
    fi
else
    echo "PASS: 构建产物隔离（独占 target dir，无其他 checkout 占用，非挂载盘）"
fi
[ "$mode" = "audit" ] || mkdir -p "$log_dir" || die "无法创建日志目录：$log_dir"

# ---- 产物归属审计 -----------------------------------------------------------

audit_target() {
    local profile_dir line dir wt matched hits foreign=0 total=0 deps_seen=0
    for profile_dir in "$target_dir"/debug "$target_dir"/release; do
        [ -d "$profile_dir/deps" ] || continue
        deps_seen=$((deps_seen + 1))
        # a) 依赖清单里的本仓路径，归属必须落在本 checkout（比 env-dep 更普适的串用指纹）。
        while IFS= read -r token; do
            [ -n "$token" ] || continue
            matched=""
            for wt in "${all_worktrees[@]}"; do
                if is_under "$token" "$wt"; then
                    if [ -z "$matched" ] || [ ${#wt} -gt ${#matched} ]; then
                        matched=$wt
                    fi
                fi
            done
            [ -n "$matched" ] || continue   # 非本仓路径（/usr/...、~/.cargo/registry/...）忽略
            if [ "$matched" != "$repo_root" ]; then
                foreign=$((foreign + 1))
                [ "$foreign" -le 6 ] && echo "  FOREIGN: 依赖清单指向 $token（属于 $matched）"
            fi
        done < <(grep -h -o -E '/[^ :\\]+' "$profile_dir"/deps/*.d 2>/dev/null | sort -u)
        # b) rustc 记录的 CARGO_MANIFEST_DIR 元数据。
        while IFS= read -r line; do
            [ -n "$line" ] || continue
            dir=${line#*CARGO_MANIFEST_DIR=}
            dir=${dir%% *}
            # 取最深的匹配 checkout：嵌套时（.worktrees/x ⊆ 主仓）才不会误指向主仓。
            matched=""
            for wt in "${all_worktrees[@]}"; do
                if is_under "$dir" "$wt"; then
                    if [ -z "$matched" ] || [ ${#wt} -gt ${#matched} ]; then
                        matched=$wt
                    fi
                fi
            done
            [ -n "$matched" ] || continue   # 非本仓路径（如 ~/.cargo/registry）不参与审计
            total=$((total + 1))
            if [ "$matched" != "$repo_root" ]; then
                echo "  FOREIGN: $dir （属于 $matched）"
                foreign=$((foreign + 1))
            fi
        done < <(grep -h -o '# env-dep:CARGO_MANIFEST_DIR=[^ ]*' "$profile_dir"/deps/*.d 2>/dev/null | sort -u)
    done
    if [ "$deps_seen" -eq 0 ]; then
        echo "SKIP: 尚无构建产物可审计（$target_dir/{debug,release}/deps 不存在）"
        return 0
    fi
    if [ "$foreign" -ne 0 ]; then
        echo "FAIL: 产物中混入其它 checkout 的 $foreign 处痕迹 —— 本 target dir 的结论不可信"
        return 1
    fi
    echo "PASS: 产物归属审计（依赖清单无其它 checkout 路径；$total 份 CARGO_MANIFEST_DIR 元数据均在本 checkout 内）"
    return 0
}

if [ "$mode" = "audit" ]; then
    audit_target || exit 1
    echo "RESULT: PASS"
    exit 0
fi

if [ "$mode" = "print-env" ]; then
    echo "RESULT: PASS（--print-env，未执行 cargo）"
    exit 0
fi

# ---- 门禁执行 ---------------------------------------------------------------

failed=0
failures=()
stamp=$(date -u +%Y%m%dT%H%M%SZ)
seq=0

run_gate() { # run_gate <name> <cmd...>
    local name=$1
    shift
    seq=$((seq + 1))
    local log="$log_dir/$stamp-$(printf '%02d' "$seq")-$name.log"
    echo
    echo "==> $name: $*"
    echo "    log: $log"
    if "$@" 2>&1 | tee "$log"; then
        echo "<== PASS: $name"
        return 0
    fi
    local rc=${PIPESTATUS[0]}
    echo "<== FAIL: $name (exit $rc)"
    failures+=("$name (exit $rc)")
    failed=1
    [ "$keep_going" -eq 1 ] && return 0
    return 1
}

if [ ${#custom_cmd[@]} -gt 0 ]; then
    run_gate custom "${custom_cmd[@]}" || true
else
    run_gate fmt cargo fmt --all --check &&
        run_gate clippy cargo clippy --workspace --all-targets -- -D warnings &&
        run_gate test cargo test --workspace
fi

echo
echo "==> audit: 产物归属"
audit_target || { failures+=("audit"); failed=1; }

echo
if [ "$failed" -eq 0 ]; then
    echo "RESULT: PASS（CARGO_TARGET_DIR=$target_dir, HEAD=$short_head, branch=$branch）"
    exit 0
fi
echo "RESULT: FAIL（CARGO_TARGET_DIR=$target_dir, HEAD=$short_head, branch=$branch）"
for f in "${failures[@]}"; do
    echo "  - $f"
done
exit 1
