#!/usr/bin/env python3
"""Mutation testing gate (ABE-AUD-003 R1.0, AUD3-F09 / Issue #52).

Parses a machine-readable cargo-mutants report and enforces the mutation
quality gate:

  * Minimum mutation score threshold (default 80%).
  * Critical mutants must all be killed (no surviving critical mutants).
  * Every surviving non-critical mutant must be covered by an exception
    register entry with owner, justification and expiry.
  * Missing report -> fail closed.
  * Missing report file -> fail closed.

Exit codes:
  0 - gate passed
  1 - gate failed (prints actionable diagnostics)
  2 - usage / input error
"""

from __future__ import annotations

import argparse
import json
import sys
from datetime import datetime, timezone
from pathlib import Path

# ---------------------------------------------------------------------------
# Configuration
# ---------------------------------------------------------------------------

DEFAULT_MIN_SCORE = 80.0  # minimum mutation score (%)
EXCEPTION_REGISTER_DEFAULT = "config/mutation-exceptions.json"
CRITICAL_MUTANT_KEYWORDS = ("trust", "evidence", "capability", "security")


def fail(message: str, code: int = 1) -> None:
    print(f"MUTATION GATE FAIL: {message}", file=sys.stderr)
    sys.exit(code)


# ---------------------------------------------------------------------------
# Report loading
# ---------------------------------------------------------------------------


def load_report(path: Path) -> dict:
    if not path.exists():
        fail(f"mutation report not found: {path} (cargo-mutants did not produce output)", 1)
    data: object = None
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        fail(f"mutation report is not valid JSON: {path} ({exc})", 1)
    assert isinstance(data, dict), "unreachable: fail() exits on non-dict"
    if not isinstance(data, dict):
        fail(f"mutation report root must be a JSON object", 1)
    return data


def _summary_from_outcomes_v27(report: dict) -> dict:
    """Normalise cargo-mutants 27.x outcomes.json into a summary dict.

    Top-level keys: total_mutants, missed, caught, timeout, unviable, success.
    """
    return {
        "total": report.get("total_mutants", 0),
        "killed": report.get("caught", 0) + report.get("timeout", 0),
        "surviving": report.get("missed", 0),
        "unviable": report.get("unviable", 0),
    }


def _normalise_status(raw: str) -> str:
    """Map cargo-mutants status strings to killed / surviving / unviable.

    cargo-mutants 27.x uses camel-case names like CaughtMutant / MissedMutant /
    UnviableMutant / TimeoutMutant / CompileErrorMutant; older versions may use
    plain words like killed / survived / timeout.  Normalise all to a stable set.
    """
    s = str(raw).strip().lower().removesuffix("mutant").replace("_", " ").replace("-", " ")
    tokens = s.split()
    first = tokens[0] if tokens else ""
    if first in ("caught", "killed", "timeout", "compileerror", "compile_error"):
        return "killed"
    if first in ("missed", "survived", "surviving"):
        return "surviving"
    if first in ("unviable",):
        return "unviable"
    return first  # fall through; caller treats unknown as surviving


def _mutants_from_outcomes_v27(report: dict) -> list[dict]:
    """Extract mutant entries from cargo-mutants 27.x outcomes list."""
    mutants: list[dict] = []
    for outcome in report.get("outcomes", []):
        if not isinstance(outcome, dict):
            continue
        scenario = outcome.get("scenario")
        if not isinstance(scenario, dict) or "Mutant" not in scenario:
            # Baseline or non-mutant outcome — skip.
            continue
        m = scenario["Mutant"]
        if not isinstance(m, dict):
            continue
        raw_status = str(outcome.get("summary", ""))
        status = _normalise_status(raw_status)
        mutants.append({
            "id": m.get("name"),
            "file": m.get("file"),
            "path": m.get("file"),
            "status": status,
        })
    return mutants


def extract_summary(report: dict) -> dict:
    # cargo-mutants 27.x nests the summary at top level (total_mutants, etc.)
    # and carries per-mutant details under "outcomes".
    if "outcomes" in report:
        return _summary_from_outcomes_v27(report)
    # cargo-mutants may nest the summary under different keys; accept several
    # shapes and normalise.
    for key in ("summary", "results", "mutation"):
        if isinstance(report.get(key), dict):
            return report[key]
    # Fallback: treat the whole report as the summary.
    return report


def get_number(report: dict, *keys: str, default: float = 0.0) -> float:
    for key in keys:
        if key in report:
            value = report[key]
            if isinstance(value, (int, float)):
                return float(value)
    return default


def get_list(report: dict, *keys: str) -> list:
    for key in keys:
        if key in report:
            value = report[key]
            if isinstance(value, list):
                return value
    return []


# ---------------------------------------------------------------------------
# Exception register
# ---------------------------------------------------------------------------


def load_exception_register(path: Path) -> list:
    if not path.exists():
        return []
    data: object = None
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        fail(f"exception register is not valid JSON: {path} ({exc})", 1)
    assert isinstance(data, list), "unreachable: fail() exits on non-list"
    if not isinstance(data, list):
        fail(f"exception register root must be a JSON array", 1)
    return data


def validate_exception(entry: dict, index: int) -> list[str]:
    errors: list[str] = []
    if not isinstance(entry, dict):
        errors.append(f"exception[{index}] must be an object")
        return errors
    for field in ("owner", "justification", "expiry"):
        if not entry.get(field):
            errors.append(f"exception[{index}] missing required field: {field}")
    # expiry must be a future date
    expiry = entry.get("expiry")
    if expiry:
        try:
            exp = datetime.fromisoformat(expiry.replace("Z", "+00:00"))
            if exp.tzinfo is None:
                exp = exp.replace(tzinfo=timezone.utc)
            if exp <= datetime.now(timezone.utc):
                errors.append(f"exception[{index}] expiry must be in the future: {expiry}")
        except ValueError:
            errors.append(f"exception[{index}] invalid expiry date: {expiry}")
    return errors


