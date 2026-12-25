# QA Review — ABE-AUD-005 #F02/#F09 independent re-validation

- Project: ABE (`/home/bryan/agent-behavior-engineering`)
- Board: abe
- Task: `t_e5cd9e3d` — ABE-AUD-005 #F02/#F09 independent re-validation (read-only)
- Reviewer: qa-reviewer (did not implement the reviewed changes)
- Review date: 2026-12-18 (CST)
- Review object: `main` @ `823ba42b03f20068669573389b34f441c01be7da` ("docs: finalize AUD-005 distribution (R1.14)")
- Tree reviewed: detached scratch worktree `/tmp/abe-qa-t_e5cd9e3d` @ `823ba42` (repo left untouched; all test artifacts under `/tmp`, `PYTHONDONTWRITEBYTECODE=1`)
- Scope: `AUD5-F02` (`scripts/mutation_gate.py`, CI mutation job) and `AUD5-F09` (TLA+/Alloy lock digests, `tools/scripts/install-tool.sh`, `scripts/tests/test_formal_tool_digests.py`, CI formal download steps)
- Read-only: no commits, pushes, merges, PRs, issue closures, or settings changes. The only writes were in the detached worktree and `/tmp` scratch.

## 2. Verdict

<badge color="danger">FAIL</badge> **Overall: FAIL — F02 PASS, F09 FAIL (partial remediation)**

- `AUD5-F02` — **PASS**: the gate runs, parses real cargo-mutants 27.1.0 `outcomes.json`, fails closed on missing/malformed/inconsistent reports and on a threshold not met, and the CI job is wired with output-dir creation and report retention.
- `AUD5-F09` — **FAIL**: the CI download path is correctly SHA-256-pinned and verified before execution (and the pins match the real JARs), but the lock entries do **not** carry SHA-256 (TLA: SHA-1; Alloy: `checksum.value = null`), and `tools/scripts/install-tool.sh` leaves the downloaded-but-unverified Alloy JAR in the install directory while exiting 3. The register row `assurance-gaps.md:182` claims "artifact 含摘要", which is false for Alloy.
- Remediation is required for F09 (P1/P2) before this review can be upgraded to PASS. F02 has no blocking findings; only P3 hardening/documentation nits.

## 3. Acceptance-criteria check

