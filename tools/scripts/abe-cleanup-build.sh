#!/usr/bin/env bash
# ABE build-artifact reclamation: delete the exclusive CARGO_TARGET_DIR of cards that are already finished.
#
# Rationale: §5.2 requires every checkout to own a dedicated CARGO_TARGET_DIR (default
# $HOME/abe-qa-build/<task-id>). Each finished card therefore leaves a full Rust build tree behind
# (measured: 28 cards accumulated 98 GB in one tree, 3-8 GB each). `cargo clean` never sees these
# directories because each one is a separate explicit CARGO_TARGET_DIR, not a workspace target/.
#
# Safety model -- deletion eligibility is decided by CARD STATUS, never by mtime or by "no cargo
# process right now":
#   * A card whose status is done/archived  -> eligible for reclamation.
#   * Any other status (todo/ready/running/blocked/review/scheduled/triage) -> KEEP, always.
#   * A target dir whose name does not correspond to any card -> KEEP (unknown provenance).
#   * A target dir belonging to a card that is still in flight -> KEEP, even if it looks old.
# Rationale for the status-based rule: a worker parked in an LLM turn writes nothing for minutes,
# so mtime and "no cargo process running" both under-report liveness.
#
# The gate script abe-gate.sh deliberately does NOT clean target dirs (§6): cleaning there would
# destroy a concurrent worker's cache and evidence. This script is the separate, explicitly
# invoked close-out step.
#
# Usage:
#   tools/scripts/abe-cleanup-build.sh              # reclaim finished cards' target dirs
#   tools/scripts/abe-cleanup-build.sh --dry-run    # list what would be deleted, delete nothing
#   tools/scripts/abe-cleanup-build.sh --all        # also reclaim dirs with no matching card (off by default)
#
# Exit codes: 0 all done; 1 usage/environment error.
# This script deletes ONLY paths under $ABE_QA_BUILD_ROOT. It never touches the repository, the
# worktrees, git state, or any card in a non-terminal status.

set -u
set -o pipefail

build_root=${ABE_QA_BUILD_ROOT:-$HOME/abe-qa-build}
dry_run=0
include_unknown=0

usage() {
    sed -n '2,30p' "$0" | sed 's/^# \{0,1\}//'
}

while [ $# -gt 0 ]; do
    case "$1" in
        --dry-run) dry_run=1; shift ;;
        --all) include_unknown=1; shift ;;
        -h|--help) usage; exit 0 ;;
        *) echo "unknown argument: $1 (see --help)" >&2; exit 2 ;;
    esac
done

# ---- Locate the board database --------------------------------------------------
# The card id is the target dir name (abe-gate.sh resolves task_id from HERMES_KANBAN_TASK or the
# abe/<id> branch name, so the dir name IS the card id).

db=""
if [ -n "${HERMES_KANBAN_DB:-}" ]; then
    # An explicitly provided database must exist. Silently falling back to another board here
    # would apply the WRONG card statuses to the deletion decision.
    if [ ! -f "$HERMES_KANBAN_DB" ]; then
        echo "FAIL: HERMES_KANBAN_DB points at a missing file: $HERMES_KANBAN_DB" >&2
        echo "       refusing to guess another board's card statuses; NOTHING is deleted." >&2
        exit 2
    fi
    db="$HERMES_KANBAN_DB"
else
    # Fall back to the abe board under the Hermes kanban home.
    kanban_home=${HERMES_KANBAN_HOME:-$HOME/.hermes/kanban}
    for cand in "$kanban_home"/boards/abe/kanban.db "$kanban_home/boards/abe/kanban.db"; do
        if [ -f "$cand" ]; then db="$cand"; break; fi
    done
fi

if [ -z "$db" ] || [ ! -f "$db" ]; then
    echo "FAIL: cannot locate the abe board database (tried HERMES_KANBAN_DB, $HOME/.hermes/kanban/boards/abe/kanban.db)" >&2
    echo "       without it, card status cannot be established, so NOTHING is deleted." >&2
    exit 2
