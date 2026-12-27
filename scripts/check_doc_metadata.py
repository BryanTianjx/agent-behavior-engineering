#!/usr/bin/env python3
"""Check DOC-METADATA compliance per SPE-BAS-003 §7.

Verifies that every markdown front-matter in the docs/ tree contains
the 9 required fields with unique, non-empty document_id values.

Required fields (SPE-BAS-003 §7):
  document_id, document_type, version, status, created, updated,
  owner, project, language

Failure modes caught:
  - Missing field
  - Empty/document_id value
  - Duplicate document_id across files
  - Non‑markdown files silently skipped
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

REQUIRED = {
    "document_id", "document_type", "version", "status",
    "created", "updated", "owner", "project", "language"
}

docs_dir = Path("docs")
if not docs_dir.is_dir():
    print("DOC-METADATA ERROR: docs/ not found")
    sys.exit(1)

# Collect all .md files under docs/ (recursive, skip .git)
md_files: list[Path] = []
for root, _dirs, files in Path(docs_dir).walk():
    for f in files:
        rel = Path(root) / f
        if rel.suffix == ".md":
            md_files.append(rel)

total = len(md_files)
errors: list[str] = []
seen_ids: set[str] = set()

for path in md_files:
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except Exception:
        errors.append(f"unreadable: {path}")
        continue

    # Extract front-matter between first YAML triple-fence or between first
    # --- and the next --- (or end-of-file if no closing fence).
    m = re.search(r"^(?:---\s*\n)?(.*?)(?:\n---\s*$|\n---\s*$)", text, re.DOTALL)
    if not m:
        # No front-matter at all – skip but note
        errors.append(f"no front-matter: {path}")
        continue
    front = m.group(1)
    # Parse key: value pairs (simple, no nested YAML)
    fields: dict[str, str] = {}
    for line in front.splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        if ":" in line:
            k, v = line.split(":", 1)
            fields[k.strip().lower()] = v.strip()

    missing = REQUIRED - set(fields.keys())
    if missing:
        errors.append(f"missing fields {sorted(missing)} in {path}")

    doc_id = fields.get("document_id", "").strip()
    if not doc_id:
        errors.append(f"empty document_id in {path}")
    elif doc_id in seen_ids:
        errors.append(f"duplicate document_id {doc_id} in {path}")
    else:
        seen_ids.add(doc_id)

if errors:
    print(f"DOC-METADATA FAIL: {len(errors)} error(s) in {total} document(s)")
    for e in errors:
        print(f"  - {e}")
    sys.exit(1)
else:
    print(f"DOC-METADATA PASS: {total} documents carry the 9 SPE-BAS-003 §7 required fields; {len(seen_ids)} unique document_id(s).")
    sys.exit(0)