| Acceptance item | Result | Evidence | Notes |
|---|---|---|---|
| F02: gate actually runs | PASS | real `cargo-mutants` 27.1.0 run on `crates/abe-core/src/capability_scope.rs`: 34 mutants, 33 caught, 1 unviable, exit 0 in 25m; gate on the resulting `outcomes.json` → `MUTATION GATE PASS: score 97.1% (33/34 killed), min 80.0%`, rc=0 | Real tool/schema, not synthetic |
| F02: fails closed when threshold not met | PASS | same real report at `--min-score 100` → `mutation score 97.1% below minimum 100.0%`, rc=1; synthetic 9/10 at min 100 → rc=1 | Boundary correct (`>=` passes, `<` fails) |
| F02: missing/unparseable report is failure, not pass | PASS | missing path → rc=1 `mutation report not found`; empty file, `[]`, `null`, `"hello"`, `{}`, v27 count mismatch, unknown status, non-object outcome, missing scenario, non-object Mutant, unknown string scenario, survivor missing id, expired exception → all rc=1 (26/26 adversarial cases) | See §5.1 |
| F02: output parsing / report retention | PASS | v27 parser accepts real `outcomes.json` (`total_mutants/caught/missed/timeout/unviable/outcomes`, `summary` per outcome, baseline `Success`/string scenario skipped, `Unviable` normalized); CI creates `target/cargo-mutants` (`ci.yml:642-647`), runs gate (`:648-650`), uploads `target/cargo-mutants/` with `if: always()` (`:651-657`) | Gate only reads the report; upload is `always()` |
| F02: unit/negative tests | PASS | `python3 scripts/tests/test_mutation_gate.py` → 27 passed / 0 failed | Includes v27 shape, mismatches, malformed entries, exceptions |
| F02: broader Python suite | PASS | `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s scripts/tests` → 42 tests OK (18.5s) | At `823ba42` |
| F02: CI evidence | PASS (supplementary) | GitHub run `49845277781` (head `e3bb579579`, ancestor of current HEAD): `Mutation Testing (Deep)` success (16:23:16–16:39:59Z, ~17m), `Gate Self-Tests` success. The only failed job in that run is `Format / Lint / Build / Test`; `Quality Gate (Deep)` (workspace tests) succeeded. | Relevant F02 files are identical between `e3bb579` and `823ba42` (empty diff); only `ci.yml` changed later by the setup-java pin (`9a8314e`), not the gate logic. The full three-file CI job was not re-run locally. |
| F09: lock entries carry SHA-256 | **FAIL** | `tools/tla/tool.lock.json:12-16` uses `algorithm: sha1` (`bee4a54f...`); `tools/alloy/tool.lock.json:10-14` has `algorithm: sha256` but `value: null` | Neither lock entry is a SHA-256 value; Alloy has no digest at all |
| F09: verification before execution | PASS (CI path) | `ci.yml:310-321` / `:371-382`: download → `sha256sum -c -` → export `ABE_*_JAR` → build/test; test asserts digest precedes `ABE_`/`sha256sum -c` and no `|| true`/`continue-on-error`; GitHub run `49845277781` (`e3bb579`, ancestor of HEAD): `TLA+ Model Check (TLC)` success (28s) and `Alloy Model Check (Analyzer)` success (40s) | Local SHA-256 of downloaded JARs matches both pins; the only failed job in that run is `Format / Lint / Build / Test` |
| F09: negative cases fail | **PARTIAL / P1** | Tampered/wrong digest → `install-tool.sh` rc=4 and no artifact; malformed JSON → rc=1 and no artifact (documented 5); unsupported algorithm → rc=5 and no artifact; missing checksum → rc=3 **but the artifact is left installed** (`install-tool.sh:100-106`) | The missing-digest path exits non-zero but violates "no checksum means not installed" |
| F09: `test_formal_tool_digests.py` | PASS | 3 tests OK (static CI pins + `sha256sum -c` tamper/missing-digest negative) | Test covers `ci.yml`, not the lock files |
| F09: register row status/anchors | **FAIL (inaccurate)** | `assurance-gaps.md:182` claims the lock `artifact` contains a digest; Alloy's is `null`, TLA's is SHA-1; the row omits `ci.yml:310-321/371-382`, where the SHA-256 pins actually live | Row status `IMPLEMENTED` / 待重新验证 is otherwise the intended pre-review state |
| F09: Rust toolpin/lock tests | PASS (with limitation) | `cargo test -p abe-core toolpin` → 6 passed; `cargo test -p abe-formal-tla -p abe-formal-alloy` → 14 + 3 + 4 passed | TLA/Alloy integration tests print `skipping: ABE_*_JAR not set` and pass trivially (no JDK); real model-check execution NOT_APPLICABLE locally |

## 4. Findings

