#!/usr/bin/env python3
"""SBOM license gate (Issue #53, ABE-AUD-003 AUD3-F10).

Fail-closed license validation of CycloneDX 1.5 SBOMs.

Rules:
1. The gate requires at least one SBOM input. A missing SBOM is a FAILURE, not a skip:
   "no input" must never be reported as a successful check.
2. Every component must carry a license choice, and every choice must be on the
   allowlist. A missing or unknown choice fails by default.
3. A component may be waived only by an exception register entry that states scope,
   reason, owner and a future expiry. An expired or incomplete exception does not
   waive anything.
4. The SBOM set must be bound to the commit under test: the binding file must carry
   exactly the expected commit, so a stale SBOM from another build cannot be used.
5. An SBOM whose `components` array is **empty** is a FAILURE. An empty component list
   satisfies every per-component rule vacuously, so it is not evidence of a license-clean
   build; it must never be reported as a successful license check.

CycloneDX 1.5 license schema (confirmed against
https://cyclonedx.org/schema/bom-1.5.schema.json, `definitions.licenseChoice`):
a component's `licenses` property is a `licenseChoice` **array** with exactly one
of two shapes:
  * multiple-license form: an array of objects, each having a `license` object
    (the object itself requires `id` or `name`); or
  * SPDX expression form: a one-element array whose single object has an
    `expression` string (no other entries are allowed).
Mixing the two forms, using zero/multiple expression entries, or an entry with
neither/both keys is a schema violation and fails the gate. Every entry is
parsed and validated; no entry is discarded or silently treated as the first.

Deterministic, order-independent policy:
  * Each license choice is evaluated independently. A component passes only when
    **every** choice is allowed or waived by an exact-scope exception. A
    multi-license list is therefore not "any one is fine": the SBOM must not
    contain a disallowed choice, because the gate cannot know which license the
    producer intended and must fail closed.
  * For an SPDX expression, every leaf license (including `WITH` exception
    combinations such as `Apache-2.0 WITH LLVM-exception`) must be allowed.
    AND/OR precedence and parentheses are parsed correctly; an expression is
    not split naively.
  * Choices are evaluated in a canonical sorted order, so passing/failing and
    the reported problem list do not depend on the array order in the SBOM.
  * An exception matches exactly: scope must be `<component>` or
    `<component>:<choice>`, and an optional `license` field must equal the
    choice. A component-scope exception without a `license` field is a waiver
    for a single choice (or for a missing license); for a component with
    **multiple** choices it is not a blanket waiver — each choice must be named
    with `<component>:<choice>` or a matching `license` field. This keeps an
    exception from silently clearing every entry in a multi-choice SBOM.

Usage:
    check_sbom_licenses.py --sbom-dir DIR [--allowlist FILE] [--exceptions FILE]
                            [--expected-commit SHA] [--commit-file FILE]
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from dataclasses import dataclass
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


def exception_matches(entry: dict, component: str, choice: str | None) -> bool:
    """An exception applies only to the component (and choice) it names."""
    scope = str(entry.get("scope", ""))
    if scope not in (component, f"{component}:{choice}"):
        return False
    allowed_expr = entry.get("license")
    if allowed_expr is not None and str(allowed_expr) != str(choice):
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


# ---------------------------------------------------------------------------
# CycloneDX 1.5 licenseChoice parsing and SPDX expression evaluation
# ---------------------------------------------------------------------------


class LicenseFormatError(Exception):
    """The component's license metadata is not a valid CycloneDX 1.5 licenseChoice."""


class SpdxExpressionError(ValueError):
    """The SPDX expression is syntactically invalid."""


@dataclass(frozen=True)
class LicenseChoice:
    """One license choice from a component's `licenses` licenseChoice array."""

    kind: str  # "expression" or "license"
    value: str


def _license_identifier(license_obj: object, index: int) -> str:
    if not isinstance(license_obj, dict):
        raise LicenseFormatError(f"license entry {index}: `license` must be an object")
    if license_obj.get("id") is not None:
        return str(license_obj["id"])
    if license_obj.get("name") is not None:
        return str(license_obj["name"])
    raise LicenseFormatError(
        f"license entry {index}: license object must declare an `id` or a `name`"
    )


