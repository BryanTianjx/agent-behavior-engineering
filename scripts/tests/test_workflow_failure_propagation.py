#!/usr/bin/env python3
"""Static assertions that the deep quality-gate jobs do not swallow failures.

Issue #45 (AUD3-F02) removed the `|| true` wrappers that let a failing
`cargo-fuzz` build/run, `cargo-mutants` run or workspace test leave the job
green. The fix lives in `.github/workflows/ci.yml`, and a YAML edit can
silently reintroduce it — a workflow that reads as fail-closed behaves
differently if a future step adds `|| true` back.

This module asserts the property on the workflow source: within the
`fuzz-testing`, `mutation-testing` and `quality-deep` jobs, no step may
swallow a non-zero exit, and the `if: always()` steps may only be diagnostic
or artifact-upload steps (they must not gate the job's exit status).
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent.parent
CI_YML = REPO_ROOT / ".github" / "workflows" / "ci.yml"

GATED_JOBS = ("fuzz-testing", "mutation-testing", "quality-deep")

# Steps whose only job is to publish diagnostics; `if: always()` on these is
# correct because they must run even when an earlier step failed.
DIAGNOSTIC_STEP_MARKERS = ("upload", "report", "notice", "scope", "summary")

# Any of these constructs swallows a non-zero exit.
SWALLOWING_PATTERNS = (
    r"\|\|\s*true",
    r"\|\|\s*:\s*$",           # `cmd || :`
    r";\s*true\s*$",
    r"set\s+\+e\b",
    r"continue-on-error:\s*true",
    r"-\|\|\s*true",
)


def _job_block(text: str, job: str) -> str:
    """Return the YAML body of one top-level job."""
    lines = text.splitlines()
    start = None
    for i, line in enumerate(lines):
        if re.match(rf"^  {re.escape(job)}:\s*$", line):
            start = i
            break
    if start is None:
        raise AssertionError(f"job {job!r} is not declared in {CI_YML}")
    end = len(lines)
    for j in range(start + 1, len(lines)):
        if re.match(r"^  [A-Za-z0-9_-]+:\s*$", lines[j]):
            end = j
            break
    return "\n".join(lines[start:end])


def _steps_with_if_always(job_block: str) -> list[str]:
    """Return the names of steps in this job that carry `if: always()`."""
    names = []
    lines = job_block.splitlines()
    for i, line in enumerate(lines):
        if re.match(r"^\s+if:\s*always\(\)\s*$", line):
            # walk backwards to the nearest "- name:" / "- uses:" marker
            for k in range(i - 1, -1, -1):
                m = re.match(r"^\s*- (?:name|uses):\s*(.+)$", lines[k])
                if m:
                    names.append(m.group(1).strip())
                    break
    return names


def test_gated_jobs_exist():
    text = CI_YML.read_text(encoding="utf-8")
    for job in GATED_JOBS:
        _job_block(text, job)


def test_no_step_in_gated_jobs_swallows_failures():
    text = CI_YML.read_text(encoding="utf-8")
    offenders = []
    for job in GATED_JOBS:
        block = _job_block(text, job)
        for pattern in SWALLOWING_PATTERNS:
            for m in re.finditer(pattern, block, re.MULTILINE):
                offenders.append(f"{job}: {m.group(0)!r}")
    assert not offenders, (
        "deep-gate jobs must not swallow a non-zero exit; found: "
        + "; ".join(offenders)
    )


def test_if_always_only_on_diagnostic_steps():
    text = CI_YML.read_text(encoding="utf-8")
    offenders = []
    for job in GATED_JOBS:
        block = _job_block(text, job)
        for step in _steps_with_if_always(block):
            lowered = step.lower()
            if not any(marker in lowered for marker in DIAGNOSTIC_STEP_MARKERS):
                offenders.append(f"{job}: {step}")
    assert not offenders, (
        "`if: always()` may only guard diagnostic/artifact steps in the "
        "deep-gate jobs; found: " + "; ".join(offenders)
    )


def test_fuzz_gate_reports_its_scope():
    """The fuzz job must state which gate ran, so a job that executed no fuzz
    gate is not readable as a successful fuzz run (Issue #45: PASS / FAIL /
    NOT RUN must be distinguishable)."""
    text = CI_YML.read_text(encoding="utf-8")
    block = _job_block(text, "fuzz-testing")
    assert "NOT RUN" in block, "the fuzz job must be able to report NOT RUN"
    assert "Report fuzz gate scope" in block, "the fuzz job must report its gate scope"


def test_mutation_gate_step_is_not_wrapped():
    """The mutation job must run the real gate script and check its exit code."""
    text = CI_YML.read_text(encoding="utf-8")
    block = _job_block(text, "mutation-testing")
    assert "scripts/mutation_gate.py" in block, "the mutation gate must be invoked"
    assert "--min-score" in block, "the mutation gate must keep its threshold"


def main() -> int:
    failures = []
    for name, fn in sorted(globals().items()):
        if not name.startswith("test_") or not callable(fn):
            continue
        try:
            fn()
            print(f"PASS {name}")
        except AssertionError as exc:
            failures.append((name, str(exc)))
            print(f"FAIL {name}: {exc}")
    if failures:
        print(f"\n{len(failures)} workflow-binding assertion(s) failed", file=sys.stderr)
        return 1
    print("\ndeep-gate jobs are bound to fail-closed in the workflow source")
    return 0


if __name__ == "__main__":
    sys.exit(main())