| ID | Severity | Problem | Location | Blocks acceptance? |
|---|---|---|---|---|
| QA-001 | P1 | Alloy lock has no digest (`checksum.value = null`); `install-tool.sh` downloads it, `mv`s it into `tools/alloy/artifacts/`, prints "NOT trusted", and exits 3 — an unverified artifact is left in the install path, contradicting the script header ("not treated as installed") and the register row's "artifact 含摘要". Any caller that ignores exit 3 or checks file presence would execute an unverified JAR. | `tools/alloy/tool.lock.json:10-14`; `tools/scripts/install-tool.sh:100-106` (especially line 101 `mv`); `docs/architecture/assurance-gaps.md:182` | **Yes** (F09 criterion + fail-closed invariant) |
| QA-002 | P2 | TLA lock uses SHA-1, not SHA-256 (`bee4a54f...`); the task criterion is SHA-256 (`936a2620...`, which is the real JAR's SHA-256). The Rust toolpin accepts SHA-1 as pinned (`crates/abe-core/src/toolpin.rs:255` test), so the weakness is systemic in the lock path. CI uses SHA-256, so practical CI exposure is low, but the lock/local-install path does not meet the stated criterion. | `tools/tla/tool.lock.json:12-16`; `crates/abe-core/src/toolpin.rs:146-155,242-256` | Yes for the literal "lock entries carry SHA-256" criterion; no separate CI blocker |
| QA-003 | P2 | Register row anchors are inaccurate/incomplete: F09 points only at the lock files and the test, but the actual SHA-256 pins live in `ci.yml:310-321,371-382`; F02 points only at `scripts/mutation_gate.py`, omitting the CI job (`ci.yml:627-657`), output-dir creation, report path and retention. | `docs/architecture/assurance-gaps.md:175,182` | No (documentation/assurance-record defect; contributes to QA-001's false anchor) |
| QA-004 | P2 | No regression tests cover `install-tool.sh`/`verify-tool.sh` or the requirement that lock entries be SHA-256/non-null. `test_formal_tool_digests.py` only statically checks `ci.yml` and `sha256sum -c`; it would not catch a lock reverting to SHA-1/null. | `tools/scripts/install-tool.sh`, `tools/scripts/verify-tool.sh`; `scripts/tests/test_formal_tool_digests.py:35-64,89-118` | No (coverage gap; enabled QA-001/QA-002 to go unnoticed) |
| QA-005 | P3 | The mutation gate ignores the top-level `success` flag: a v27 report with `success:false`, 10/10 caught, no unviable, passes. Real cargo-mutants sets `success:false` when there is an unviable mutant, and the gate intentionally allows unviable, so this is not proven exploitable; but a `success:false` for another reason would pass silently. | `scripts/mutation_gate.py:192-207,303-374` (no `success` read) | No (hardening) |
| QA-006 | P3 | CI evidence bundle uploads model/counterexample directories but not the JAR or a digest file; the digest evidence is the workflow log (`sha256sum -c` OK) and the pinned digest in `ci.yml`. The audit remediation says "上传证据包含版本和 digest"; literal artifact evidence does not include it. | `ci.yml:338-346,399-407` vs `:317-321,380-382` | No (evidence completeness) |
| QA-007 | P3 | Malformed lock JSON makes `install-tool.sh` exit 1 instead of the documented 5 (the `read_field` python fails under `set -e` before the manifest-unparseable branch). Still fail-closed (no artifact), but the exit-code contract is wrong. | `tools/scripts/install-tool.sh:35-47,100-106` | No (minor contract bug) |

### Finding details and reproduction

**QA-001 (P1) — missing checksum installs the artifact.**
Reproduction (scratch sandbox copy of `tools/`):
1. `tools/scripts/install-tool.sh alloy` with the real `tools/alloy/tool.lock.json` → rc=3, prints `WARN: no checksum is pinned ... the download is NOT trusted`, and `tools/alloy/artifacts/org.alloytools.alloy.dist.jar` exists.
2. `tools/scripts/install-tool.sh alloy` with a wrong SHA-256 → rc=4, `artifacts=[]`.
3. `tools/scripts/install-tool.sh tla` with the real TLA lock (SHA-1) → rc=0, installs and verifies SHA-1.
4. Malformed JSON lock → rc=1, `artifacts=[]` (expected documented 5).
5. Unsupported algorithm `md5` → rc=5, `artifacts=[]`.
6. Missing `artifact.name` → rc=5, `artifacts=[]`.

The defect is line 101 (`mv "$target.part" "$target"`) before the `exit 3` at line 105. The fix should remove the `mv` (leave `.part` or delete it) and exit 3 without placing the file in the install directory.

**QA-002 (P2) — TLA lock is SHA-1.**
Real JAR SHA-256 `936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88`; lock SHA-1 `bee4a54f3ee3d4afc347c3240ec2d9e93b075104`. Both match the downloaded artifact, but only the SHA-256 meets the task criterion. The CI pin is SHA-256. Switching the lock to SHA-256 (and keeping SHA-1 as a secondary `source`/note if desired) is the remediation.

**QA-003 (P2) — register anchors.**
`assurance-gaps.md:182` says the lock `artifact` contains a digest. Alloy's `value` is `null`; TLA's is SHA-1. The actual SHA-256 pins are in `ci.yml:319,380` and asserted by `test_formal_tool_digests.py:21-22,44-64`. The row should anchor both the CI pins and the lock reality, and state the CI vs local-install distinction. `assurance-gaps.md:175` (F02) should anchor `ci.yml:627-657` as well as `scripts/mutation_gate.py`.

**QA-004 (P2) — test coverage.**
Add `scripts/tests/test_install_tool.py` (or extend the suite) with: real Alloy lock → rc=3 and **no** artifact in `tools/alloy/artifacts`; null/empty checksum → rc=3 and no artifact; wrong SHA-1/SHA-256 → rc=4 and no artifact; malformed JSON → rc=5; unsupported algorithm → rc=5; missing `artifact.name` → rc=5; valid TLA lock (SHA-256 after remediation) → rc=0. Add a static assertion that both lock `artifact.checksum.algorithm == "sha256"` and `value` is a 64-hex string.

**QA-005 (P3) — `success` flag.**
Optional hardening: treat `success:false` as a gate failure unless the report's only non-caught outcomes are explicitly unviable/timeout and the policy allows them; or document that `success` is intentionally not used and why. Current real report has `success:false` with 1 unviable and the gate passes, which is the intended behavior.

**QA-006 (P3) — evidence bundle.**
Optionally upload the JAR SHA-256 (or a `digest.txt`) alongside the model/counterexample artifacts, or have the integration test write a manifest with the JAR path/SHA-256 into `/tmp/abe-tla-ci-forward` / `/tmp/abe-alloy-ci-forward`.

**QA-007 (P3) — malformed lock exit code.**
Make `read_field` failures map to exit 5 (e.g., check the manifest parse before the field reads, or catch the python failure) so the documented contract holds.

## 5. Test and verification evidence

### 5.1 F02 — mutation gate

Commands and real outputs (trimmed):

```
$ cd /tmp/abe-qa-t_e5cd9e3d && PYTHONDONTWRITEBYTECODE=1 python3 scripts/tests/test_mutation_gate.py
...
27 passed, 0 failed out of 27
EXIT=0

$ cd /tmp/abe-qa-t_e5cd9e3d && PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s scripts/tests
Ran 42 tests in 18.532s
OK
EXIT=0
```

Adversarial suite (scratch script, 26 cases; includes all negative cases required by the task):

```
[OK ] expected=0 rc=0 :: valid v27 10/10 min80 -> expect PASS
[OK ] expected=1 rc=1 :: valid v27 70/100 min80 -> expect FAIL
[OK ] expected=1 rc=1 :: threshold 100 with 9/10 -> expect FAIL
[OK ] expected=1 rc=1 :: malformed json -> expect FAIL
[OK ] expected=1 rc=1 :: empty file -> expect FAIL
[OK ] expected=1 rc=1 :: json array root -> expect FAIL
[OK ] expected=1 rc=1 :: json null root -> expect FAIL
[OK ] expected=1 rc=1 :: json string root -> expect FAIL
[OK ] expected=1 rc=1 :: empty object -> expect FAIL
[OK ] expected=1 rc=1 :: summary-only zero mutants -> expect FAIL
[OK ] expected=1 rc=1 :: summary-only 70/100 -> expect FAIL
[OK ] expected=1 rc=1 :: v27 count mismatch -> expect FAIL
[OK ] expected=1 rc=1 :: v27 unknown status -> expect FAIL
[OK ] expected=1 rc=1 :: v27 non-object outcome -> expect FAIL
[OK ] expected=1 rc=1 :: v27 missing scenario -> expect FAIL
[OK ] expected=1 rc=1 :: v27 mutant not object -> expect FAIL
[OK ] expected=1 rc=1 :: v27 unknown string scenario -> expect FAIL
[OK ] expected=0 rc=0 :: v27 baseline string skipped -> expect PASS
[OK ] expected=0 rc=0 :: v27 baseline object skipped -> expect PASS
[OK ] expected=1 rc=1 :: v27 total 0 with empty outcomes -> expect FAIL
[OK ] expected=0 rc=0 :: v27 timeout counts as killed -> expect PASS
[OK ] expected=1 rc=1 :: v27 missing caught key -> expect FAIL
[OK ] expected=1 rc=1 :: v27 survivor missing id -> expect FAIL
[OK ] expected=1 rc=1 :: v27 critical survivor missing id -> expect FAIL
[OK ] expected=1 rc=1 :: v27 survivor with invalid exception (expired) -> expect FAIL
26/26 as expected
```

Real cargo-mutants 27.1.0 run (the CI file `crates/abe-core/src/capability_scope.rs`, CI flags minus the other two `--file` args; 25m):

```
$ CARGO_TARGET_DIR=/tmp/abe-qa-mutants-target cargo mutants \
    --file crates/abe-core/src/capability_scope.rs --test-workspace true \
    --output /tmp/abe-qa-mutants
...
34 mutants tested in 25m: 33 caught, 1 unviable
MUTANTS_EXIT=0

$ python3 scripts/mutation_gate.py --report /tmp/abe-qa-mutants/mutants.out/outcomes.json \
    --exceptions config/mutation-exceptions.json --min-score 80
MUTATION GATE PASS: score 97.1% (33/34 killed), min 80.0%
rc=0

$ ... --min-score 100
mutation score 97.1% below minimum 100.0% (33/34 mutants killed)
rc=1

$ ... --report /tmp/does-not-exist.json
MUTATION GATE FAIL: mutation report not found: /tmp/does-not-exist.json (cargo-mutants did not produce output)
rc=1
```

Real report facts: `cargo_mutants_version: 27.1.0`, `total_mutants: 34`, `caught: 33`, `missed: 0`, `timeout: 0`, `unviable: 1`, `success: false`, 35 outcomes (34 mutants + baseline). The one unviable mutant is `crates/abe-core/src/capability_scope.rs:60:9: replace CapabilityScope::parse -> Option<Self> with Some(Default::default())`.

CI evidence (supplementary): GitHub run `49845277781` / head `e3bb579579` (ancestor of current HEAD) — `Mutation Testing (Deep)` success (16:23:16–16:39:59Z), `Gate Self-Tests` success; the only failed job is `Format / Lint / Build / Test`, unrelated to F02. The full three-file CI job was not run locally (only `capability_scope.rs`; the other two CI files `abe-evidence` and `abe-conformance` were not mutated in this review). All F02-relevant files are identical between `e3bb579` and `823ba42`; the only `ci.yml` delta is the later setup-java pin (`9a8314e`). GitHub logs were not fetched (API `/logs` 403).

### 5.2 F09 — tool digests and installer

Commands and real outputs (trimmed):

```
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/tests/test_formal_tool_digests.py
test_both_tools_pin_and_verify_before_execution ... ok
test_verification_precedes_model_check_step ... ok
test_sha256sum_gate_rejects_tamper_and_missing_digest ... ok
Ran 3 tests in 0.042s
OK
```

Real JAR download and hash (official release URLs from the lock/CI):

```
$ sha256sum tla2tools.jar alloy.jar
936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88  tla2tools.jar
6b8c1cb5bc93bedfc7c61435c4e1ab6e688a242dc702a394628d9a9801edb78d  alloy.jar
$ sha1sum tla2tools.jar
bee4a54f3ee3d4afc347c3240ec2d9e93b075104  tla2tools.jar
$ stat -c '%n %s' tla2tools.jar alloy.jar
tla2tools.jar 2274532
alloy.jar 21062377
```

Both SHA-256 pins match the real JARs; the TLA lock SHA-1 also matches; the Alloy lock has no value (null). Sizes match the lock's `size_bytes` for TLA; the Alloy lock has no `size_bytes` (not required).

`install-tool.sh` matrix (scratch sandbox per case):

```
=== real TLA lock (sha1) === rc=0 ... OK: tla2tools.jar verified (sha1 bee4a54f...)
=== real Alloy lock (sha256 null) === rc=3 ... WARN: no checksum is pinned ... the download is NOT trusted.
                                   artifacts=['org.alloytools.alloy.dist.jar']   <-- left installed
=== TLA lock wrong sha1 === rc=4 ... FAIL: sha1 mismatch ... artifacts=[]
=== Alloy lock wrong sha256 === rc=4 ... FAIL: sha256 mismatch ... artifacts=[]
=== Alloy lock null sha256 === rc=3 ... WARN ... artifacts=['org.alloytools.alloy.dist.jar']  <-- left installed
=== malformed lock JSON === rc=1 ... artifacts=[] (documented exit 5)
=== unsupported algorithm md5 === rc=5 ... FAIL: unsupported checksum algorithm 'md5' ... artifacts=[]
=== missing artifact.name === rc=5 ... FAIL: ... registers no downloadable artifact ... artifacts=[]
```

Rust:

```
$ CARGO_TARGET_DIR=/tmp/abe-qa-rust-target cargo test -p abe-core toolpin --locked
running 6 tests ... 6 passed; 0 failed
$ CARGO_TARGET_DIR=/tmp/abe-qa-rust-target cargo test -p abe-formal-tla -p abe-formal-alloy --locked
... test result: ok. 14 passed; 0 failed (abe-formal-tla unit/integration)
... test result: ok. 3 passed; 0 failed (tlc_integration; 2 print "skipping: ABE_TLA_JAR not set")
... test result: ok. 4 passed; 0 failed (abe-formal-alloy tool_pin)
```

The TLA/Alloy integration tests are not exercising the real JARs locally because no JDK is installed and `ABE_TLA_JAR`/`ABE_ALLOY_JAR` are unset; they print `skipping: ...` and pass trivially. CI has a guard (`ci.yml:332-336,393-397`) that fails when the JAR env/file is missing, so this is a local-only limitation, not a CI pass-by-skip. Real TLC/Alloy model-check execution is NOT_APPLICABLE in this environment (no JDK); the digests and the CI wiring were verified instead.

GitHub CI evidence: run `49845277781` (head `e3bb579579`, an ancestor of current HEAD) shows `TLA+ Model Check (TLC)` success (16:23:17–16:23:45Z), `Alloy Model Check (Analyzer)` success (16:23:17–16:23:57Z), `Mutation Testing (Deep)` success (16:23:16–16:39:59Z) and `Gate Self-Tests` success. The only failed job in that run is `Format / Lint / Build / Test` (16:23:17–16:24:16Z), unrelated to the F02/F09 paths; `Quality Gate (Deep)` (workspace tests) succeeded. An earlier run `49816180411` (head `077260b`) had TLA/Alloy formal-job failures (24s/34s) but the later `e3bb579` run had them green, so those look transient/flaky rather than digest failures. All relevant F02/F09 files are identical between `e3bb579` and current HEAD `823ba42` (empty diff); the only `ci.yml` delta is `9a8314e`'s pinned `actions/setup-java` SHA and workflow-level `permissions`, which do not affect the download/verify logic. Job logs were not retrievable (GitHub API `/logs` returned HTTP 403), so the cause of the unrelated `Format / Lint / Build / Test` failure and the earlier formal-job failures is not established. This is an evidence gap, not a proven digest failure: the local pins match the real JARs.

## 6. Risks and gaps

- **F09 supply chain (P1/P2):** Alloy can be installed without a pinned digest and the installer leaves the unverified JAR in place; TLA lock uses SHA-1. The CI path is SHA-256 and verified, but the local/install path and the register record do not meet the stated SHA-256 criterion.
- **F02 gate robustness (P3):** `success` ignored; timeouts counted as killed (`mutation_gate.py:76,320`); critical detection is filename-keyword heuristic (`:292-300`); no test for the CI job's `mkdir`/report path beyond the workflow YAML gate. None are blockers for the observed real run.
- **Coverage gaps (P2):** no installer/lock tests; the digest test does not cover the lock files.
- **Not exercised:** full three-file CI mutation job; real TLC/Alloy execution (no JDK); a GitHub run for the exact current HEAD `823ba42` (latest run `e3bb579` is an ancestor with identical reviewed files; only the `ci.yml` setup-java pin differs); GitHub job logs (403); cause of the unrelated `Format / Lint / Build / Test` failure and the earlier formal-job failures.
- **Regression risk:** fixing the installer null branch must not break the documented "exit 3, print observed digest, do not install" behavior; adding SHA-256 to the TLA lock must not break `toolpin.validate()` (it accepts sha1/sha256/sha512). The register correction must not change F02/F09 statuses away from `IMPLEMENTED`/待重新验证 before remediation is verified.

## 7. Remediation requirements (for the implementer/PM; not fixed by this review)

### F09 (blocking)

1. `tools/alloy/tool.lock.json:10-14`: set `artifact.checksum` to `{algorithm: "sha256", value: "6b8c1cb5bc93bedfc7c61435c4e1ab6e688a242dc702a394628d9a9801edb78d", source: "<provenance: official release/v6.2.0 or the maintainer-verified download>"}`. Confirm the provenance before recording (the digest was observed from the official release URL in this review).
2. `tools/tla/tool.lock.json:12-16`: switch `artifact.checksum.algorithm` to `"sha256"` with `value: "936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88"`; keep the SHA-1 value in the `source`/note if historical traceability is required.
3. `tools/scripts/install-tool.sh:100-106`: do **not** `mv` the `.part` into the install path when the checksum is null/empty; remove it (or keep it in a clearly untrusted temp name) and exit 3. Keep printing the observed digest. Update the header/README if the behavior wording changes.
4. Add `scripts/tests/test_install_tool.py` (or extend the suite) covering: real Alloy lock → rc=3 and no artifact; null/empty checksum → rc=3 and no artifact; wrong SHA-1/SHA-256 → rc=4 and no artifact; malformed JSON → rc=5; unsupported algorithm → rc=5; missing `artifact.name` → rc=5; valid TLA lock (after step 2) → rc=0. Add a static assertion that both lock entries are SHA-256 with 64-hex values.
5. `docs/architecture/assurance-gaps.md:182`: correct the anchor to include `ci.yml:310-321,371-382` (SHA-256 pins) and state the lock reality (TLA SHA-256 after step 2; Alloy SHA-256 after step 1); note the CI path vs local-install path. `:175` should also anchor `ci.yml:627-657`.
6. Re-run: `python3 scripts/tests/test_formal_tool_digests.py`, the new installer tests, `cargo test -p abe-core toolpin --locked`, `python3 -m unittest discover -s scripts/tests`, and a CI run of `formal-tla`/`formal-alloy` on the fix commit. Re-review this task afterward.

### F02 (non-blocking / optional)

1. No blocking findings. Optionally: decide/document the `success` flag policy (QA-005), add the `ci.yml:627-657` anchor to the register row (QA-003), and consider uploading a JAR/digest manifest for formal evidence (QA-006).
2. Re-run only if the optional changes touch the gate or CI: the real cargo-mutants command above, `test_mutation_gate.py`, the 26-case adversarial suite, and the Python suite.

## 8. Conclusion

- `AUD5-F02`: PASS on the gate implementation, fail-closed behavior, real cargo-mutants 27.1.0 parsing, CI wiring, and the broader Python suite. No P0/P1/P2 findings; P3 hardening/documentation nits only.
- `AUD5-F09`: FAIL against the task's stated criteria. The CI download path is correctly SHA-256-pinned and verified before execution and the pins match the real JARs, but the lock entries are not SHA-256 (TLA SHA-1, Alloy null), the installer leaves an unverified Alloy JAR in place while exiting 3, the register anchor is inaccurate, and installer/lock behavior is untested. Remediation items 1-6 in §7 are required before this review can pass.
- The review is read-only; no findings were fixed. A remediation child task has been created for F09 (and any F02 optional work can be folded in or skipped by the PM).