fi

if ! command -v python3 >/dev/null 2>&1; then
    echo "FAIL: python3 is required to read the board database" >&2
    exit 2
fi

# ---- Collect card statuses -------------------------------------------------------
# Emit one line per card: <status>\t<id>\t<alias-set>
#
# A target dir is named after a card's topic, not necessarily after its id. Observed real names:
# "issue22", "issue-05", "baseline", "verify-vA", "audit-pr16", "wip", "digest-check",
# "main-baseline-2026-12-06". So the dir name must be matched against several aliases derived
# from the card title, and the match must stay EXACT (never substring) so one card's dir can
# never be attributed to a different card.
#
# Alias set per card:
#   <id>                      e.g. t_1e827ae1
#   "issue<N>" / "issue-<N>"  from a "#N" reference  e.g. #51 -> issue51 / issue-51
#   "<ticket>-<n>"            from a leading "ABE-<X>-<N>"  e.g. abe-bug-02
#   "<word>"                  every significant word of the title, lowercased
card_status=$(python3 - "$db" <<'PY'
import re, sqlite3, sys

db = sys.argv[1]
con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
try:
    rows = con.execute("SELECT id, status, title FROM tasks").fetchall()
except sqlite3.Error as e:
    print(f"__DBERROR__{e}", file=sys.stderr)
    sys.exit(3)

STOP = {
    "abe", "the", "and", "for", "with", "must", "not", "all", "any", "via", "per",
    "a", "an", "of", "to", "in", "on", "is", "be", "by", "at", "or", "as", "it",
}


def aliases(title):
    s = (title or "").strip().lower()
    out = set()

    # "#51" -> issue51 / issue-51
    for m in re.finditer(r"#\s*(\d+)", s):
        n = m.group(1)
        out.add("issue" + n)
        out.add("issue-" + n)

    # "abe-bug-02" -> bug-02 (also allow "abe-bug-02")
    m = re.match(r"abe[- ]?([a-z]+)[- ]?(\d+)", s)
    if m:
        out.add(f"{m.group(1)}-{m.group(2)}")
        out.add(f"{m.group(1)}{m.group(2)}")

    # Significant words, plus the first hyphen-joined token pair (e.g. "digest-check").
    words = re.findall(r"[a-z0-9]+", s)
    for w in words:
        if w not in STOP and len(w) > 1:
            out.add(w)
    for a, b in zip(words, words[1:]):
        if a not in STOP and b not in STOP:
            out.add(f"{a}-{b}")

    return out


for cid, status, title in rows:
    print(f"{status}\t{cid}\t{','.join(sorted(aliases(title)))}")
PY
)

if [ $? -ne 0 ]; then
    echo "FAIL: cannot read the board database: $db" >&2
    exit 2
fi

total_cards=$(printf '%s\n' "$card_status" | grep -c . || true)

