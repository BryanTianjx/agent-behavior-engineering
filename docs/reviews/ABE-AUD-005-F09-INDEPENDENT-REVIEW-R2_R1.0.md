# QA Review — ABE-AUD-005 #F09 follow-up hardening (pre-existing artifact quarantine) @ d60b6a9

- Project: ABE (`/home/bryan/agent-behavior-engineering`)
- Board: abe
- Task: `t_cd3e0a01` — QA re-review of remediation task `t_550353cc` (parent, completed)
- Reviewer: qa-reviewer (did not implement the reviewed changes)
- Review date: 2026-12-18 (CST)
- Review object: branch `abe/t_550353cc`, HEAD `d60b6a9cd1c5bd9af0ea69699ad2f1755c7bf540` ("docs(aud005): record installer pre-existing-artifact quarantine in AUD5-F09"), base `823ba42b03f20068669573389b34f441c01be7da`
- Worktree reviewed: `/home/bryan/.cache/abe-worktrees/t_550353cc` (clean; reviewer made no changes to it)
- Read-only: no commits, pushes, merges, or PRs. Reviewer writes were confined to a scratch copy under the qa-reviewer profile cache and this report.

## 1. Verdict

<badge color="success">PASS</badge> **Overall: PASS — no blocking findings (0 P0/P1/P2).**

All required checks were reproduced independently on the committed tree. The pre-existing-JAR invariant holds on every checksum-failure branch (rc 3 null/empty, rc 4 mismatch, rc 5 unsupported algorithm), including the pre-populated state; the quarantine target is outside `artifacts/` and recoverable; both locks are SHA-256 with the real digests; F02 gate logic and `ci.yml` are untouched; and the register row's substantive claims match the code. Two non-blocking P3 documentation/record nits remain (installer header exit-5 overclaim; R1.15 stale test count/commit). They do not affect the functional acceptance criteria.

`changes_requested`: **none blocking**. P3 follow-ups are listed in §6 for a possible R1.16/doc ticket.

## 2. Acceptance-criteria check

| Review focus / required check | Result | Evidence |
|---|---|---|
| (1) Pre-existing-JAR invariant unconditional on every checksum-failure branch, including pre-populated state | **PASS** | `tools/scripts/install-tool.sh:90-101` defines `quarantine_artifact()`; calls at `:131` (unsupported algorithm → rc 5), `:141` (null/empty → rc 3), `:155` (digest mismatch → rc 4). If quarantine fails, `:99-100` removes the target so the install path is still empty. Independent matrix A2–A8: null/empty/wrong sha256/md5 on both tools with a pre-existing real JAR → rc 3/4/5, `artifacts/` empty, no `.part`, quarantined file present outside `artifacts/` with exact original bytes. Clean success A1/A9/A10 → rc 0 with the verified JAR; A10 proves a pre-existing stale file is replaced by the verified artifact on success. |
| (2) Quarantine target never on the install path and recoverable | **PASS (normal TMPDIR)** | `mktemp -d "${TMPDIR:-/tmp}/abe-unverified.XXXXXX"` (mode 700) + `mv` (not delete); fallback `rm -f` only if the move fails. Matrix asserts the quarantine is outside `artifacts/` and byte-identical to the pre-existing JAR. Edge: if `TMPDIR` is deliberately set *inside* `artifacts/`, the quarantine would be inside the install path; default/CI `TMPDIR` is outside, and an actor controlling `TMPDIR`/the lock already controls the install. Accepted edge, not a realistic defect. |
| (3) Both locks SHA-256 with the real digests | **PASS** | `tools/alloy/tool.lock.json:10-14` = `6b8c1cb5…78d`; `tools/tla/tool.lock.json:12-16` = `936a2620…88`. `sha256sum` of the genuine cached JARs matches: Alloy 6.2.0 (manifest `Bundle-Version: 6.2.0.202501090817`, `Git-Descriptor: 794226d`, size 21,062,377) and TLA 1.7.4 (manifest `Implementation-Version: 2.0 2024-08-08`, `X-Git-Tag: v1.7.4`, size 2,274,532). Static test `test_both_locks_carry_sha256_with_64_hex_values` asserts algorithm/value/source and exact digests. |
| (4) No F02 gate logic / `ci.yml` changes | **PASS** | `git diff 823ba42..HEAD -- ci.yml scripts/mutation_gate.py crates/` → 0 lines. `test_mutation_gate.py` 27/27; full discover 60/60 incl. it. |
| (5) Register row matches the code | **PASS for row :182** | Row's lock anchors, `ci.yml:310-321/371-382` (pins at 320/381, before `ABE_*_JAR` export/execution), `test_formal_tool_digests.py:35/89`, `test_install_tool.py` coverage, and installer behavior/line range `:90-105,129-157` are accurate. P3 nit: R1.15 entry `:272` still says "13 项" and commit `086d6fc`; HEAD is `d60b6a9` with 18 tests (see QA-002). |
| Required: `test_install_tool.py` | **PASS** | `PYTHONDONTWRITEBYTECODE=1 python3 scripts/tests/test_install_tool.py` → `Ran 18 tests ... OK (skipped=1)` (the skip is the official-download E2E, curl TLS 35). |
| Required: `unittest discover -s scripts/tests` | **PASS** | `Ran 60 tests ... OK (skipped=1)`. |
| Required: `test_formal_tool_digests.py` | **PASS** | `Ran 3 tests ... OK`. |
| Required: `cargo test -p abe-core toolpin --locked` | **PASS** | `running 6 tests ... 6 passed; 0 failed` (private `CARGO_TARGET_DIR=/home/bryan/.cache/abe-qa-build/t_cd3e0a01`). |
| Required: `cargo test -p abe-formal-tla -p abe-formal-alloy --locked` | **PASS** | exit 0; all binaries `test result: ok` (alloy 13+3+4+14+4 = 38, tla 21+9+14+3+4 = 51; 89 passed / 0 failed). |
| Real-JAR matrix (12/12 claimed by implementer) | **PASS (14/14 as expected)** | Reviewer-owned matrix with genuine cached JARs (digests/manifests verified) and pre-populated real JARs: A1/A9/A10 success (rc 0, verified SHA-256), A2–A8 seven pre-populated checksum-failure cases (null/empty/wrong sha256/md5 on alloy and TLA; rc 3/4/5, empty `artifacts/`, quarantined), A11/A12 clean malformed-JSON/missing-name (rc 5, empty), A13/A14 the two documented no-purge limitations (rc 5, pre-existing JAR remains). A1–A12 = 12/12 functional cases; A13/A14 are the task's accepted scope boundary, not failures. |
| Sensitivity: removing the null-branch `quarantine_artifact` call | **PASS (test is sensitive)** | In a scratch copy with only the line `quarantine_artifact "$target" "no checksum is pinned"` removed, `test_null_checksum_with_pre_existing_artifact_is_quarantined` fails with `AssertionError: ... ['.../tools/alloy/artifacts/org.alloytools.alloy.dist.jar'] != []` — the stale JAR is back in the install path. The unmodified installer passes the same test (18/1 suite). |

