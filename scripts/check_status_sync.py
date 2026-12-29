#!/usr/bin/env python3
"""Cross-document status synchronization gate (ABE-DOC-001).

The remediation tracker carries the status of every task exactly once, in
its §3 task status table. Several other documents restate that status for
readers who do not open the tracker — the "unfinished work" plan and the
assurance closure report. Those restatements had drifted badly: the plan
still claimed "0 TESTED" for P4 and P5, and the closure report still claimed
"TD-010 ~ 014 全部未实施" for tasks that had been tested weeks earlier.

A status table that lies about the work is worse than no status table: it is
evidence, and the release decision reads it. This gate therefore recomputes
every restated status from the tracker and fails closed on any disagreement:

  * `ABE-REMEDIATION-PENDING-R1.md` §2 — the per-package completion table
    must carry the same six status counts as the tracker's task rows;
  * `ABE-REMEDIATION-PENDING-R1.md` §3 — every per-task status cell must
    equal the tracker's status for that task;
  * `ABE-REMEDIATION-PENDING-R1.md` §4 — every acceptance-item row must
    carry a machine-readable status cell;
  * `ABE-ASSURANCE-CLOSURE-REPORT.md` §2.1 — the same for the closure
    report's implementation-progress snapshot;
  * `ABE-ASSURANCE-CLOSURE-REPORT.md` §3 — the per-status task summary
    (including its denominator) must equal the tracker's task rows.

A machine-readable status cell looks like `TD-001~005: 5 TESTED` or
`TD-015~018: 2 TESTED, 2 IMPLEMENTED`. It must be the *whole* cell, so a
prose mention of a task id can never be mistaken for a status cell.

The tracker is the single source of truth. A document that cannot be
recomputed is a document whose status was written by hand.

Exit 0: every restated status agrees with the tracker.
Exit 1: any disagreement; every mismatch is printed on stderr.
"""
from __future__ import annotations

import argparse
import re
import sys
from collections import Counter
from dataclasses import dataclass
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(Path(__file__).resolve().parent))

from check_remediation_tracker import STATUSES, parse as parse_tracker  # noqa: E402

TRACKER = Path("docs/assurance/remediation/ABE-REMEDIATION-TRACKER-R1.md")
PENDING = Path("docs/assurance/remediation/ABE-REMEDIATION-PENDING-R1.md")
CLOSURE = Path("docs/assurance/closure/ABE-ASSURANCE-CLOSURE-REPORT.md")

# The plan's §2 table: | label | N (TD-xxx~yyy) | open | in_progress |
# implemented | tested | verified | closed | completion |
PENDING_ROW_RE = re.compile(
    r"^\|\|\s*(?P<label>P\d[^|]*?)\s*\|\s*(?P<count>\d+)\s*\([^)]*\)\s*\|"
    r"\s*(?P<open>\d+)\s*\|\s*(?P<in_progress>\d+)\s*\|"
    r"\s*(?P<implemented>\d+)\s*\|\s*(?P<tested>\d+)\s*\|"
    r"\s*(?P<verified>\d+)\s*\|\s*(?P<closed>\d+)\s*\|"
)

# The plan's §3 per-task rows: | id | task | finding | risk | deps | status | ...
PENDING_TASK_ROW_RE = re.compile(
    r"^\|\s*(?P<id>(?:TD-\d{3}|DOC-\d{3}))\s*\|(?:[^|]*\|){4}\s*(?P<status>[A-Z_]+)"
)

# A machine-readable status cell. The whole cell must match, so a prose
# mention of a task id can never be read as a status cell.
STATUS_CELL_RE = re.compile(
    r"^\s*(?P<spec>ABE-DOC-\d{3}|DOC-\d{3}|TD-\d{3}(?:~\d{3})?)\s*:\s*"
    r"(?P<breakdown>\d+\s+[A-Z_]+(?:\s*,\s*\d+\s+[A-Z_]+)*)\s*$"
)

BREAKDOWN_RE = re.compile(
    r"(\d+)\s+(OPEN|IN_PROGRESS|IMPLEMENTED|TESTED|VERIFIED|CLOSED)"
)

# The closure report's §3 task summary rows: | `STATUS` | N / M | note |
CLOSURE_SUMMARY_ROW_RE = re.compile(
    r"^\|\s*`(?P<status>[A-Z_]+)`\s*\|\s*(?P<count>\d+)\s*/\s*(?P<total>\d+)\s*\|"
)


@dataclass(frozen=True)
class Paths:
    """The documents whose restated status is recomputed."""

    tracker: Path
    pending: Path
    closure: Path