def parse_license_choices(component: dict) -> list[LicenseChoice] | None:
    """Parse a component's CycloneDX 1.5 `licenses` licenseChoice array.

    Returns `None` when the `licenses` property is absent (a missing license,
    which an exact-scope exception may waive). Raises `LicenseFormatError` when
    the property is present but is not a valid licenseChoice (wrong type, empty
    array, mixed/multiple expression entries, or an entry with neither/both of
    `license` and `expression`).
    """
    if "licenses" not in component:
        return None
    licenses = component["licenses"]
    if not isinstance(licenses, list) or not licenses:
        raise LicenseFormatError(
            "`licenses` must be a non-empty array (CycloneDX 1.5 licenseChoice)"
        )

    choices: list[LicenseChoice] = []
    expression_count = 0
    for index, item in enumerate(licenses):
        if not isinstance(item, dict):
            raise LicenseFormatError(f"license entry {index} must be an object")
        has_expression = item.get("expression") is not None
        has_license = item.get("license") is not None
        if has_expression and has_license:
            raise LicenseFormatError(
                f"license entry {index} must not contain both `expression` and `license`"
            )
        if has_expression:
            expression_count += 1
            expression = item["expression"]
            if not isinstance(expression, str) or not expression.strip():
                raise LicenseFormatError(
                    f"license entry {index}: `expression` must be a non-empty string"
                )
            choices.append(LicenseChoice("expression", expression.strip()))
        elif has_license:
            choices.append(
                LicenseChoice("license", _license_identifier(item["license"], index))
            )
        else:
            raise LicenseFormatError(
                f"license entry {index} must contain exactly one of `license` or `expression`"
            )

    if expression_count > 1:
        raise LicenseFormatError(
            "an SPDX license expression form may contain exactly one entry"
        )
    if expression_count == 1 and len(choices) != 1:
        raise LicenseFormatError(
            "mixed license and SPDX-expression entries are not a valid CycloneDX 1.5 licenseChoice"
        )
    return choices


# ---------------------------------------------------------------------------
# Minimal SPDX expression parser (AND/OR precedence, parentheses, WITH)
# ---------------------------------------------------------------------------


def _tokenize_spdx(expression: str) -> list[str]:
    tokens: list[str] = []
    index = 0
    length = len(expression)
    while index < length:
        char = expression[index]
        if char.isspace():
            index += 1
            continue
        if char in "()":
            tokens.append(char)
            index += 1
            continue
        end = index
        while end < length and not expression[end].isspace() and expression[end] not in "()":
            end += 1
        tokens.append(expression[index:end])
        index = end
    return tokens


class _SpdxParser:
    def __init__(self, tokens: list[str]) -> None:
        self.tokens = tokens
        self.pos = 0

    def peek(self) -> str | None:
        if self.pos >= len(self.tokens):
            return None
        return self.tokens[self.pos]

    def take(self) -> str:
        token = self.peek()
        if token is None:
            raise SpdxExpressionError("unexpected end of expression")
        self.pos += 1
        return token

    def parse(self) -> list[str]:
        leaves = self.parse_or()
        if self.pos != len(self.tokens):
            raise SpdxExpressionError(f"unexpected token {self.tokens[self.pos]!r}")
        return leaves

    def parse_or(self) -> list[str]:
        leaves = self.parse_and()
        while self.peek() == "OR":
            self.take()
            leaves.extend(self.parse_and())
        return leaves

    def parse_and(self) -> list[str]:
        leaves = self.parse_with()
        while self.peek() == "AND":
            self.take()
            leaves.extend(self.parse_with())
        return leaves

    def parse_with(self) -> list[str]:
        leaves = self.parse_primary()
        if self.peek() == "WITH":
            self.take()
            exception = self.parse_primary()
            if len(exception) != 1:
                raise SpdxExpressionError("WITH exception must be a single license exception id")
            if len(leaves) != 1:
                raise SpdxExpressionError("WITH may only modify a single license")
            leaves = [f"{leaves[0]} WITH {exception[0]}"]
        return leaves

    def parse_primary(self) -> list[str]:
        token = self.peek()
        if token is None:
            raise SpdxExpressionError("unexpected end of expression")
        if token == "(":
            self.take()
            leaves = self.parse_or()
            if self.peek() != ")":
                raise SpdxExpressionError("unbalanced parenthesis: missing `)`")
            self.take()
            return leaves
        if token in (")", "AND", "OR", "WITH"):
            raise SpdxExpressionError(f"unexpected token {token!r}")
        self.take()
        return [token]


