#!/usr/bin/env python3
"""Frontend dependency audit exception checker (ABE-AUD-005 R1.0, Issue #80).

Reads an `npm audit --json` report and an exception register JSON.
Fails (exit 1) if any vulnerability is not covered by a valid exception.
"""
from __future__ import annotations

import json
import re
import sys
from datetime import datetime, timezone
from pathlib import Path


def fail(message: str) -> None:
    print(f"FRONTEND AUDIT GATE FAIL: {message}", file=sys.stderr)
    sys.exit(1)


def load_json(path: Path) -> object:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        fail(f"{path} is not valid JSON: {exc}")
    except FileNotFoundError:
        fail(f"{path} not found")


def exception_is_valid(entry: object, now: datetime) -> bool:
    if not isinstance(entry, dict):
        return False
    for field in ("advisory_id", "dependency", "owner", "rationale", "scope", "expiry"):
        if not entry.get(field):
            return False
    aliases = entry.get("package_aliases", [])
    if not isinstance(aliases, list) or any(not isinstance(alias, str) or not alias.strip() for alias in aliases):
        return False
    try:
        exp = datetime.fromisoformat(entry["expiry"].replace("Z", "+00:00"))
        if exp.tzinfo is None:
            exp = exp.replace(tzinfo=timezone.utc)
        return exp > now
    except ValueError:
        return False


def main() -> None:
    if len(sys.argv) != 3:
        fail("usage: check_frontend_audit_exceptions.py <audit-report.json> <exceptions.json>")
    report_path = Path(sys.argv[1])
    exceptions_path = Path(sys.argv[2])

    report = load_json(report_path)
    if not isinstance(report, dict):
        fail("audit report root must be a JSON object")
    if isinstance(report.get("error"), dict):
        error = report["error"]
        fail(f"npm audit returned an error report: {error.get('code', 'unknown')}: "
             f"{error.get('summary', error.get('message', 'no details'))}")
    if not isinstance(report.get("metadata"), dict):
        fail("audit report is missing metadata; refusing to treat an incomplete report as clean")
    if "vulnerabilities" not in report:
        fail("audit report is missing the vulnerabilities object")

    vulnerabilities = report.get("vulnerabilities", {})
    if not isinstance(vulnerabilities, dict):
        fail("audit report 'vulnerabilities' must be an object")

    exceptions_raw = load_json(exceptions_path)
    if not isinstance(exceptions_raw, dict):
        fail("exception register root must be a JSON object")
    exceptions = exceptions_raw.get("exceptions", [])
    if not isinstance(exceptions, list):
        fail("exception register 'exceptions' must be an array")

    now = datetime.now(timezone.utc)
    valid_exceptions = {
        str(e.get("advisory_id", "")).upper(): e
        for e in exceptions
        if isinstance(e, dict) and exception_is_valid(e, now)
    }

    uncovered: list[str] = []
    for pkg_name, vuln in vulnerabilities.items():
        if not isinstance(vuln, dict):
            uncovered.append(f"{pkg_name} (malformed entry)")
            continue

        # npm audit can aggregate a transitive advisory under a parent package.
        # Check every GHSA and require an explicit package alias when npm omits
        # the vulnerable package name from the advisory object.
        advisory_details: dict[str, tuple[str, str]] = {}
        for via in vuln.get("via", []):
            if not isinstance(via, dict):
                continue
            url = via.get("url", "")
            if isinstance(url, str):
                match = re.search(r"GHSA-[0-9a-z]{4}-[0-9a-z]{4}-[0-9a-z]{4}", url, re.IGNORECASE)
                if match:
                    affected_dependency = str(via.get("dependency") or via.get("name") or "")
                    advisory_details[match.group(0).upper()] = (
                        str(via.get("title") or "no title"),
                        affected_dependency,
                    )

        if not advisory_details:
            advisory_details[pkg_name] = ("no GHSA advisory URL in npm audit report", pkg_name)

        severity = vuln.get("severity", "unknown")
        dep = vuln.get("dependency", pkg_name)
        for advisory_id, (title, affected_dependency) in sorted(advisory_details.items()):
            exception = valid_exceptions.get(advisory_id)
            allowed_packages = set(exception.get("package_aliases", [])) if exception else set()
            if exception and (
                exception.get("dependency") == pkg_name
                or exception.get("dependency") == affected_dependency
                or pkg_name in allowed_packages
                or affected_dependency in allowed_packages
            ):
                continue
            if exception:
                uncovered.append(
                    f"{advisory_id} ({dep}, {severity}): exception dependency "
                    f"{exception.get('dependency')} does not match package {pkg_name}, "
                    f"advisory dependency {affected_dependency or '(not supplied)'}, "
                    f"or explicit package_aliases {sorted(allowed_packages)}: {title}"
                )
            else:
                uncovered.append(f"{advisory_id} ({dep}, {severity}): {title}")

    if uncovered:
        print("Uncovered frontend vulnerabilities (add to config/frontend-audit-exceptions.json or fix):", file=sys.stderr)
        for u in uncovered:
            print(f"  - {u}", file=sys.stderr)
        fail(f"{len(uncovered)} frontend vulnerability(ies) not covered by a valid exception)")

    print(f"FRONTEND AUDIT GATE PASS: {len(vulnerabilities)} vulnerability(ies), all covered by valid exceptions.")


if __name__ == "__main__":
    main()