def default_paths() -> Paths:
    return Paths(
        tracker=REPO_ROOT / TRACKER,
        pending=REPO_ROOT / PENDING,
        closure=REPO_ROOT / CLOSURE,
    )


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def section(text: str, heading: str) -> list[str]:
    """Return the lines of the `heading` section (until the next heading)."""
    out: list[str] = []
    inside = False
    for line in text.splitlines():
        if line.startswith(heading):
            inside = True
            continue
        if inside and line.startswith("## "):
            break
        if inside:
            out.append(line)
    return out


def tracker_tasks(paths: Paths) -> dict[str, str]:
    """Return {task id: status} from the tracker's §3 task status table."""
    _, _, tasks = parse_tracker(read(paths.tracker))
    return {t["id"]: t["status"] for t in tasks}


def tracker_packages(paths: Paths) -> dict[str, Counter]:
    """Return {package: status counter} from the tracker's §3 task rows."""
    _, _, tasks = parse_tracker(read(paths.tracker))
    packages: dict[str, Counter] = {}
    for row in tasks:
        packages.setdefault(row["package"], Counter())[row["status"]] += 1
    return packages


def breakdown(counter: Counter) -> str:
    """Render a status counter in the canonical cell format."""
    return ", ".join(
        f"{counter.get(status, 0)} {status}"
        for status in STATUSES
        if counter.get(status, 0)
    )


def parse_breakdown(cell: str) -> Counter:
    counter: Counter = Counter()
    for count, status in BREAKDOWN_RE.findall(cell):
        counter[status] += int(count)
    return counter


def tracker_id(raw: str) -> str:
    """Normalize "TD-007" / "DOC-001" to the tracker's "ABE-TD-007" form."""
    raw = raw.strip()
    return raw if raw.startswith("ABE-") else f"ABE-{raw}"


def expand(spec: str, tasks: dict[str, str]) -> list[str]:
    """Expand "TD-001~005" / "TD-008" / "ABE-DOC-001" into tracker task ids."""
    spec = spec.strip()
    if spec.startswith("ABE-DOC-"):
        return [spec] if spec in tasks else []
    if "~" in spec:
        start, end = spec.split("~", 1)
        prefix = "TD-" if start.startswith("TD-") else "DOC-"
        lo = int(start.rsplit("-", 1)[1])
        hi = int(end.rsplit("-", 1)[1] if "-" in end else end)
        width = len(start.rsplit("-", 1)[1])
        return [
            f"ABE-{prefix}{n:0{width}d}"
            for n in range(lo, hi + 1)
            if f"ABE-{prefix}{n:0{width}d}" in tasks
        ]
    task_id = tracker_id(spec)
    return [task_id] if task_id in tasks else []


def expected_for(spec: str, tasks: dict[str, str]) -> Counter | None:
    ids = expand(spec, tasks)
    if not ids:
        return None
    return Counter(tasks[i] for i in ids)


def check_pending_summary(paths: Paths, tasks: dict[str, str]) -> list[str]:
    """The plan's §2 completion table must agree with the tracker."""
    errors: list[str] = []
    derived = tracker_packages(paths)
    seen: set[str] = set()
    for line in section(read(paths.pending), "## 2."):
        match = PENDING_ROW_RE.match(line)
        if not match:
            continue
        label = match.group("label").strip()
        key = label.split()[0]
        if not re.fullmatch(r"P\d", key):
            continue
        seen.add(key)
        counts = derived.get(key, Counter())
        for status in STATUSES:
            want = int(match.group(status.lower()))
            got = counts.get(status, 0)
            if want != got:
                errors.append(
                    f"{paths.pending.name} §2 · {label}: says {status}={want}, "
                    f"but the tracker task rows say {got}"
                )
        total_rows = sum(counts.get(s, 0) for s in STATUSES)
        if int(match.group("count")) != total_rows:
            errors.append(
                f"{paths.pending.name} §2 · {label}: says {match.group('count')} tasks, "
                f"but the tracker task rows contain {total_rows}"
            )
    for key in sorted(derived):
        if key not in seen:
            errors.append(
                f"{paths.pending.name} §2: the plan has no completion row "
                f"for package {key}"
            )
    return errors


def check_pending_tasks(paths: Paths, tasks: dict[str, str]) -> list[str]:
    """The plan's §3 per-task status cells must equal the tracker's."""
    errors: list[str] = []
    checked = 0
    for line in section(read(paths.pending), "## 3."):
        match = PENDING_TASK_ROW_RE.match(line)
        if not match:
            continue
        raw_id = match.group("id")
        task_id = tracker_id(raw_id)
        if task_id not in tasks:
            errors.append(
                f"{paths.pending.name} §3: names {raw_id}, which is not a task "
                f"in the tracker"
            )
            continue
        checked += 1
        want = tasks[task_id]
        got = match.group("status")
        if got != want:
            errors.append(
                f"{paths.pending.name} §3 · {raw_id}: says {got}, but the "
                f"tracker says {want}"
            )
    if checked == 0:
        errors.append(f"{paths.pending.name} §3: no per-task rows were found")
    return errors