def exception_is_valid(entry: object) -> bool:
    if not isinstance(entry, dict):
        return False
    for field in ("owner", "justification", "expiry"):
        if not entry.get(field):
            return False
    expiry = entry.get("expiry")
    if not expiry:
        return False
    try:
        exp = datetime.fromisoformat(expiry.replace("Z", "+00:00"))
        if exp.tzinfo is None:
            exp = exp.replace(tzinfo=timezone.utc)
        return exp > datetime.now(timezone.utc)
    except ValueError:
        return False


# ---------------------------------------------------------------------------
# Gate evaluation
# ---------------------------------------------------------------------------


def is_critical_mutant(mutant: dict) -> bool:
    # A mutant is critical if it touches trust/evidence/capability/security code.
    location = ""
    for key in ("file", "path", "location", "function"):
        if isinstance(mutant.get(key), str):
            location = mutant[key]
            break
    location_lower = location.lower()
    return any(kw in location_lower for kw in CRITICAL_MUTANT_KEYWORDS)


def evaluate_gate(
    report: dict,
    exceptions: list[dict],
    min_score: float,
) -> list[str]:
    errors: list[str] = []

    summary = extract_summary(report)

    total = int(get_number(summary, "total", "total_mutants", "mutants_total", default=0))
    killed = int(get_number(summary, "killed", "killed_mutants", "mutants_killed", default=0))
    surviving = int(get_number(summary, "surviving", "surviving_mutants", "mutants_surviving", default=0))

    if total == 0:
        errors.append("mutation report reports zero mutants — nothing was measured")
        return errors

    score = (killed / total) * 100.0 if total > 0 else 0.0

    if score < min_score:
        errors.append(
            f"mutation score {score:.1f}% below minimum {min_score:.1f}% "
            f"({killed}/{total} mutants killed)"
        )

    # Examine surviving mutants for critical ones and missing exceptions.
    mutants = get_list(summary, "mutants", "results", "details")
    if not mutants and "outcomes" in report:
        mutants = _mutants_from_outcomes_v27(report)
    exception_mutant_ids = {
        e.get("mutant_id") or e.get("id") or e.get("mutation_id")
        for e in exceptions
        if isinstance(e, dict) and exception_is_valid(e)
    }

    critical_unexcepted = 0
    unexcepted_survivors = 0
    for m in mutants:
        if not isinstance(m, dict):
            continue
        # A mutant is "surviving" if its status is "surviving" only.
        # "killed" means the test suite caught it; "unviable" means it
        # couldn't be tested (neither killed nor surviving).
        status = str(m.get("status", "")).lower()
        if status in ("killed", "unviable"):
            continue
        mutant_id = m.get("id") or m.get("mutant_id") or m.get("mutation_id")
        has_exception = bool(mutant_id) and mutant_id in exception_mutant_ids
        if is_critical_mutant(m):
            if not has_exception:
                critical_unexcepted += 1
                errors.append(
                    f"critical mutant survived without exception: {mutant_id} "
                    f"in {m.get('file') or m.get('path') or 'unknown'}"
                )
        if mutant_id and not has_exception:
            unexcepted_survivors += 1
            errors.append(
                f"surviving mutant without exception: {mutant_id} "
                f"in {m.get('file') or m.get('path') or 'unknown'}"
            )

    if critical_unexcepted > 0:
        errors.append(
            f"{critical_unexcepted} critical mutant(s) survived without exception — gate fail-closed"
        )
    if unexcepted_survivors > 0:
        errors.append(
            f"{unexcepted_survivors} surviving mutant(s) lack exception register entries"
        )

    return errors


# ---------------------------------------------------------------------------
# Entry point
# ---------------------------------------------------------------------------


def main() -> None:
    parser = argparse.ArgumentParser(description="ABE mutation testing quality gate")
    parser.add_argument(
        "--report",
        type=Path,
        default=Path("target/cargo-mutants/results.json"),
        help="Path to cargo-mutants JSON report",
    )
    parser.add_argument(
        "--exceptions",
        type=Path,
        default=Path(EXCEPTION_REGISTER_DEFAULT),
        help="Path to mutation exception register JSON",
    )
    parser.add_argument(
        "--min-score",
        type=float,
        default=DEFAULT_MIN_SCORE,
        help=f"Minimum mutation score percent (default {DEFAULT_MIN_SCORE})",
    )
    args = parser.parse_args()

    report = load_report(args.report)
    exceptions = load_exception_register(args.exceptions)

    # Validate exception register entries.
    for i, entry in enumerate(exceptions):
        for err in validate_exception(entry, i):
            print(f"EXCEPTION REGISTER WARN: {err}", file=sys.stderr)

    errors = evaluate_gate(report, exceptions, args.min_score)

    if errors:
        for err in errors:
            print(err, file=sys.stderr)
        sys.exit(1)

    summary = extract_summary(report)
    total = int(get_number(summary, "total", "total_mutants", "mutants_total", default=0))
    killed = int(get_number(summary, "killed", "killed_mutants", "mutants_killed", default=0))
    score = (killed / total * 100.0) if total > 0 else 0.0
    print(f"MUTATION GATE PASS: score {score:.1f}% ({killed}/{total} killed), min {args.min_score:.1f}%")
    sys.exit(0)


if __name__ == "__main__":
    main()