# ---- Inventory the build root ----------------------------------------------------
# Reject a build root that resolves outside the home directory or is a mount point: the
# deletion set must never escape to /mnt/*, /, or another checkout. This check runs BEFORE the
# "root does not exist" exit, so an out-of-bounds path is refused rather than silently accepted.
build_root_abs=$(cd "$build_root" 2>/dev/null && pwd -P) || build_root_abs="$build_root"
case "$build_root_abs" in
    "$HOME"/*) ;;
    *)
        echo "FAIL: refusing to operate on a build root outside \$HOME: $build_root_abs" >&2
        echo "       (the deletion set must never escape to /mnt/*, /, or a checkout)" >&2
        exit 2 ;;
esac
if [ -d "$build_root_abs" ]; then
    fs_type=$(stat -f -c %T "$build_root_abs" 2>/dev/null || echo unknown)
    case "$fs_type" in
        9p|v9fs|drvfs|cifs|smb|smb2|smb3)
            echo "FAIL: build root is on a $fs_type mount ($build_root_abs); §5.2 requires local ext4" >&2
            exit 2 ;;
    esac
else
    # Nothing to reclaim; the boundary check above already passed.
    echo "build root does not exist: $build_root_abs (nothing to reclaim)"
    exit 0
fi

echo "build root:  $build_root_abs ($fs_type)"
echo "board db:    $db"
echo "cards:       $total_cards"
echo

if [ -z "$(ls -A "$build_root_abs" 2>/dev/null)" ]; then
    echo "no build dirs to reclaim"
    exit 0
fi

reclaimed=0
kept=0
skipped_unknown=0
freed_dirs=""

for d in "$build_root_abs"/*; do
    [ -e "$d" ] || continue
    name=$(basename "$d")

    # --- Decide eligibility by card status ---
    # A dir name matches a card when it equals the card id or one of that card's title aliases.
    # Matching is exact (case-folded, never substring) so one card's dir can never be
    # attributed to a different card.
    #
    # When several cards match the same dir name, the CONSERVATIVE status wins: a dir is only
    # reclaimed if EVERY matching card is finished. One in-flight match is enough to keep it.
    norm=$(printf '%s' "$name" | tr '[:upper:]' '[:lower:]')
    statuses=$(printf '%s\n' "$card_status" | awk -F'\t' -v n="$norm" '
        $2 == n { print $1; next }
        $3 != "" {
            m = split($3, a, ",")
            for (i = 1; i <= m; i++) if (a[i] == n) { print $1; next }
        }
    ' | sort -u)

    if [ -z "$statuses" ]; then
        # No card matches this dir name -> unknown provenance -> keep by default.
        if [ "$include_unknown" -eq 1 ]; then
            reason="no matching card (--all: reclaiming anyway)"
            action="reclaim"
        else
            skipped_unknown=$((skipped_unknown + 1))
            echo "  KEEP   $name   (no matching card; unknown provenance -- use --all to reclaim)"
            kept=$((kept + 1))
            continue
        fi
    else
        # Every matching card must be finished before the dir may be reclaimed.
        inflight=$(printf '%s\n' "$statuses" | grep -vx -e 'done' -e 'archived' || true)
        if [ -n "$inflight" ]; then
            echo "  KEEP   $name   (card status=$(printf '%s' "$inflight" | tr '\n' ',' | sed 's/,$//') -- still in flight)"
            kept=$((kept + 1))
            continue
        fi
        reason="card status=$(printf '%s' "$statuses" | tr '\n' ',' | sed 's/,$//')"
        action="reclaim"
    fi

    # --- Reclaim ---
    if [ "$dry_run" -eq 1 ]; then
        size=$(du -sh "$d" 2>/dev/null | cut -f1)
        echo "  WOULD  $name   ${size:-?}  ($reason)"
        reclaimed=$((reclaimed + 1))
        continue
    fi

    rm -rf -- "$d" || { echo "  FAIL   $name   (rm failed)" >&2; continue; }
    if [ -e "$d" ]; then
        echo "  FAIL   $name   (still exists after rm -- locked or partially removed)" >&2
        continue
    fi
    echo "  rm     $name   ($reason)"
    reclaimed=$((reclaimed + 1))
    freed_dirs="$freed_dirs $name"
done

echo
if [ "$dry_run" -eq 1 ]; then
    echo "DRY RUN: $reclaimed dir(s) would be reclaimed, $kept kept, $skipped_unknown unknown-provenance kept"
else
    echo "reclaimed $reclaimed dir(s), kept $kept (incl. $skipped_unknown unknown-provenance)"
    [ -n "$freed_dirs" ] && echo "reclaimed:$freed_dirs"
fi
echo "re-run 'df -h' to measure the freed space (the WSL ext4.vhdx is sparse, so C: reclaims it too)."
exit 0
