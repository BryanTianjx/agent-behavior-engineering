#!/usr/bin/env python3
"""Assurance gap register consistency gate (ABE-ENG-001 §14, ABE-AUD-005).

The assurance gap register (`docs/architecture/assurance-gaps.md`) is the single
recheckable status ledger for every audit finding. Its own §7 maintenance rules
state invariants that were, until now, enforced only by human review. This gate
turns the machine-checkable ones into a CI-executable check.

Why this exists (measured, 2026-12-20):
  * §7 rule 6 says `已闭环` may only be used for `VERIFIED` rows. As of R1.19
    six rows in §4.1 (ABE-001/002/005/006/010/012) carried `IMPLEMENTED` +
    `已闭环` — they were never independently reviewed. The R1.17 correction
    pass enumerated AUD-002 / AUD3 / AUD4 / AUD5 / GAP-EV but skipped the
    whole §4.1 AUD-001 system.
  * R1.17 and R1.19 both reported a "全表 50 条" total. The register actually
    has 62 rows; 50 is 62 minus the 12 §4.1 rows — the same omission seen
    from the counting side.
  * §7 rule 5 requires `assurance-gaps.md` §4.6 and `evidence-policy.md` §7 to
    agree on GAP-EV-01..05. `evidence-policy.md` said "已闭环" while the
    register said `待重新验证`.
  * `scripts/check_doc_consistency.py` reads neither document, and was never
    wired into CI — which is why all of the above survived four revisions.

Rules enforced (fail-closed; a missing or unparsable input is a FAILURE, not a
skip):

  1. Every main-table row has a known status and a known 归属.
  2. Rule 6 — `已闭环` is only allowed on `VERIFIED` rows.
  3. `VERIFIED` / `已闭环` rows must carry a review anchor: a review record
     path under `docs/reviews/` or a work-item / card id.
  4. The §5 AUD-005 distribution table must match the rows it summarizes.
  5. The §4.6 GAP-EV rows and `evidence-policy.md` §7 must agree on status.
  6. Any "全表 N 条" total stated in the document must equal the real row
     count.
  7. The attribution distribution stated in the labelled current aggregate
     (「全表当前口径 … 归属分布 …」) must match the attribution column of every
     parsed row — not only the total, and not only the AUD-005 sub-table.

Usage:
    check_assurance_register.py [--register PATH] [--evidence-policy PATH]
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent

KNOWN_STATUSES = {"OPEN", "IMPLEMENTED", "TESTED", "VERIFIED", "CLOSED"}
KNOWN_ATTRIBUTIONS = {"已闭环", "待整改", "待重新验证", "外部能力阻塞", "超出本仓范围"}

# 归属 values that may only appear on a `VERIFIED` row (§7 rule 6).
CLOSED_ONLY = {"已闭环"}

# A `VERIFIED` row must point at an independent review artifact. Either the
# repo-local review record path, or a card / work-item id that carries the
# review. Accept both forms; the point is that "someone else checked this".
REVIEW_ANCHOR_PATTERNS = (
    re.compile(r"docs/reviews/"),
    re.compile(r"\bt_[0-9a-f]{8}\b"),
    re.compile(r"\bwi_[0-9a-f]{16}\b"),
    re.compile(r"复核卡"),
)


def fail(message: str) -> None:
    print(f"ASSURANCE REGISTER GATE FAIL: {message}", file=sys.stderr)
    raise SystemExit(1)


# A dated supplement paragraph is history: it records what a past revision
# counted at the time. It must not be rewritten (that would destroy the
# audit trail), so it is excluded from the live-aggregate check.
#
# The paragraphs are block-quoted (`> 2026-12-19 补充（R1.17）：…`), so the
# leading `>` markers are stripped before the date is matched.
_DATED_SUPPLEMENT = re.compile(
    r"^(?:\d{4}-\d{2}-\d{2}|R1\.\d+|20\d{2}-\d{2}-\d{2})"
)


def _is_dated_supplement(paragraph: str) -> bool:
    """True when the paragraph is a dated revision supplement (history)."""
    stripped = paragraph.strip()
    stripped = re.sub(r"^(?:>\s*)+", "", stripped)
    return bool(_DATED_SUPPLEMENT.match(stripped))


# The authoritative current aggregate is explicitly labelled so that the gate
# can tell it apart from the historical per-revision counts.
_LIVE_AGGREGATE_LABEL = re.compile(r"全表当前口径")


def _section_text(text: str, start_marker: str, end_marker: str) -> str:
    """Return the text between two section markers (exclusive)."""
    start = text.find(start_marker)
    if start == -1:
        return ""
    end = text.find(end_marker, start + len(start_marker))
    if end == -1:
        end = len(text)
    return text[start:end]


def _paragraphs(text: str) -> list[str]:
    """Split a block of text into blank-line separated paragraphs."""
    return [block for block in re.split(r"\n\s*\n", text) if block.strip()]


def split_row(line: str) -> list[str]:
    """Split a Markdown table row on unescaped pipes.

    Code cells in this register contain escaped pipes (``\\|``); a naive
    ``line.split('|')`` produces phantom columns and silently shifts the
    status / attribution columns, which would corrupt every check below.
    """
    cells: list[str] = []
    current = ""
    index = 0
    while index < len(line):
        char = line[index]
        if char == "\\" and index + 1 < len(line) and line[index + 1] == "|":
            current += "|"
            index += 2
            continue
        if char == "|":
            cells.append(current)
            current = ""
            index += 1
            continue
        current += char
        index += 1
    cells.append(current)
    return [cell.strip() for cell in cells]


class Row:
    __slots__ = ("line_no", "section", "item", "status", "attribution", "anchor")

    def __init__(self, line_no, section, item, status, attribution, anchor):
        self.line_no = line_no
        self.section = section
        self.item = item
        self.status = status
        self.attribution = attribution
        self.anchor = anchor

    def __repr__(self) -> str:  # pragma: no cover - debugging aid
        return f"<Row {self.item} {self.status} {self.attribution} line {self.line_no}>"


def column_indices(
    header: list[str] | None, cell_count: int
) -> tuple[int, int | None, int | None, int | None]:
    """Return (item, status, anchor, attribution) column positions for a row.

    The header row is authoritative when it names the columns; otherwise the
    documented column order is used. The register has two table shapes — the
    finding tables carry a 优先级 column, the GAP-EV table does not — so the
    fallback depends on the cell count rather than being hard-coded.
    """
    if header:
        item_idx = header.index("条目") if "条目" in header else 0
        status_idx = header.index("状态") if "状态" in header else None
        anchor_idx = header.index("证据锚点") if "证据锚点" in header else None
        attrib_idx = header.index("归属") if "归属" in header else None
        if status_idx is not None and attrib_idx is not None:
            return item_idx, status_idx, anchor_idx, attrib_idx

    if cell_count >= 7:
        return 0, 3, 4, 5
    if cell_count >= 6:
        return 0, 2, 3, 4
    return 0, None, None, None


def parse_register(text: str) -> list[Row]:
    """Parse the main table of the assurance gap register.

    The register has two table shapes: the finding tables carry a 优先级
    column (8 cells when split), the GAP-EV table does not (7 cells). Both are
    accepted; the column order is taken from the header row of each table so a
    future column insertion cannot shift the status column.
    """
    rows: list[Row] = []
    section: str | None = None
    header: list[str] | None = None

    for line_no, line in enumerate(text.split("\n"), start=1):
        stripped = line.strip()
        if stripped.startswith("### 4."):
            section = stripped
            header = None
            continue
        if stripped.startswith("## 5.") or stripped.startswith("## 6."):
            section = None
            header = None
            continue
        if section is None or not stripped.startswith("|"):
            continue

        cells = split_row(stripped)
        if len(cells) < 3:
            continue
        # Drop the empty leading/trailing cells produced by the outer pipes.
        cells = cells[1:-1] if cells and not cells[0] and not cells[-1] else cells
        if not cells:
            continue
        first = cells[0]
        if first in ("条目", "ID"):
            # The header row defines the column order for every row that
            # follows in this table. It is kept until the next table starts.
            header = cells
            continue
        if set(first) <= set("-: "):
            continue

        item_idx, status_idx, anchor_idx, attrib_idx = column_indices(header, len(cells))
        if status_idx is None or attrib_idx is None or anchor_idx is None:
            continue
        if max(item_idx, status_idx, anchor_idx, attrib_idx) >= len(cells):
            continue

        item = cells[item_idx].strip()
        status = cells[status_idx].strip().strip("`").strip()
        attribution = cells[attrib_idx].strip()
        # The attribution cell may carry trailing commentary after the term
        # ("已闭环；独立复核 PASS，绑定 `823ba42`"). The owning term is the
        # leading token; the rest is evidence and must stay attached.
        attribution_term = re.split(r"[；（(]", attribution, maxsplit=1)[0].strip()
        anchor = cells[anchor_idx]

        rows.append(Row(line_no, section, item, status, attribution_term, anchor))

    return rows


def parse_distribution(text: str) -> dict[str, int]:
    """Parse the §5 AUD-005 distribution table into {attribution: count}."""
    distribution: dict[str, int] = {}
    in_section = False
    for line in text.split("\n"):
        stripped = line.strip()
        if stripped.startswith("## 5."):
            in_section = True
            continue
        if in_section and stripped.startswith("## 6."):
            break
        if not in_section or not stripped.startswith("|"):
            continue
        cells = split_row(stripped)
        if len(cells) < 3:
            continue
        cells = cells[1:-1] if cells and not cells[0] and not cells[-1] else cells
        if len(cells) < 2:
            continue
        term = cells[0].strip()
        if term in ("归属", "") or set(term) <= set("-: "):
            continue
        try:
            count = int(cells[1].strip())
        except ValueError:
            continue
        distribution[term] = count
    return distribution


def parse_live_distribution(register_text: str) -> dict[str, int] | None:
    """Parse the attribution distribution stated in the labelled live aggregate.

    The register states its current whole-table distribution in prose, right
    after the 「全表当前口径」 label:

        **全表当前口径（R1.20）**：全表 **62** 条 = … ；归属分布 **已闭环 4 /
        待重新验证 50 / 待整改 2 / 外部能力阻塞 6**。

    Rule 6 checks the total in that same sentence; this parser reads the
    per-attribution counts so they can be checked against the rows as well.
    Only known 归属 terms are accepted — the surrounding prose may contain
    other numbers (row counts, dates), and those must not be mistaken for a
    distribution. Returns ``None`` when the paragraph states no distribution
    at all, which the caller treats as a failure (fail-closed).
    """
    section5 = _section_text(register_text, "## 5.", "## 6.")
    for paragraph in _paragraphs(section5):
        if not _LIVE_AGGREGATE_LABEL.search(paragraph):
            continue
        marker = paragraph.find("归属分布")
        if marker == -1:
            return None
        tail = paragraph[marker + len("归属分布") :]
        # The distribution ends with the sentence; anything after it is prose.
        tail = tail.split("。")[0]
        distribution: dict[str, int] = {}
        for match in re.finditer(r"([^\s/*]+)\s+(\d+)", tail):
            term = match.group(1)
            if term not in KNOWN_ATTRIBUTIONS:
                continue
            distribution[term] = int(match.group(2))
        return distribution
    return None


def parse_gap_ev_from_policy(text: str) -> dict[str, str]:
    """Parse GAP-EV-01..05 status from `evidence-policy.md` §7."""
    statuses: dict[str, str] = {}
    for line in text.split("\n"):
        stripped = line.strip()
        if not stripped.startswith("|"):
            continue
        cells = split_row(stripped)
        if len(cells) < 3:
            continue
        cells = cells[1:-1] if cells and not cells[0] and not cells[-1] else cells
        if len(cells) < 3:
            continue
        item = cells[0].strip()
        match = re.match(r"^(GAP-EV-\d{2})$", item)
        if not match:
            continue
        status = cells[2].strip().strip("`").strip()
        statuses[item] = status
    return statuses


def check(rows: list[Row], register_text: str, policy_text: str) -> list[str]:
    problems: list[str] = []

    if not rows:
        problems.append("no rows parsed from the main table — refusing to pass an empty register")
        return problems

    # Rule 1 + 2 — known vocabulary, and rule 6 (归属 must match 状态).
    for row in rows:
        if row.status not in KNOWN_STATUSES:
            problems.append(
                f"line {row.line_no}: {row.item} has unknown status {row.status!r} "
                f"(expected one of {sorted(KNOWN_STATUSES)})"
            )
        if row.attribution not in KNOWN_ATTRIBUTIONS:
            problems.append(
                f"line {row.line_no}: {row.item} has unknown 归属 {row.attribution!r} "
                f"(expected one of {sorted(KNOWN_ATTRIBUTIONS)})"
            )
            continue
        if row.attribution in CLOSED_ONLY and row.status != "VERIFIED":
            problems.append(
                f"line {row.line_no}: {row.item} is marked {row.attribution!r} but its status is "
                f"{row.status!r} — §7 rule 6 allows {row.attribution!r} only on `VERIFIED` rows "
                "(an independent review is required for closure)"
            )

    # Rule 3 — a `VERIFIED` row must carry a review anchor.
    for row in rows:
        if row.status != "VERIFIED":
            continue
        if not any(pattern.search(row.anchor) for pattern in REVIEW_ANCHOR_PATTERNS):
            problems.append(
                f"line {row.line_no}: {row.item} is `VERIFIED` but its 证据锚点 carries no "
                "independent-review anchor (expected a docs/reviews/ path, a card id or a 复核卡 reference)"
            )

    # Rule 4 — the §5 AUD-005 distribution must match the AUD-005 rows.
    distribution = parse_distribution(register_text)
    aud5_rows = [row for row in rows if row.item.startswith("AUD5-")]
    if aud5_rows:
        actual: dict[str, int] = {}
        for row in aud5_rows:
            actual[row.attribution] = actual.get(row.attribution, 0) + 1
        for term, count in distribution.items():
            if term not in KNOWN_ATTRIBUTIONS:
                continue
            expected = actual.get(term, 0)
            if count != expected:
                problems.append(
                    f"§5 distribution says {term}={count} but the AUD-005 rows count {expected}"
                )
        for term, count in actual.items():
            if term not in distribution:
                problems.append(
                    f"§5 distribution is missing AUD-005 term {term!r} (rows count {count})"
                )

    # Rule 5 — §4.6 GAP-EV rows must agree with `evidence-policy.md` §7.
    register_gap_ev = {
        row.item: row.status for row in rows if row.item.startswith("GAP-EV-")
    }
    policy_gap_ev = parse_gap_ev_from_policy(policy_text)
    for item, register_status in sorted(register_gap_ev.items()):
        policy_status = policy_gap_ev.get(item)
        if policy_status is None:
            problems.append(
                f"{item} is registered in assurance-gaps.md §4.6 but absent from evidence-policy.md §7"
            )
            continue
        if policy_status != register_status:
            problems.append(
                f"{item} status disagrees between tables: assurance-gaps.md says "
                f"{register_status!r}, evidence-policy.md says {policy_status!r} (§7 rule 5)"
            )
    for item in sorted(policy_gap_ev):
        if item not in register_gap_ev:
            problems.append(
                f"{item} appears in evidence-policy.md §7 but not in assurance-gaps.md §4.6"
            )

    # Rule 5b — the prose around the §7 table must not claim closure the
    # register does not grant. `evidence-policy.md` said "上述五条已闭环"
    # while the register attributed GAP-EV-01..05 to `待重新验证`; the table
    # cells agreed, so only the prose carried the contradiction.
    #
    # Scope: the §7 section only, and only its prose (not table rows). The
    # §8 change log legitimately quotes the superseded wording when it
    # records what was corrected — scanning it would flag the correction as
    # the defect it fixed.
    policy_section7 = _section_text(policy_text, "## 7.", "## 8.")
    for line in policy_section7.split("\n"):
        stripped = line.strip()
        if not stripped or stripped.startswith("|"):
            continue
        match = re.search(r"上述五条(已闭环|已实现)", stripped)
        if not match or match.group(1) != "已闭环":
            continue
        closed_in_register = [
            row.item
            for row in rows
            if row.item.startswith("GAP-EV-") and row.attribution == "已闭环"
        ]
        if len(closed_in_register) != len(register_gap_ev):
            problems.append(
                "evidence-policy.md §7 prose claims the five GAP-EV rows are 已闭环, but the "
                f"register attributes {len(register_gap_ev) - len(closed_in_register)} of "
                f"{len(register_gap_ev)} to 待重新验证 — §7 rule 5 requires the two tables to agree"
            )

    # Rule 6 — the live 全表 aggregate must equal the real row count.
    #
    # The register carries two kinds of "全表 N 条" statements:
    #   * the authoritative current aggregate, explicitly labelled
    #     「全表当前口径」 — this one MUST equal the real row count;
    #   * historical statements inside dated revision supplements (§5's
    #     `> 2026-12-19 补充（R1.17）：…` paragraphs and §8's change log) —
    #     those record what a past revision counted at the time and must not
    #     be rewritten, because rewriting them would destroy the audit trail.
    #
    # Classification is per LINE, not per paragraph: a dated supplement is a
    # multi-line block quote whose continuation lines carry no date of their
    # own, so paragraph-level classification would mislabel them as live.
    total = len(rows)
    section5 = _section_text(register_text, "## 5.", "## 6.")
    labelled: list[int] = []
    stale_live: list[tuple[int, str]] = []

    in_history_block = False
    for raw_line in section5.split("\n"):
        stripped = raw_line.strip()
        if not stripped:
            continue
        if _is_dated_supplement(stripped):
            in_history_block = True
        elif stripped.startswith(">") or in_history_block:
            # A block-quote line, or a continuation of the dated supplement.
            pass
        else:
            in_history_block = False

        is_history = in_history_block
        for match in re.finditer(r"全表\s*\**\s*(\d+)\s*\**\s*条", stripped):
            stated = int(match.group(1))
            if _LIVE_AGGREGATE_LABEL.search(stripped):
                labelled.append(stated)
                continue
            if is_history:
                continue
            if stated != total:
                stale_live.append((stated, stripped[:90]))

    if not labelled:
        problems.append(
            "§5 carries no labelled current aggregate (「全表当前口径」) — the authoritative "
            f"全表 total must be stated explicitly and must equal {total}"
        )
    else:
        for stated in labelled:
            if stated != total:
                problems.append(
                    f"§5 states 全表 {stated} 条 but the main table has {total} rows"
                )
    for stated, context in stale_live:
        problems.append(
            f"§5 states 全表 {stated} 条 in a live paragraph (not a dated supplement) but the "
            f"main table has {total} rows — context: {context}"
        )

    # Rule 7 — the attribution distribution of the labelled live aggregate must
    # match the attribution column of every parsed row.
    #
    # Rule 6 checks the *total*; rule 4 checks the AUD-005 sub-table. Neither
    # checks the per-attribution split of the whole table, which is where the
    # R1.20 aggregate drifted (it claimed 待整改 2 while exactly one row carried
    # that attribution, and under-counted 待重新验证 by one).
    live_distribution = parse_live_distribution(register_text)
    if live_distribution is None:
        problems.append(
            "§5's labelled current aggregate states no 归属分布 — the per-attribution "
            f"split of the {total} rows must be stated explicitly so it can be checked"
        )
    else:
        actual: dict[str, int] = {}
        for row in rows:
            actual[row.attribution] = actual.get(row.attribution, 0) + 1
        for term, count in sorted(live_distribution.items()):
            expected = actual.get(term, 0)
            if count != expected:
                problems.append(
                    f"§5 全表当前口径 states {term}={count} but the main table counts "
                    f"{expected}"
                )
        for term, count in sorted(actual.items()):
            if term not in live_distribution:
                problems.append(
                    f"§5 全表当前口径 is missing 归属 {term!r} (the main table counts {count})"
                )

    return problems


def main() -> None:
    parser = argparse.ArgumentParser(description="Assurance gap register consistency gate")
    parser.add_argument(
        "--register",
        default=str(REPO_ROOT / "docs" / "architecture" / "assurance-gaps.md"),
    )
    parser.add_argument(
        "--evidence-policy",
        default=str(REPO_ROOT / "docs" / "architecture" / "evidence-policy.md"),
    )
    args = parser.parse_args()

    register_path = Path(args.register)
    policy_path = Path(args.evidence_policy)

    if not register_path.exists():
        fail(f"assurance register not found: {register_path}")
    if not policy_path.exists():
        fail(f"evidence policy not found: {policy_path}")

    register_text = register_path.read_text(encoding="utf-8")
    policy_text = policy_path.read_text(encoding="utf-8")

    rows = parse_register(register_text)
    problems = check(rows, register_text, policy_text)

    if problems:
        for problem in problems:
            print(f"  - {problem}", file=sys.stderr)
        fail(f"{len(problems)} assurance register consistency problem(s)")

    print(
        f"ASSURANCE REGISTER GATE PASS: {len(rows)} rows, rule-6 attribution/status consistency "
        "holds, §5 distribution matches the AUD-005 rows, the 全表当前口径 split matches all "
        "rows, and §4.6 agrees with evidence-policy.md §7."
    )
    raise SystemExit(0)


if __name__ == "__main__":
    main()
