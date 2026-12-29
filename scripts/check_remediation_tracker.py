#!/usr/bin/env python3
"""Remediation tracker consistency gate (audit ABE-N09 / ABE-N10 family).

`ABE-REMEDIATION-TRACKER-R1.md` is the single live status source for the 28
remediation tasks. It carries the same information twice: once in the §2 work
package summary table and once in the §3 task status table. Those two copies
drifted apart more than once (the audit found the summary disagreeing with the
task table for P0 and P3; a later correction re-introduced an off-by-one in
P5). A status table that lies about its own counts cannot be used as evidence
for a release decision.

This gate parses both tables and fails closed when they disagree:

  * a package's OPEN / IN_PROGRESS / IMPLEMENTED / TESTED / VERIFIED / CLOSED
    counts must equal the counts derived from its task rows;
  * a package's declared task count must equal the number of its task rows;
  * the grand total row must equal the sum of the package rows and the number
    of task rows;
  * every task row must carry exactly one status from the allowed set.

The 28-task remediation baseline (TD-001 ~ TD-028) was joined at R1.10 by the
governance task ABE-DOC-001, which owns the cross-document status
synchronization gate. Task ids therefore match `ABE-TD-nnn` and `ABE-DOC-nnn`.

Exit 0: the two tables agree.
Exit 1: they disagree; every mismatch is printed on stderr.
"""
from __future__ import annotations

import argparse
import collections
import re
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
TRACKER = Path("docs/assurance/remediation/ABE-REMEDIATION-TRACKER-R1.md")

STATUSES = ("OPEN", "IN_PROGRESS", "IMPLEMENTED", "TESTED", "VERIFIED", "CLOSED")

SECTION_RE = re.compile(r"^### 3\.(\d) (P\d)\b")
SUMMARY_SECTION_RE = re.compile(r"^## 2\. ")
SUMMARY_ROW_RE = re.compile(
    r"^\| (?P<label>[^|*][^|]*?) \| (?P<count>\d+) "
    r"\| (?P<open>\d+) \| (?P<in_progress>\d+) \| (?P<implemented>\d+) "
    r"\| (?P<tested>\d+) \| (?P<verified>\d+) \| (?P<closed>\d+) \|$"
)
TOTAL_ROW_RE = re.compile(
    r"^\| \*\*合计（(?P<count>\d+)）\*\* \| \*\*(?P<count2>\d+)\*\* "
    r"\| \*\*(?P<open>\d+)\*\* \| \*\*(?P<in_progress>\d+)\*\* "
    r"\| \*\*(?P<implemented>\d+)\*\* \| \*\*(?P<tested>\d+)\*\* "
    r"\| \*\*(?P<verified>\d+)\*\* \| \*\*(?P<closed>\d+)\*\* \|$"
)
TASK_ROW_RE = re.compile(
    r"^\| (?P<id>ABE-(?:TD|DOC)-\d{3}) \| (?P<name>[^|]*) \| (?P<deps>[^|]*) \| "
    r"`(?P<status>[A-Z_]+)`"
)


def parse(text: str) -> tuple[dict, dict, dict]:
    """Return (summary_rows, total_row, task_rows)."""
    summary: dict[str, dict] = {}
    total: dict | None = None
    tasks: list[dict] = []
    package: str | None = None
    in_summary_section = False

    for line in text.splitlines():
        if SUMMARY_SECTION_RE.match(line):
            in_summary_section = True
            package = None
            continue
        section = SECTION_RE.match(line)
        if section:
            in_summary_section = False
            package = section.group(2)
            continue
        if package is None and not in_summary_section:
            continue
        task = TASK_ROW_RE.match(line)
        if task and package is not None:
            tasks.append(
                {
                    "id": task.group("id"),
                    "name": task.group("name").strip(),
                    "status": task.group("status"),
                    "package": package,
                }
            )
            continue
        total_match = TOTAL_ROW_RE.match(line)
        if total_match:
            total = {
                "count": int(total_match.group("count")),
                "count2": int(total_match.group("count2")),
                **{s: int(total_match.group(s.lower())) for s in STATUSES},
            }
            continue
        summary_match = SUMMARY_ROW_RE.match(line)
        if summary_match and in_summary_section:
            label = summary_match.group("label").strip()
            key = label.split()[0]
            if re.fullmatch(r"P\d", key):
                summary[key] = {
                    "label": label,
                    "count": int(summary_match.group("count")),
                    **{s: int(summary_match.group(s.lower())) for s in STATUSES},
                }
    return summary, total or {}, tasks


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--tracker", default=str(REPO_ROOT / TRACKER))
    args = parser.parse_args()

    tracker = Path(args.tracker)
    try:
        text = tracker.read_text(encoding="utf-8")
    except OSError as exc:
        print(f"TRACKER FAIL: cannot read {tracker}: {exc}", file=sys.stderr)
        return 1

    summary, total, tasks = parse(text)
    errors: list[str] = []

    if not tasks:
        errors.append("no task rows found in the §3 task status table")
    if not summary:
        errors.append("no work package rows found in the §2 summary table")

    allowed = set(STATUSES)
    for task in tasks:
        if task["status"] not in allowed:
            errors.append(
                f"{task['id']} carries an unknown status {task['status']!r}"
            )

    # Per-package counts derived from the task rows.
    derived: dict[str, collections.Counter] = collections.defaultdict(
        collections.Counter
    )
    for task in tasks:
        derived[task["package"]][task["status"]] += 1

    for key, row in summary.items():
        counts = derived.get(key, collections.Counter())
        for status in STATUSES:
            want = row[status]
            got = counts.get(status, 0)
            if want != got:
                errors.append(
                    f"{row['label']}: summary says {status}={want}, "
                    f"but the task rows say {got}"
                )
        total_rows = sum(counts.get(s, 0) for s in STATUSES)
        if row["count"] != total_rows:
            errors.append(
                f"{row['label']}: summary says {row['count']} tasks, "
                f"but the task rows contain {total_rows}"
            )

    # The grand total must equal both the sum of the packages and the task rows.
    if summary:
        task_counts = collections.Counter(t["status"] for t in tasks)
        for status in STATUSES:
            declared = total.get(status)
            package_sum = sum(row[status] for row in summary.values())
            task_total = task_counts.get(status, 0)
            if declared != package_sum:
                errors.append(
                    f"total row says {status}={declared}, "
                    f"package rows sum to {package_sum}"
                )
            if declared != task_total:
                errors.append(
                    f"total row says {status}={declared}, "
                    f"task rows give {task_total}"
                )
        package_tasks = sum(row["count"] for row in summary.values())
        if total.get("count") != package_tasks or total.get("count") != len(tasks):
            errors.append(
                f"total row declares {total.get('count')} tasks, "
                f"package rows sum to {package_tasks}, task rows give {len(tasks)}"
            )

    if errors:
        for error in errors:
            print(f"TRACKER FAIL: {error}", file=sys.stderr)
        print(f"TRACKER FAIL: {len(errors)} inconsistency/inconsistencies", file=sys.stderr)
        return 1

    counts = collections.Counter(t["status"] for t in tasks)
    print(f"TRACKER PASS: {len(tasks)} task rows, {len(summary)} work packages agree")
    print("  " + ", ".join(f"{s}={counts.get(s, 0)}" for s in STATUSES))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