## 3. Findings

| ID | Severity | Problem | Location | Blocks acceptance? |
|---|---|---|---|---|
| QA-001 | P3 | The installer header claims exit 5 leaves "no artifact ... in the install directory" for "manifest missing / unparseable, or unsupported checksum algorithm". In reality, a missing/unparseable manifest or a missing `artifact.name` exits before download (`:35-50`, `:75-78`) and does **not** quarantine a pre-existing target; only the unsupported-algorithm branch purges. Verified A13/A14: rc 5 with the pre-existing real JAR still in `artifacts/`. The task explicitly records this as a deliberate scope boundary (manifest has no artifact identity), and the register row scopes the purge to the checksum-failure branches, so the functional behavior is accepted; the header comment is overbroad. | `tools/scripts/install-tool.sh:17-18` (comment), `:35-50`, `:75-78` vs `:128-133` (purge) | No (documentation accuracy; behavior is the accepted boundary). Fix: narrow the comment to "checksum-failure rc 5 leaves no artifact; manifest missing/unparseable/missing name exits 5 before download and leaves a pre-existing install untouched". |
| QA-002 | P3 | R1.15 entry (`:272`) says "13 项" and "整改提交 `086d6fc`". HEAD is `d60b6a9` (docs commit) with 18 tests; `0cc9290` added 4 pre-populated regressions plus the 3-call-site static guard. Row `:182` is accurate and does not mention counts. Recommend R1.16 with HEAD/18 tests and the review result. | `docs/architecture/assurance-gaps.md:272` (R1.15), `:182` (row) | No (record-keeping; row itself matches). |

No P0/P1/P2 findings. The known limitations in the task brief (malformed JSON/missing `artifact.name` exit 5 before download without purging a pre-existing install; official-download E2E skip due to curl TLS 35) were reproduced/acknowledged, not treated as defects.

## 4. Test and verification evidence

Environment: WSL/Linux, worktree `/home/bryan/.cache/abe-worktrees/t_550353cc` @ `d60b6a9`, clean; private `CARGO_TARGET_DIR=/home/bryan/.cache/abe-qa-build/t_cd3e0a01`; `PYTHONDONTWRITEBYTECODE=1`; real JARs from the reviewer cache (Alloy 6.2.0 / TLA 1.7.4, digests verified against the locks).

```
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/tests/test_install_tool.py
Ran 18 tests in 4.716s
OK (skipped=1)                      # skip: official Alloy download, curl TLS 35

$ PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s scripts/tests
Ran 60 tests in 8.503s
OK (skipped=1)

$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/tests/test_formal_tool_digests.py
Ran 3 tests in 0.040s
OK

$ CARGO_TARGET_DIR=... cargo test -p abe-core toolpin --locked
running 6 tests
test result: ok. 6 passed; 0 failed; ...

$ CARGO_TARGET_DIR=... cargo test -p abe-formal-tla -p abe-formal-alloy --locked
... test result: ok. 13 passed / 3 passed / 4 passed / 14 passed / 4 passed (alloy)
... test result: ok. 21 passed / 9 passed / 14 passed / 3 passed / 4 passed (tla)
EXIT:0

$ python3 scripts/tests/test_mutation_gate.py
27 passed, 0 failed out of 27
```

