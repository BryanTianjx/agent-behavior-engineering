#!/usr/bin/env python3
"""Frontend dependency audit exception checker (ABE-AUD-005 R1.0, Issue #80).

Reads an `npm audit --json` report and an exception register JSON.
Fails (exit 1) if any vulnerability is not covered by a valid exception.
"""
from __future__ import annotations

import json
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
        e.get("advisory_id"): e
        for e in exceptions
        if isinstance(e, dict) and exception_is_valid(e, now)
    }

    uncovered: list[str] = []
    for pkg_name, vuln in vulnerabilities.items():
        if not isinstance(vuln, dict):
            uncovered.append(f"{pkg_name} (malformed entry)")
            continue
        # Extract advisory ID from via[].url (https://github.com/advisories/GHSA-...).
        advisory_id = ""
        for via in vuln.get("via", []):
            if not isinstance(via, dict):
                continue
            url = via.get("url", "")
            if isinstance(url, str) and "GHSA-" in url:
                advisory_id = "GHSA-" + url.split("GHSA-")[-1].split("/")[0].split("?")[0]
                break
        if not advisory_id:
            advisory_id = pkg_name  # fallback: use package name as the key
        if advisory_id in valid_exceptions:
            continue
        dep = vuln.get("dependency", pkg_name)
        title = ""
        for via in vuln.get("via", []):
            if isinstance(via, dict) and via.get("title"):
                title = via["title"]
                break
        if not title:
            title = "no title"
        severity = vuln.get("severity", "unknown")
        uncovered.append(f"{advisory_id} ({dep}, {severity}): {title}")

    if uncovered:
        print("Uncovered frontend vulnerabilities (add to config/frontend-audit-exceptions.json or fix):", file=sys.stderr)
        for u in uncovered:
            print(f"  - {u}", file=sys.stderr)
        fail(f"{len(uncovered)} frontend vulnerability(ies) not covered by a valid exception")

    print(f"FRONTEND AUDIT GATE PASS: {len(vulnerabilities)} vulnerability(ies), all covered by valid exceptions.")


if __name__ == "__main__":
    main()
