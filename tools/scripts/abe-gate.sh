#!/usr/bin/env bash
# ABE-BUG-02 build gate wrapper: first resolve a **dedicated** CARGO_TARGET_DIR for the current checkout,
# then run fmt / clippy / test, and finally audit artifact ownership.
#
# Background: when the main repo and each `.worktrees/*` share the same `target/`, the fingerprints of path dependencies cannot be stable
# enough to distinguish the source checkout, so build artifacts overwrite/reuse each other and the gate may run **another worktree's
# binary** (observed: fixture_matrix ran only 5 cases while the source has 6; the `.d` file's
# `# env-dep:CARGO_MANIFEST_DIR=` pointed to another worktree; along with an ld.so crash).
# Discipline document: docs/guides/worktree-dispatch-discipline.md §5.
#
# Usage:
#   tools/scripts/abe-gate.sh                  # the default three gates + artifact ownership audit
#   tools/scripts/abe-gate.sh --keep-going     # on any failure, still run the rest, then summarize
#   tools/scripts/abe-gate.sh --print-env      # print only the resolution and isolation verdict; no cargo
#   tools/scripts/abe-gate.sh --audit          # audit only the ownership of the existing target dir
#   tools/scripts/abe-gate.sh --task <id>      # explicit task id (default $HERMES_KANBAN_TASK, then the branch name abe/<id>)
#   tools/scripts/abe-gate.sh --target-dir <d> # explicit target dir (still subject to the isolation verdict)
#   tools/scripts/abe-gate.sh --allow-foreign-target   # troubleshooting only: allow taking over a foreign target dir
#   tools/scripts/abe-gate.sh --allow-nonlocal-fs      # troubleshooting only: allow a target dir on 9p/drvfs/cifs
#   tools/scripts/abe-gate.sh -- cargo test -p abe-ir  # after `--`, run as a single command; skip the default gates
#
# Target directory defaults to: $ABE_QA_BUILD_ROOT/<task-id>, with ABE_QA_BUILD_ROOT defaulting to $HOME/abe-qa-build
# (place it on local ext4: /mnt/o is a 9p mount, builds are slow, and shared writes amplify artifact cross-use).
#
# Exit codes: 0 all passed; 1 gate failure or isolation verdict failure; 2 usage/environment error.
# This script does not write repo content or run add / commit / merge / push / worktree changes.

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
        --task) [ $# -ge 2 ] || die "--task requires an argument"; opt_task=$2; shift 2 ;;
        --target-dir) [ $# -ge 2 ] || die "--target-dir requires an argument"; opt_target_dir=$2; shift 2 ;;
        --keep-going) keep_going=1; shift ;;
        --print-env) mode="print-env"; shift ;;
        --audit) mode="audit"; shift ;;
        --allow-foreign-target) allow_foreign=1; shift ;;
        --allow-nonlocal-fs) allow_nonlocal_fs=1; shift ;;
        -h|--help) usage; exit 0 ;;
        --) shift; custom_cmd=("$@"); break ;;
        *) die "unknown argument: $1 (see --help for usage)" ;;
    esac
done

repo_root=$(git rev-parse --show-toplevel 2>/dev/null) || die "current directory is not inside a git work tree"
cd "$repo_root" || die "cannot enter the repository root"

branch=$(git rev-parse --abbrev-ref HEAD)
head=$(git rev-parse HEAD)
short_head=$(git rev-parse --short HEAD)

# All registered checkouts (main repo + each dispatch worktree), used for the isolation verdict and artifact audit.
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
    [ -d "$target_dir" ] || die "target dir does not exist: $target_dir"
else
    mkdir -p "$target_dir" || die "cannot create target dir: $target_dir"
fi
target_dir=$(cd "$target_dir" && pwd -P) || die "cannot resolve target dir: $target_dir"

env_target=${CARGO_TARGET_DIR:-}
export CARGO_TARGET_DIR="$target_dir"

log_dir=${ABE_GATE_LOG_DIR:-$target_dir/abe-gate-logs}