Real-JAR matrix (reviewer-owned, 14 cases; genuine JARs, pre-populated real JAR for every checksum-failure branch):

```
A1 alloy real lock, clean                                  PASS rc=0 sha=6b8c1cb5…78d
A2 alloy null + pre-existing real JAR                      PASS rc=3 artifacts=[] q=1
A3 alloy '' + pre-existing real JAR                        PASS rc=3 artifacts=[] q=1
A4 alloy wrong sha256 + pre-existing real JAR              PASS rc=4 artifacts=[] q=1
A5 TLA sha1 wrong value + pre-existing real JAR            PASS rc=4 artifacts=[] q=1
A6 TLA null + pre-existing real JAR                        PASS rc=3 artifacts=[] q=1
A7 alloy md5 + pre-existing real JAR                       PASS rc=5 artifacts=[] q=1
A8 TLA md5 + pre-existing real JAR                         PASS rc=5 artifacts=[] q=1
A9 TLA real lock, clean                                    PASS rc=0 sha=936a2620…88
A10 alloy real lock + pre-existing stale bytes             PASS rc=0 replaced by verified JAR
A11 malformed JSON, clean                                  PASS rc=5 artifacts=[]
A12 missing artifact.name, clean                           PASS rc=5 artifacts=[]
A13 malformed JSON + pre-existing real JAR                 KNOWN-LIMITATION (accepted) rc=5 pre-existing remains
A14 missing artifact.name + pre-existing real JAR          KNOWN-LIMITATION (accepted) rc=5 pre-existing remains
14/14 as expected (2 documented no-purge limitations)
```

Sensitivity (scratch copy, only the null-branch call removed):

```
FAIL: test_null_checksum_with_pre_existing_artifact_is_quarantined
AssertionError: Lists differ: ['.../tools/alloy/artifacts/org.alloytools.alloy.dist.jar'] != []
- [PosixPath('.../tools/alloy/artifacts/org.alloytools.alloy.dist.jar')]
+ [] : stale artifact left in the install directory
```

## 5. Risks and limitations

- **No-purge on manifest parse failures (accepted scope boundary).** Malformed JSON / missing `artifact.name` exit 5 before download and leave a pre-existing install untouched (A13/A14). Rationale: the manifest has no artifact identity to target, so purging would be destructive; the task explicitly records this as a deliberate boundary. Residual risk: a caller that ignores exit 5 and executes the old install could run a pre-existing JAR. If the product requires the invariant unconditionally, the scope would need a separate decision (e.g., purge `artifacts/` on any exit 5), which is out of scope here.
- **Official-download E2E skip.** The real-URL E2E test skips on this host (curl TLS 35); the offline matrix uses genuine cached JARs (manifest/digest verified) and covers download→verify→install and all failure branches. The online path was not exercised on this host.
- **`TMPDIR` edge.** The quarantine is outside `artifacts/` for the default/CI `TMPDIR`; if `TMPDIR` is set inside `artifacts/`, it would be on the install path. Not a realistic deployment configuration; an actor controlling `TMPDIR`/the lock already controls the install.
- **SHA-1 installer support retained.** `test_sha1_lock_is_still_supported_for_backward_compatibility` preserves SHA-1 support; the shipped locks are SHA-256. If SHA-256-only enforcement is required, that is a separate scope decision (would affect legacy locks), not a defect in this remediation.
- **Environment.** `/tmp` was at 100% capacity during the review; the sensitivity used the profile scratch `TMPDIR`, and the matrix used ephemeral `/tmp` directories that were cleaned up. The reviewed tree was not modified.

## 6. Remediation requirements / follow-ups

For PASS: no blocking repairs. Optional P3 follow-ups (can be a separate R1.16/doc ticket; do not change code):

1. Narrow the `install-tool.sh` exit-5 header (`:17-18`) to state that only the unsupported-algorithm branch purges, and that missing/unparseable manifests or missing `artifact.name` exit 5 before download without purging a pre-existing install (the accepted scope boundary).
2. Add R1.16 to `assurance-gaps.md`: HEAD `d60b6a9`, 18 installer/lock tests, review verdict PASS (2026-12-18), and update row `:182` from "待重新验证；整改提交 `086d6fc`，独立复核待执行" to the review result. If the PM commits doc-only R1.16, the code verdict remains PASS at `d60b6a9`; re-run the three Python checks and the matrix quickly if the review must cover the new HEAD.

## 7. Conclusion

The F09 follow-up hardening at `d60b6a9` satisfies the acceptance criteria: fail-closed quarantine of pre-existing artifacts on all checksum-failure branches, recoverable quarantine outside the install path, SHA-256 pins matching the genuine JARs, no F02/ci.yml regression, and an accurate register row. No changes_requested blocking. The two P3 documentation nits should be corrected in R1.16 but do not block acceptance.
