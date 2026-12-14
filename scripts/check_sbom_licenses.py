#!/usr/bin/env python3
"""SBOM license gate (Issue #53, ABE-AUD-003 AUD3-F10).

Fail-closed license validation of CycloneDX SBOMs.

Rules:
1. The gate requires at least one SBOM input. A missing SBOM is a FAILURE, not a skip:
   "no input" must never be reported as a successful check.
2. Every component must carry a license expression, and that expression must be on the
   allowlist. A missing or unknown expression fails by default.
3. A component may be waived only by an exception register entry that states scope,
   reason, owner and a future expiry. An expired or incomplete exception does not
   waive anything.
4. The SBOM set must be bound to the commit under test: the binding file must carry
   exactly the expected commit, so a stale SBOM from another build cannot be used.

Usage:
    check_sbom_licenses.py --sbom-dir DIR [--allowlist FILE] [--exceptions FILE]
                            [--expected-commit SHA] [--commit-file FILE]
"""

from __future__ import annotations

import argparse
import json
import sys
from datetime import datetime, timezone
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
DEFAULT_ALLOWLIST = "config/sbom-license-allowlist.json"
DEFAULT_EXCEPTIONS = "config/sbom-license-exceptions.json"


def fail(message: str) -> None:
    print(f"SBOM LICENSE GATE FAIL: {message}", file=sys.stderr)
    raise SystemExit(1)


def load_allowlist(path: Path) -> list[str]:
    if not path.exists():
        fail(f"license allowlist not found: {path}")
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        fail(f"license allowlist is not valid JSON: {path} ({exc})")
    if not isinstance(data, dict) or not isinstance(data.get("allowed"), list):
        fail(f"license allowlist must be an object with an \"allowed\" array: {path}")
    allowed = [str(x) for x in data["allowed"]]
    if not allowed:
        fail(f"license allowlist is empty: {path}")
    return allowed


def load_exceptions(path: Path) -> list[dict]:
    if not path.exists():
        fail(f"SBOM license exception register not found: {path}")
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        fail(f"SBOM license exception register is not valid JSON: {path} ({exc})")
    if not isinstance(data, list):
        fail(f"SBOM license exception register must be a JSON array: {path}")
    return data


def validate_exception(entry: object, index: int) -> list[str]:
    """An exception must state scope, reason, owner and a future expiry."""
    errors: list[str] = []
    if not isinstance(entry, dict):
        return [f"exception[{index}] must be an object"]
    for field in ("scope", "reason", "owner", "expiry"):
        if not entry.get(field):
            errors.append(f"exception[{index}] missing required field: {field}")
    expiry = entry.get("expiry")
    if expiry:
        try:
            exp = datetime.fromisoformat(str(expiry).replace("Z", "+00:00"))
            if exp.tzinfo is None:
                exp = exp.replace(tzinfo=timezone.utc)
            if exp <= datetime.now(timezone.utc):
                errors.append(f"exception[{index}] expiry must be in the future: {expiry}")
        except ValueError:
            errors.append(f"exception[{index}] invalid expiry date: {expiry}")
    return errors


def exception_matches(entry: dict, component: str, expression: str | None) -> bool:
    """An exception applies only to the component (and expression) it names."""
    scope = str(entry.get("scope", ""))
    if scope not in (component, f"{component}:{expression}"):
        return False
    allowed_expr = entry.get("license")
    if allowed_expr is not None and str(allowed_expr) != str(expression):
        return False
    return True


def collect_sboms(sbom_dir: Path) -> list[Path]:
    if not sbom_dir.exists():
        fail(f"SBOM directory does not exist: {sbom_dir}")
    files = sorted(sbom_dir.rglob("*.cdx.json"))
    if not files:
        fail(f"no SBOM (*.cdx.json) found under {sbom_dir} — the license gate has no input")
    return files


def check_commit_binding(sbom_dir: Path, expected_commit: str | None, commit_file: Path | None) -> None:
    if expected_commit is None:
        return
    binding = commit_file if commit_file is not None else sbom_dir / ".sbom-commit"
    if not binding.exists():
        fail(f"SBOM commit binding file is missing: {binding} — the SBOM set is not bound to a commit")
    recorded = binding.read_text(encoding="utf-8").strip()
    if recorded != expected_commit:
        fail(f"SBOM commit binding mismatch: {binding} records {recorded!r}, expected {expected_commit!r}")