def check_status_cells(
    lines: list[str], label: str, tasks: dict[str, str]
) -> list[str]:
    """Every acceptance-item row must carry a recomputable status cell."""
    errors: list[str] = []
    rows = 0
    for line in lines:
        if not line.startswith("|"):
            continue
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if not cells or not re.match(r"^\*?\*?G\d", cells[0]):
            continue
        heading = cells[0]
        matched = [c for c in cells if STATUS_CELL_RE.match(c)]
        if not matched:
            errors.append(
                f"{label}: {heading} has no machine-readable status cell "
                f"(expected e.g. 'TD-001~005: 5 TESTED')"
            )
            continue
        if len(matched) > 1:
            errors.append(
                f"{label}: {heading} carries {len(matched)} status cells; "
                f"exactly one is allowed"
            )
            continue
        rows += 1
        cell = STATUS_CELL_RE.match(matched[0])
        spec = cell.group("spec")
        want = expected_for(spec, tasks)
        if want is None:
            errors.append(
                f"{label}: {heading} names {spec}, which is not a task in the tracker"
            )
            continue
        got = parse_breakdown(cell.group("breakdown"))
        if got != want:
            errors.append(
                f"{label}: {heading} says {breakdown(got)}, "
                f"but the tracker task rows say {breakdown(want)}"
            )
    if rows == 0:
        errors.append(f"{label}: no acceptance-item rows with a status cell were found")
    return errors


def run(paths: Paths) -> list[str]:
    errors: list[str] = []
    tasks = tracker_tasks(paths)
    if not tasks:
        return ["the tracker has no task rows"]
    errors.extend(check_pending_summary(paths, tasks))
    errors.extend(check_pending_tasks(paths, tasks))
    errors.extend(check_closure_summary(paths, tasks))
    errors.extend(
        check_status_cells(section(read(paths.pending), "## 4."), f"{paths.pending.name} §4", tasks)
    )
    errors.extend(
        check_status_cells(
            section(read(paths.closure), "## 2.1"), f"{paths.closure.name} §2.1", tasks
        )
    )
    return errors


def check_closure_summary(paths: Paths, tasks: dict[str, str]) -> list[str]:
    """The closure report's §3 task summary must agree with the tracker."""
    errors: list[str] = []
    counts = Counter(tasks.values())
    total = len(tasks)
    seen: set[str] = set()
    for line in section(read(paths.closure), "## 3."):
        match = CLOSURE_SUMMARY_ROW_RE.match(line)
        if not match:
            continue
        status = match.group("status")
        seen.add(status)
        want = counts.get(status, 0)
        got = int(match.group("count"))
        if got != want:
            errors.append(
                f"{paths.closure.name} §3: says {status}={got}, but the tracker "
                f"task rows give {want}"
            )
        declared_total = int(match.group("total"))
        if declared_total != total:
            errors.append(
                f"{paths.closure.name} §3: says the task total is {declared_total}, "
                f"but the tracker carries {total} task rows"
            )
    missing = sorted(set(STATUSES) - seen)
    if missing:
        errors.append(
            f"{paths.closure.name} §3: has no summary row for {', '.join(missing)}"
        )
    return errors


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    defaults = default_paths()
    parser.add_argument("--tracker", default=str(defaults.tracker))
    parser.add_argument("--pending", default=str(defaults.pending))
    parser.add_argument("--closure", default=str(defaults.closure))
    args = parser.parse_args()

    paths = Paths(
        tracker=Path(args.tracker),
        pending=Path(args.pending),
        closure=Path(args.closure),
    )
    try:
        errors = run(paths)
    except OSError as exc:
        print(f"STATUS-SYNC FAIL: cannot read a document: {exc}", file=sys.stderr)
        return 1

    if errors:
        for error in errors:
            print(f"STATUS-SYNC FAIL: {error}", file=sys.stderr)
        print(
            f"STATUS-SYNC FAIL: {len(errors)} cross-document status "
            f"disagreement(s)",
            file=sys.stderr,
        )
        return 1

    tasks = tracker_tasks(paths)
    counts = Counter(tasks.values())
    print(
        f"STATUS-SYNC PASS: {len(tasks)} tracker task rows agree with the "
        f"plan's §2/§3/§4 and the closure report's §2.1/§3"
    )
    print("  " + ", ".join(f"{s}={counts.get(s, 0)}" for s in STATUSES))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