# ---- Isolation verdict (fail-closed) -------------------------------------------------

is_under() { # is_under <path> <root>
    case "$1/" in
        "$2"/*) return 0 ;;
        *) return 1 ;;
    esac
}

resolve_check_fail=0
fail_msg=()

# 1. The target dir must not fall inside any checkout (including `<repo>/target` and each `.worktrees/*`).
#    When nested (.worktrees/x ⊆ main repo), report only the deepest one, to avoid repeating the same issue three times.
deepest=""
for wt in "${all_worktrees[@]}"; do
    if is_under "$target_dir" "$wt"; then
        if [ -z "$deepest" ] || [ ${#wt} -gt ${#deepest} ]; then
            deepest=$wt
        fi
    fi
done
if [ -n "$deepest" ]; then
    fail_msg+=("target dir falls inside a checkout: $target_dir ⊆ $deepest —— the shared checkout target/ is exactly the cross-use source this ticket forbids")
    resolve_check_fail=1
fi

# 2. Target dir ownership marker: a directory may be used by only one checkout (--audit is read-only and does not write the marker).
owner_file="$target_dir/.abe-gate-owner"
if [ "$mode" = "audit" ]; then
    if [ -f "$owner_file" ]; then
        echo "owner:           $(cat "$owner_file" 2>/dev/null)"
    else
        echo "owner:           (no ownership marker; audit is read-only, nothing written)"
    fi
elif [ -f "$owner_file" ]; then
    owner=$(cat "$owner_file" 2>/dev/null || true)
    if [ "$owner" != "$repo_root" ]; then
        if [ "$allow_foreign" -eq 1 ]; then
            echo "WARN: taking over a foreign target dir (owner=$owner); allowed by --allow-foreign-target"
            printf '%s\n' "$repo_root" > "$owner_file"
        else
            fail_msg+=("target dir is already in use by another checkout: owner=$owner, this checkout=$repo_root (use --target-dir, or confirm no concurrency then add --allow-foreign-target)")
            resolve_check_fail=1
        fi
    fi
elif [ -n "$(ls -A "$target_dir" 2>/dev/null | grep -v '^abe-gate-logs$' || true)" ]; then
    if [ "$allow_foreign" -eq 1 ]; then
        echo "WARN: target dir is non-empty with no ownership marker; taken over via --allow-foreign-target"
        printf '%s\n' "$repo_root" > "$owner_file"
    else
        fail_msg+=("target dir is non-empty but has no ownership marker (possibly left by another checkout): $target_dir (empty it, or add --allow-foreign-target)")
        resolve_check_fail=1
    fi
else
    printf '%s\n' "$repo_root" > "$owner_file"
fi

# 3. File system: only local disks are allowed; /mnt/* 9p/drvfs mounts are not on the recommended path.
fs_type=$(stat -f -c %T "$target_dir" 2>/dev/null || echo unknown)
case "$fs_type" in
    9p|v9fs|drvfs|cifs|smb|smb2|smb3)
        if [ "$allow_nonlocal_fs" -eq 1 ]; then
            echo "WARN: target dir is on $fs_type (allowed by --allow-nonlocal-fs)"
        else
            fail_msg+=("target dir is on $fs_type (network/mounted disk): $target_dir —— place it on local ext4 (default \$HOME/abe-qa-build/<task-id>)")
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
echo "target fs:       $fs_type (available $avail)"
echo "gate logs:       $log_dir"
if [ -n "$env_target" ] && [ "$env_target" != "$target_dir" ]; then
    case "$env_target" in
        "$repo_root"/*) echo "ignored env:     CARGO_TARGET_DIR=$env_target (falls inside a checkout; replaced)" ;;
        *) echo "ignored env:     CARGO_TARGET_DIR=$env_target (replaced with this ticket dedicated directory)" ;;
    esac
fi

if [ "$resolve_check_fail" -ne 0 ]; then
    if [ "$mode" = "audit" ]; then
        echo "NOTE: isolation verdict failed (--audit is read-only; continuing with the artifact ownership audit):"
        for m in "${fail_msg[@]}"; do
            echo "  - $m"
        done
    else
        echo "RESULT: FAIL (build artifact isolation verdict failed)"
        for m in "${fail_msg[@]}"; do
            echo "  - $m"
        done
        exit 1
    fi
else
    echo "PASS: build artifact isolation (dedicated target dir, no other checkout in use, not a mounted disk)"
fi
[ "$mode" = "audit" ] || mkdir -p "$log_dir" || die "cannot create the log directory: $log_dir"

# ---- Artifact ownership audit -----------------------------------------------------------

audit_target() {
    local profile_dir line dir wt matched hits foreign=0 total=0 deps_seen=0
    for profile_dir in "$target_dir"/debug "$target_dir"/release; do
        [ -d "$profile_dir/deps" ] || continue
        deps_seen=$((deps_seen + 1))
        # a) Repo paths in the dependency manifest: ownership must fall in this checkout (a more general cross-use fingerprint than env-dep).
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
            [ -n "$matched" ] || continue   # non-repo paths (/usr/..., ~/.cargo/registry/...) are ignored
            if [ "$matched" != "$repo_root" ]; then
                foreign=$((foreign + 1))
                [ "$foreign" -le 6 ] && echo "  FOREIGN: dependency manifest points to $token (belongs to $matched)"
            fi
        done < <(grep -h -o -E '/[^ :\\]+' "$profile_dir"/deps/*.d 2>/dev/null | sort -u)
        # b) CARGO_MANIFEST_DIR metadata recorded by rustc.
        while IFS= read -r line; do
            [ -n "$line" ] || continue
            dir=${line#*CARGO_MANIFEST_DIR=}
            dir=${dir%% *}
            # Take the deepest matching checkout: when nested (.worktrees/x ⊆ main repo), this avoids mispointing to the main repo.
            matched=""
            for wt in "${all_worktrees[@]}"; do
                if is_under "$dir" "$wt"; then
                    if [ -z "$matched" ] || [ ${#wt} -gt ${#matched} ]; then
                        matched=$wt
                    fi
                fi
            done
            [ -n "$matched" ] || continue   # non-repo paths (e.g. ~/.cargo/registry) do not participate in the audit
            total=$((total + 1))
            if [ "$matched" != "$repo_root" ]; then
                echo "  FOREIGN: $dir (belongs to $matched)"
                foreign=$((foreign + 1))
            fi
        done < <(grep -h -o '# env-dep:CARGO_MANIFEST_DIR=[^ ]*' "$profile_dir"/deps/*.d 2>/dev/null | sort -u)
    done
    if [ "$deps_seen" -eq 0 ]; then
        echo "SKIP: no build artifacts to audit yet ($target_dir/{debug,release}/deps does not exist)"
        return 0
    fi
    if [ "$foreign" -ne 0 ]; then
        echo "FAIL: artifacts contain $foreign traces from other checkouts —— this target dir verdict is untrustworthy"
        return 1
    fi
    echo "PASS: artifact ownership audit (no other checkout paths in the dependency manifest; all $total CARGO_MANIFEST_DIR metadata entries are in this checkout)"
    return 0
}

if [ "$mode" = "audit" ]; then
    audit_target || exit 1
    echo "RESULT: PASS"
    exit 0
fi

if [ "$mode" = "print-env" ]; then
    echo "RESULT: PASS (--print-env, no cargo executed)"
    exit 0
fi

# ---- Gate execution ---------------------------------------------------------------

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
echo "==> audit: artifact ownership"
audit_target || { failures+=("audit"); failed=1; }

echo
if [ "$failed" -eq 0 ]; then
    echo "RESULT: PASS (CARGO_TARGET_DIR=$target_dir, HEAD=$short_head, branch=$branch)"
    exit 0
fi
echo "RESULT: FAIL (CARGO_TARGET_DIR=$target_dir, HEAD=$short_head, branch=$branch)"
for f in "${failures[@]}"; do
    echo "  - $f"
done
exit 1