def license_alternatives(expression: str) -> list[str]:
    """Split an SPDX license expression into its alternative identifiers.

    "MIT OR Apache-2.0" -> ["MIT", "Apache-2.0"];  "Apache-2.0 WITH LLVM-exception"
    stays a single identifier;  "(MIT OR Apache-2.0) AND Unicode-3.0" ->
    ["MIT OR Apache-2.0", "Unicode-3.0"] with the inner group flattened.
    """
    text = expression.replace("/", " OR ").strip()
    while "(" in text and ")" in text:
        text = text.replace("(", " ").replace(")", " ")
    parts: list[str] = []
    for chunk in text.split(" AND "):
        parts.extend(p.strip() for p in chunk.split(" OR ") if p.strip())
    return parts or [expression.strip()]


def expression_is_allowed(expression: str, allowlist: list[str]) -> bool:
    """An expression is allowed only when every alternative is on the allowlist."""
    alternatives = license_alternatives(expression)
    return all(alt in allowlist for alt in alternatives)

def component_license_expression(component: dict) -> str | None:
    licenses = component.get("licenses")
    if not isinstance(licenses, list) or not licenses:
        return None
    expressions: list[str] = []
    for entry in licenses:
        if not isinstance(entry, dict):
            continue
        lic = entry.get("license")
        if isinstance(lic, dict) and lic.get("id"):
            expressions.append(str(lic["id"]))
        elif isinstance(lic, dict) and lic.get("name"):
            expressions.append(str(lic["name"]))
        elif entry.get("expression"):
            expressions.append(str(entry["expression"]))
    if not expressions:
        return None
    return expressions[0]


def main() -> None:
    parser = argparse.ArgumentParser(description="Fail-closed SBOM license gate")
    parser.add_argument("--sbom-dir", required=True, help="directory containing *.cdx.json SBOMs")
    parser.add_argument("--allowlist", default=str(REPO_ROOT / DEFAULT_ALLOWLIST))
    parser.add_argument("--exceptions", default=str(REPO_ROOT / DEFAULT_EXCEPTIONS))
    parser.add_argument("--expected-commit", default=None, help="commit the SBOM set must be bound to")
    parser.add_argument("--commit-file", default=None, help="file holding the recorded commit (default: <sbom-dir>/.sbom-commit)")
    args = parser.parse_args()

    sbom_dir = Path(args.sbom_dir)
    allowlist = load_allowlist(Path(args.allowlist))
    exceptions = load_exceptions(Path(args.exceptions))

    errors: list[str] = []
    for index, entry in enumerate(exceptions):
        errors.extend(validate_exception(entry, index))

    files = collect_sboms(sbom_dir)
    check_commit_binding(sbom_dir, args.expected_commit, Path(args.commit_file) if args.commit_file else None)

    checked = 0
    for path in files:
        try:
            doc = json.loads(path.read_text(encoding="utf-8"))
        except json.JSONDecodeError as exc:
            errors.append(f"{path}: SBOM is not valid JSON ({exc})")
            continue
        if not isinstance(doc, dict) or not isinstance(doc.get("components"), list):
            errors.append(f"{path}: not a CycloneDX SBOM (missing components array)")
            continue
        for component in doc["components"]:
            if not isinstance(component, dict):
                errors.append(f"{path}: component entry is not an object")
                continue
            name = str(component.get("name", "?"))
            expression = component_license_expression(component)
            if expression is None:
                if not any(validate_exception(e, 0) == [] and exception_matches(e, name, None) for e in exceptions if isinstance(e, dict)):
                    errors.append(f"{path}: component {name} has no license expression")
                continue
            if not expression_is_allowed(expression, allowlist):
                if not any(validate_exception(e, 0) == [] and exception_matches(e, name, expression) for e in exceptions if isinstance(e, dict)):
                    errors.append(f"{path}: component {name} license={expression} is not on the allowlist")
            checked += 1

    if errors:
        for err in errors:
            print(err, file=sys.stderr)
        fail(f"{len(errors)} license problem(s) found in {len(files)} SBOM file(s)")

    print(f"SBOM LICENSE GATE PASS: {len(files)} SBOM file(s), {checked} component(s) validated against {len(allowlist)} allowed expression(s)")
    raise SystemExit(0)


if __name__ == "__main__":
    main()
