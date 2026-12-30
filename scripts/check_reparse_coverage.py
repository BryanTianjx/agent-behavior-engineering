#!/usr/bin/env python3
"""Reparse-boundary coverage gate (ABE-TD-016 / ABE-TD-017).

A Windows reparse-boundary case that cannot run prints `ABE-STORAGE-SKIP` and
returns early — and an early return still reports "ok". Because the Rust test
harness captures stdout for passing tests, that marker is invisible unless the
suite is run with `--nocapture`. A run that hides the marker therefore cannot
distinguish "the assertion passed" from "the assertion never ran": this is
exactly how an earlier evidence file came to read "10 passed / 0 ignored"
while seven assertions had silently been removed.

This gate reads the suite's `--nocapture` output and decides, per variant,
whether the coverage is real:

  * the suite declares what each variant needs
    (`ABE-REPARSE-CAPABILITIES`) — that declaration is the single source of
    truth, so the gate never guesses which capability a variant was short of;
  * a variant that neither ran nor reported a skip is a **failure** — the
    test vanished;
  * a variant whose capability is `junction` (plain `mklink /J`, which works
    on any stock Windows) may never be skipped — it is always required;
  * a variant whose capability is `privilege` (a native Windows symlink) or
    `wsl` (the one-way-junction fixture bridge) may be skipped, and the skip
    is reported with its reason — but the caller can declare that capability
    **required** (`--require-capability privilege`), which turns such a skip
    into a failure. A CI runner that is expected to have the capability must
    say so, otherwise an unverified boundary reads as a passing one;
  * a skip of a variant the contract does not declare is a failure — the
    contract is out of date.

Exit 0: the coverage is real under the requested policy.
Exit 1: at least one failure; every failure is printed on stderr.
"""
from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

CAPABILITY_MARKER = "ABE-REPARSE-CAPABILITIES"
SKIP_MARKER = "ABE-STORAGE-SKIP"

# A capability that every host must have: a plain directory junction needs no
# special privilege, so a skip here is never an environment excuse.
ALWAYS_REQUIRED = "junction"

DECLARATION_RE = re.compile(rf"{CAPABILITY_MARKER}:\s*(.*)")
SKIP_RE = re.compile(rf"{SKIP_MARKER}:\s*([A-Za-z0-9_]+)\s*(?:—|–|-)\s*(.*)")
REPORTED_RE = re.compile(r"\btest\s+([A-Za-z0-9_]+)\s+\.\.\.")


def parse(text: str) -> tuple[dict[str, str], dict[str, str], set[str]]:
    """Return (declared capability per variant, skip reason per variant, reported)."""
    declared: dict[str, str] = {}
    for line in text.splitlines():
        match = DECLARATION_RE.search(line)
        if not match:
            continue
        for entry in match.group(1).split(","):
            entry = entry.strip()
            if not entry or "=" not in entry:
                continue
            case, capability = entry.split("=", 1)
            declared[case.strip()] = capability.strip()

    skipped: dict[str, str] = {}
    for line in text.splitlines():
        match = SKIP_RE.search(line)
        if match:
            skipped[match.group(1)] = match.group(2).strip()

    reported = {m.group(1) for m in REPORTED_RE.finditer(text)}
    return declared, skipped, reported


def evaluate(
    text: str, required_capabilities: set[str]
) -> tuple[list[str], list[str], dict[str, str]]:
    """Return (failures, notes, capability per variant)."""
    declared, skipped, reported = parse(text)
    failures: list[str] = []
    notes: list[str] = []
    capability_of: dict[str, str] = {}

    if not declared:
        failures.append(
            f"the suite did not print a {CAPABILITY_MARKER} declaration — "
            f"the run cannot be judged (was it run with --nocapture?)"
        )
        return failures, notes, capability_of

    for case in sorted(declared):
        capability = declared[case]
        capability_of[case] = capability
        if case not in reported:
            failures.append(
                f"{case}: neither executed nor reported a skip — the variant "
                f"is missing from the run"
            )
            continue
        if case not in skipped:
            continue
        reason = skipped[case]
        if capability == ALWAYS_REQUIRED:
            failures.append(
                f"{case}: skipped, but its capability is '{capability}', which "
                f"every host has — the skip is not an environment excuse "
                f"(reason: {reason})"
            )
        elif capability in required_capabilities:
            failures.append(
                f"{case}: skipped, but the '{capability}' capability was "
                f"declared required for this run (reason: {reason})"
            )
        else:
            notes.append(
                f"{case}: skipped — the '{capability}' capability is absent "
                f"on this host (reason: {reason})"
            )

    for case in sorted(set(skipped) - set(declared)):
        failures.append(
            f"{case}: skipped, but the capability contract does not declare "
            f"it — the contract is out of date"
        )

    return failures, notes, capability_of


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--output", required=True, help="the --nocapture output file")
    parser.add_argument(
        "--require-capability",
        action="append",
        default=[],
        choices=["privilege", "wsl"],
        help="a capability whose absence must fail the gate (repeatable)",
    )
    parser.add_argument(
        "--report-only",
        action="store_true",
        help="print the verdict without failing — used to measure a host's "
        "capability before a policy is set",
    )
    args = parser.parse_args()

    path = Path(args.output)
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError as exc:
        print(f"REPARSE-COVERAGE FAIL: cannot read {path}: {exc}", file=sys.stderr)
        return 1

    required = set(args.require_capability)
    failures, notes, capability_of = evaluate(text, required)

    for note in notes:
        print(f"REPARSE-COVERAGE NOTE: {note}")

    if args.report_only:
        for failure in failures:
            print(f"REPARSE-COVERAGE WOULD-FAIL: {failure}")
        print(
            f"REPARSE-COVERAGE REPORT-ONLY: {len(failures)} would-be failure(s) "
            f"across {len(capability_of)} declared variants "
            f"(the gate was asked not to fail)"
        )
        return 0

    for failure in failures:
        print(f"REPARSE-COVERAGE FAIL: {failure}", file=sys.stderr)

    if failures:
        print(
            f"REPARSE-COVERAGE FAIL: {len(failures)} coverage failure(s) "
            f"across {len(capability_of)} declared variants",
            file=sys.stderr,
        )
        return 1

    executed = len(capability_of) - len(notes)
    print(
        f"REPARSE-COVERAGE PASS: {executed}/{len(capability_of)} variants "
        f"really executed; {len(notes)} skipped for an absent capability"
    )
    for case in sorted(capability_of):
        state = "skipped" if any(case in note for note in notes) else "executed"
        print(f"  {case}: {state} (needs {capability_of[case]})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