def spdx_license_leaves(expression: str) -> list[str]:
    """Return the leaf license identifiers of an SPDX expression.

    Handles AND/OR precedence, parentheses and `WITH` exceptions. Raises
    `SpdxExpressionError` on syntactically invalid input instead of guessing.
    """
    tokens = _tokenize_spdx(expression)
    if not tokens:
        raise SpdxExpressionError("empty expression")
    return _SpdxParser(tokens).parse()


def evaluate_expression(
    expression: str, allowlist: list[str]
) -> tuple[bool, list[str]]:
    """Return (allowed, disallowed_leaves) for an SPDX expression.

    The strict gate policy requires every leaf to be on the allowlist (an
    expression is not acceptable merely because one alternative is allowed).
    """
    try:
        leaves = spdx_license_leaves(expression)
    except SpdxExpressionError as exc:
        raise LicenseFormatError(f"invalid SPDX license expression {expression!r}: {exc}") from exc
    disallowed = [leaf for leaf in leaves if leaf not in allowlist]
    return not disallowed, disallowed


def _exception_waives(
    entry: dict,
    component: str,
    choice_value: str,
    choice_count: int,
) -> bool:
    """Exact-scope exception match, with no blanket waiver for multi-choice components."""
    if choice_count > 1 and entry.get("license") is None and str(entry.get("scope", "")) == component:
        return False
    return exception_matches(entry, component, choice_value)


def evaluate_component(
    component: dict,
    allowlist: list[str],
    valid_exceptions: list[tuple[int, dict]],
    location: str,
) -> tuple[list[str], bool]:
    """Return (errors, had_license_declaration) for one component."""
    name = str(component.get("name", "?"))
    try:
        choices = parse_license_choices(component)
    except LicenseFormatError as exc:
        return [f"{location}: component {name} has an invalid license declaration: {exc}"], False

    if choices is None:
        if any(_exception_waives(entry, name, "", 0) for _, entry in valid_exceptions):
            return [], True
        return [f"{location}: component {name} has no license expression"], True

    problems: list[str] = []
    # Canonical order: pass/fail and the reported list must not depend on the
    # order of the licenses array in the SBOM.
    for choice in sorted(choices, key=lambda c: (c.kind, c.value)):
        if any(
            _exception_waives(entry, name, choice.value, len(choices))
            for _, entry in valid_exceptions
        ):
            continue
        if choice.kind == "license":
            if choice.value not in allowlist:
                problems.append(f"license id {choice.value!r}")
            continue

        try:
            allowed, disallowed_leaves = evaluate_expression(choice.value, allowlist)
        except LicenseFormatError as exc:
            problems.append(str(exc))
            continue
        if allowed:
            continue
        problems.append(
            f"license expression {choice.value!r} "
            f"(disallowed: {', '.join(disallowed_leaves)})"
        )

    if problems:
        unique = list(dict.fromkeys(problems))
        return [
            f"{location}: component {name} license choice(s) not on the allowlist: "
            + "; ".join(unique)
        ], True
    return [], True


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
    valid_exceptions: list[tuple[int, dict]] = []
    for index, entry in enumerate(exceptions):
        entry_errors = validate_exception(entry, index)
        if entry_errors:
            errors.extend(entry_errors)
        elif isinstance(entry, dict):
            valid_exceptions.append((index, entry))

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
        if not doc["components"]:
            # Fail closed: an empty component list passes every per-component rule
            # vacuously, so without this guard the gate would report a PASS for an
            # SBOM that declares nothing at all.
            errors.append(
                f"{path}: SBOM declares zero components — an empty SBOM is not evidence "
                "of a license-clean build"
            )
            continue
        for component in doc["components"]:
            if not isinstance(component, dict):
                errors.append(f"{path}: component entry is not an object")
                continue
            component_errors, has_declaration = evaluate_component(
                component, allowlist, valid_exceptions, str(path)
            )
            errors.extend(component_errors)
            if has_declaration:
                checked += 1

    if checked == 0:
        # Defence in depth: a PASS must never be printed for an SBOM set in which
        # no component was validated at all.
        errors.append(
            "no component was validated across the SBOM set — the license gate has no evidence"
        )

    if errors:
        for err in sorted(errors):
            print(err, file=sys.stderr)
        fail(f"{len(errors)} license problem(s) found in {len(files)} SBOM file(s)")

    print(f"SBOM LICENSE GATE PASS: {len(files)} SBOM file(s), {checked} component(s) validated against {len(allowlist)} allowed expression(s)")
    raise SystemExit(0)


if __name__ == "__main__":
    main()