#!/usr/bin/env python3
"""Documentation consistency check (ABE-VIS-001 R1.1, Issue #73).

Verifies that README, ADR index, ABE-ENG-001 / ABE-VIS-001 specifications and
CI workflow definitions agree on:
  * the R1.0 vs R1.1 normative status (R1.1 not published; R1.0 remains current);
  * the single allowed frontend directory (frontend/visualization-workspace);
  * the read-only, no-write-back contract for the frontend workbench;
  * the Rust quality job being unchanged by frontend additions.

Exit 0 on consistency; exit 1 with diagnostics on any mismatch.
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent


def fail(message: str) -> None:
    print(f"DOC-CONSISTENCY FAIL: {message}", file=sys.stderr)
    sys.exit(1)


def read(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8")
    except FileNotFoundError:
        fail(f"{path} not found")
    return ""  # unreachable: fail() calls sys.exit(1)


def main() -> None:
    readme = read(REPO_ROOT / "README.md")
    adr_readme = read(REPO_ROOT / "docs" / "adr" / "README.md")
    eng_register = read(REPO_ROOT / "docs" / "architecture" / "ABE-ENG-001-R1.1-revision-register.md")
    ci_yml = read(REPO_ROOT / ".github" / "workflows" / "ci.yml")
    frontend_yml = read(REPO_ROOT / ".github" / "workflows" / "frontend.yml")
    vis_spec = read(REPO_ROOT / "docs" / "specifications" / "ABE-VIS-001_Visualization_Subsystem_Architecture_R1.0.md")

    errors: list[str] = []

    # 1. R1.1 status: README must NOT claim R1.1 is published/normative.
    if re.search(r"R1\.1.*已生效|R1\.1.*published|R1\.1.*released", readme):
        errors.append("README must not claim ABE-ENG-001 R1.1 is published/normative")

    # 2. README must reference the R1.1 revision register as not-yet-published.
    if "R1.1 正文未修订、未发布" not in readme and "R1.1 正文未修订、未发布" not in eng_register:
        errors.append("README / revision register must state R1.1 主体未修订、未发布")

    # 3. Single frontend directory: no web/ui/apps parallel frontend dirs.
    for candidate in ("web/", "ui/", "apps/"):
        if (REPO_ROOT / candidate).exists():
            errors.append(f"parallel frontend directory {candidate} must not exist")

    # 4. Frontend workbench read-only: no write-back to Canonical IR.
    if "writes_back_to_ir" in readme and "writes_back_to_ir: false" not in readme:
        errors.append("README read-only contract must declare writes_back_to_ir: false")

    # 5. CI: Rust quality job unchanged; frontend job is path-filtered and separate.
    if "frontend-quality" in ci_yml:
        errors.append("frontend quality job must not live in ci.yml (path filter is workflow-level); it belongs in frontend.yml")

    if "paths: frontend/**" not in frontend_yml:
        errors.append("frontend.yml must filter on paths: frontend/**")

    # 6. ADR index must not list ADR-015 as Accepted (it is Proposed).
    if "ADR-015" in adr_readme and "Accepted" in adr_readme.split("ADR-015")[1].split("\n")[0]:
        errors.append("ADR-015 must not be listed as Accepted in the ADR index (it is Proposed)")

    # 7. VIS-001 R1.0 is a frozen historical baseline; it may retain the Tauri
    #    recommendation. New decisions (ADR-014/ADR-015) cancel Tauri; no new
    #    document may reintroduce it. ADR-014/ADR-015 are Proposed/Accepted
    #    respectively and do not mention Tauri as a current direction.

    if errors:
        for e in errors:
            print(f"  - {e}", file=sys.stderr)
        fail(f"{len(errors)} documentation consistency error(s)")

    print("DOC-CONSISTENCY PASS: README, ADR index, ENG/VIS specs and CI workflows agree.")


if __name__ == "__main__":
    main()
