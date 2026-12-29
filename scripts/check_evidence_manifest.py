#!/usr/bin/env python3
"""Evidence manifest digest gate (audit ABE-N09 / ABE-AUD-007 §5.2).

An evidence manifest is a machine-readable promise: "these artifacts exist in
this repository, with these digests".  Until now ABE shipped manifests whose
digest fields were still placeholders, so a consumer that trusted the manifest
could not verify a single artifact from it (the prose reports listed real
digests, the machine-readable manifests did not).

This gate turns that promise into an enforced invariant and fails closed:

  * a digest field that still holds a placeholder (PLACEHOLDER_*, TBD, PENDING,
    UNKNOWN, "-", ...) is rejected;
  * an artifact registry entry (a member of a "products" or "artifacts" list)
    without a digest is rejected;
  * a referenced path that does not exist in the repository is rejected;
  * a digest that does not match the bytes of the referenced file is rejected;
  * a digest that matches the working tree but not the **committed blob**
    (git index) is rejected, so a manifest can never describe a file that
    differs from what the repository actually carries.

Digest scope is explicit: every digest in a manifest is the SHA-256 of the
*committed blob content* (the file bytes with LF line endings).  The gate
recomputes it from both the working tree and the git index and requires all
three to agree.

Exit 0: every manifest is consistent.
Exit 1: at least one inconsistency; every problem is printed on stderr.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent

# Manifest roots that carry machine-readable evidence registries.
DEFAULT_MANIFEST_ROOTS = (
    "docs/assurance/remediation/evidence",
    "evidence",
)

# Digest-bearing field names used across the evidence manifests.
DIGEST_KEYS = ("sha256", "output_sha256", "review_report_sha256")

# Fields that point at a file inside the repository.
PATH_KEYS = ("path", "output_path", "review_report")

# List names whose members are artifact registries: each member must carry a
# digest, otherwise the manifest cannot be used to verify the artifact.
REGISTRY_LISTS = ("products", "artifacts")

PLACEHOLDER_PATTERN = re.compile(
    r"^(placeholder|tbd|todo|pending|unknown|n/?a|none|-|—|待补|待定|占位)",
    re.IGNORECASE,
)

HEX64_PATTERN = re.compile(r"^[0-9a-f]{64}$")

# Trail of a member of an artifact registry list, e.g. "$.products[0]".
REGISTRY_TRAIL_PATTERN = re.compile(
    r"\$\.(?:" + "|".join(REGISTRY_LISTS) + r")\[\d+\]$"
)


class Finding:
    """One manifest inconsistency."""

    def __init__(self, manifest: Path, where: str, message: str) -> None:
        self.manifest = manifest
        self.where = where
        self.message = message

    def __str__(self) -> str:
        return f"{self.manifest}: {self.where}: {self.message}"


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def git_blob(repo_root: Path, rel_path: str) -> bytes | None:
    """Return the staged blob bytes for `rel_path`, or None when unavailable."""
    try:
        proc = subprocess.run(
            ["git", "show", f":{rel_path}"],
            cwd=repo_root,
            capture_output=True,
            timeout=60,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    if proc.returncode != 0:
        return None
    return proc.stdout


def strip_anchor(raw: str) -> str:
    """Drop a markdown anchor suffix from a manifest path reference."""
    return raw.split("#", 1)[0].strip()


def resolve_path(repo_root: Path, manifest: Path, raw: str) -> Path | None:
    """Resolve a manifest path reference to a file inside the repository."""
    rel = strip_anchor(raw)
    if not rel:
        return None
    candidates = (
        (manifest.parent / rel),
        (repo_root / rel),
    )
    for candidate in candidates:
        try:
            resolved = candidate.resolve()
            resolved.relative_to(repo_root.resolve())
        except (OSError, ValueError):
            continue
        if resolved.is_file():
            return resolved
    return None


def digest_of(node: dict) -> tuple[str | None, str | None]:
    """Return the (key, value) of the digest field carried by `node`."""
    for key in DIGEST_KEYS:
        value = node.get(key)
        if isinstance(value, str) and value.strip():
            return key, value.strip()
    return None, None


def path_of(node: dict) -> tuple[str | None, str]:
    for key in PATH_KEYS:
        value = node.get(key)
        if isinstance(value, str) and value.strip():
            return key, value.strip()
    return None, ""


def walk(node, trail: str):
    """Yield (trail, dict_node) for every dict in the manifest tree."""
    if isinstance(node, dict):
        yield trail, node
        for key, value in node.items():
            yield from walk(value, f"{trail}.{key}")
    elif isinstance(node, list):
        for index, value in enumerate(node):
            yield from walk(value, f"{trail}[{index}]")


def check_manifest(repo_root: Path, manifest: Path) -> list[Finding]:
    findings: list[Finding] = []
    try:
        raw = manifest.read_text(encoding="utf-8")
    except OSError as exc:
        return [Finding(manifest, "manifest", f"cannot read manifest: {exc}")]
    try:
        document = json.loads(raw)
    except json.JSONDecodeError as exc:
        return [Finding(manifest, "manifest", f"is not valid JSON: {exc}")]

    for trail, node in walk(document, "$"):
        digest_key, digest_value = digest_of(node)
        path_key, path_value = path_of(node)

        if digest_key is not None:
            if PLACEHOLDER_PATTERN.match(digest_value):
                findings.append(
                    Finding(
                        manifest,
                        trail,
                        f"{digest_key} is still a placeholder ({digest_value!r}); "
                        "a committed digest is required",
                    )
                )
                continue
            if not HEX64_PATTERN.match(digest_value):
                findings.append(
                    Finding(
                        manifest,
                        trail,
                        f"{digest_key} is not a 64-hex lowercase SHA-256: {digest_value!r}",
                    )
                )
                continue

        if path_key is None:
            # A digest without a path describes an external capture (for
            # example a command's stdout) and cannot be re-verified here.
            continue

        resolved = resolve_path(repo_root, manifest, path_value)
        if resolved is None:
            findings.append(
                Finding(
                    manifest,
                    trail,
                    f"{path_key} {path_value!r} does not resolve to a file in the repository",
                )
            )
            continue

        rel_path = resolved.relative_to(repo_root.resolve()).as_posix()

        if digest_key is None:
            if REGISTRY_TRAIL_PATTERN.search(trail):
                findings.append(
                    Finding(
                        manifest,
                        trail,
                        f"artifact registry entry has no digest field "
                        f"(expected one of {', '.join(DIGEST_KEYS)})",
                    )
                )
            continue

        actual_worktree = sha256_file(resolved)
        if actual_worktree != digest_value:
            findings.append(
                Finding(
                    manifest,
                    trail,
                    f"{digest_key} does not match the file content of {rel_path}: "
                    f"declared {digest_value}, actual {actual_worktree}",
                )
            )
            continue

        blob = git_blob(repo_root, rel_path)
        if blob is None:
            findings.append(
                Finding(
                    manifest,
                    trail,
                    f"{rel_path} has no committed blob (not staged in git); "
                    "the manifest cannot describe uncommitted content",
                )
            )
            continue
        actual_blob = sha256_bytes(blob)
        if actual_blob != digest_value:
            findings.append(
                Finding(
                    manifest,
                    trail,
                    f"{digest_key} does not match the committed blob of {rel_path}: "
                    f"declared {digest_value}, committed {actual_blob}",
                )
            )
    return findings


def discover(repo_root: Path, roots: tuple[str, ...]) -> list[Path]:
    manifests: list[Path] = []
    for root in roots:
        base = repo_root / root
        if not base.is_dir():
            continue
        manifests.extend(sorted(base.rglob("manifest.json")))
    return manifests


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--repo-root",
        default=str(REPO_ROOT),
        help="repository root (defaults to the repository containing this script)",
    )
    parser.add_argument(
        "--manifest",
        action="append",
        default=None,
        help="check only this manifest (repeatable)",
    )
    args = parser.parse_args()

    repo_root = Path(args.repo_root).resolve()
    if not repo_root.is_dir():
        print(f"EVIDENCE-MANIFEST FAIL: repo root {repo_root} does not exist", file=sys.stderr)
        return 1

    if args.manifest:
        manifests = [Path(m).resolve() for m in args.manifest]
    else:
        manifests = discover(repo_root, DEFAULT_MANIFEST_ROOTS)

    if not manifests:
        print("EVIDENCE-MANIFEST FAIL: no evidence manifest found", file=sys.stderr)
        return 1

    findings: list[Finding] = []
    for manifest in manifests:
        findings.extend(check_manifest(repo_root, manifest))

    if findings:
        for finding in findings:
            print(f"EVIDENCE-MANIFEST FAIL: {finding}", file=sys.stderr)
        print(
            f"EVIDENCE-MANIFEST FAIL: {len(findings)} inconsistency/inconsistencies "
            f"across {len(manifests)} manifest(s)",
            file=sys.stderr,
        )
        return 1

    print(f"EVIDENCE-MANIFEST PASS: {len(manifests)} manifest(s) verified")
    for manifest in manifests:
        print(f"  {manifest.relative_to(repo_root).as_posix()}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
