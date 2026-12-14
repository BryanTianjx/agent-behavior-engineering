#!/usr/bin/env python3
"""Workflow YAML structure gate (Issue #44, ABE-AUD-003 AUD3-F01).

A workflow whose YAML does not parse produces no jobs at all: the Jobs API
returns an empty list and the run can report success without executing anything.
That must never be read as a passing run.

This gate:
  1. parses the workflow with a real YAML parser (a stray root-level pipe or a
     broken job indentation is a parse error);
  2. checks that the workflow declares the expected jobs, so a workflow that
     parses but lost a required job is still rejected.

Usage:
    check_workflow_yaml.py FILE [--require-job NAME]...
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

try:
    import yaml
except ImportError:  # pragma: no cover - environment problem, fail closed
    print("WORKFLOW YAML GATE FAIL: PyYAML is not available; cannot validate the workflow",
          file=sys.stderr)
    raise SystemExit(1)


def fail(message: str) -> None:
    print(f"WORKFLOW YAML GATE FAIL: {message}", file=sys.stderr)
    raise SystemExit(1)


def check_workflow(path: Path, required_jobs: list) -> list:
    """Return a list of problems with the workflow (empty means it is valid)."""
    problems: list = []

    if not path.exists():
        return [f"workflow file not found: {path}"]

    text = path.read_text(encoding="utf-8")
    try:
        doc = yaml.safe_load(text)
    except yaml.YAMLError as exc:
        return [f"{path}: workflow YAML does not parse: {exc}"]

    if not isinstance(doc, dict):
        return [f"{path}: workflow must be a YAML mapping at the top level"]

    for key in ("name", "jobs"):
        if key not in doc:
            problems.append(f"{path}: workflow is missing the top-level key {key!r}")

    # YAML 1.1 parses an unquoted `on:` key as the boolean True (the "Norway
    # problem"), so the trigger block may appear under either name.
    if "on" not in doc and True not in doc:
        problems.append(f"{path}: workflow is missing the top-level key 'on'")

    jobs = doc.get("jobs")
    if not isinstance(jobs, dict):
        problems.append(f"{path}: workflow has no jobs mapping")
        return problems

    if not jobs:
        problems.append(f"{path}: workflow declares zero jobs (a run would execute nothing)")

    for job in required_jobs:
        if job not in jobs:
            problems.append(f"{path}: required job {job!r} is missing")

    for name, job in jobs.items():
        if not isinstance(job, dict):
            problems.append(f"{path}: job {name!r} must be a mapping")
            continue
        if "uses" not in job and "steps" not in job:
            problems.append(f"{path}: job {name!r} declares neither 'uses' nor 'steps'")

    return problems


def main() -> None:
    parser = argparse.ArgumentParser(description="Workflow YAML structure gate")
    parser.add_argument("workflow", help="path to the workflow file")
    parser.add_argument("--require-job", action="append", default=[],
                        help="job that must be present (repeatable)")
    args = parser.parse_args()

    problems = check_workflow(Path(args.workflow), list(args.require_job))
    if problems:
        for problem in problems:
            print(problem, file=sys.stderr)
        fail(f"{len(problems)} workflow problem(s) in {args.workflow}")

    print(f"WORKFLOW YAML GATE PASS: {args.workflow} parses and declares the required jobs")
    raise SystemExit(0)


if __name__ == "__main__":
    main()
