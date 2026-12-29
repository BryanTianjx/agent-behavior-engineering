# ABE-REV-016 Implementation R1.0 — Consumer-side cryptographic evidence verification

Status: **Implemented locally; CI not run (no push yet); independent review pending.**
Baseline: `main` before this change (see commit recorded in the release note).

## 1. Problem

`TrustPolicy::effective_trust_at` treated producer-controlled metadata
(`signature_valid`, `signature_verified_by`, `signature_verification_method`) as
proof. A producer could assert those fields without a consumer-side check, so
trust elevation was not backed by a real signature, key anchor, revocation or
expiry decision. Issue #47 required independent consumer-side verification,
key resolution, revocation/expiry, signed metadata coverage, and fail-closed
negative cases.

## 2. What is implemented

New crate module: `crates/abe-evidence/src/verification.rs`.

- **Ed25519 signature over a canonical claim** (`SignedClaim`). The claim covers
  all metadata the consumer relies on: evidence ID, type, producer, producer
  kind, execution/attempt/tool-call IDs, behavior refs, observed timestamp,
  correlation ID, source ref, integrity digest, payload media type/ref, and the
  signing key ID/version/algorithm. It excludes consumer-derived fields
  (`authenticated`, `signature_valid`, `signature_verified_by`,
  `signature_verification_method`, `consumer_verified`, `effective_trust_level`),
  so a producer cannot self-certify them.
- **Trust anchor ring** (`TrustRing` / `TrustAnchor`): local JSON configuration
  with key ID, version, algorithm, hex public key, optional RFC 3339 expiry, and
  revocation flag. The ring is not producer input.
- **Key checks**: exact ID/version, Ed25519 only, revoked check, full RFC 3339
  expiry against an injected verification clock (malformed expiry = expired /
  fail closed), and unknown-key/version-mismatch failures.
- **Payload integrity**: when payload bytes are supplied, the envelope SHA-256
  digest is recomputed and compared before the signature is trusted.
- **Replay**: in-memory evidence-ID cache with a 24h TTL; a second verification
  of the same ID is rejected.
- **Receipt** (`VerificationReceipt`): consumer-issued evidence ID, key ID/
  version, algorithm, verifier ID, verification time (unix), trust level,
  whether payload integrity was checked, and SHA-256 over the canonical claim.
- **Producer helper** (`sign_envelope`): signs the canonical claim and fills a
  producer identity with the key ID/version/algorithm; the consumer's verified
  identity replaces it with `authenticated=true`, `signature_valid=true`,
  verifier provenance, and method.

Production wiring:

- `GET/POST /v1/evidence/verify` (POST) in `crates/abe-api/src/routes.rs`.
  Request: `{ "envelope": {...}, "payload": "optional utf-8 bytes" }`.
  Response: 200 with `verified`, `consumer_verified`, `trust_level`, and the
  receipt; 422 with a stable `code` (`invalid_signature`, `key_revoked`,
  `key_expired`, `unknown_key`, `key_version_mismatch`, `replay`,
  `integrity_mismatch`, etc.) on failure; 503 when no verifier is configured.
- API state carries an optional `Verifier` (`ApiState::with_verifier`).
- CLI `abe serve` loads `ABE_TRUST_KEYS` (path to the ring JSON) and installs
  the verifier. If the variable is set but invalid, startup fails closed. If it
  is unset, the endpoint returns 503 rather than falling back to producer
  assertions.
- **2026-12-29 更新（ABE-AUD-007 / ABE-N02）**：验证服务不再使用内存 ReplayGuard。
  `abe serve` 必须同时给出信任环与**持久化** ReplayGuard 数据库
  （`--replay-db <path>` 或 `ABE_REPLAY_DB`）；缺数据库、缺信任环、或数据库打不开，
  一律**拒绝启动**（不静默降级为进程内内存 guard）。装配逻辑见
  `crates/abe-cli/src/main.rs::build_verifier`。

## 3. Tests

`crates/abe-evidence/src/verification.rs` (new):

- valid signature verifies and elevates trust (ExternalSystem /
  ExternalConfirmation / Verified → `externally_confirmed`), receipt fields,
  consumer-derived identity provenance;
- tampered metadata, tampered signature, wrong public key, wrong key version,
  unknown key, revoked key, expired key, malformed expiry, unsupported
  algorithm, replay, payload mismatch, missing signature, producer-asserted
  flags without a real signature, malformed trust ring, and missing identity
  all fail closed.

`crates/abe-api/tests/integration.rs` (new): the real HTTP endpoint accepts a
signed envelope with payload and returns 200 + receipt, and rejects a tampered
producer with 422 `invalid_signature`.

Local evidence (before push/CI):

- `cargo test -p abe-evidence`: 61 passed (14 new verifier tests).
- `cargo test -p abe-api`: 15 lib + 17 integration passed (1 new endpoint test).
- `cargo test --workspace`: exit 0, all suites green.
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0.
- `cargo fmt --all --check`: clean.

## 4. Residual risks / scope boundaries

- **Replay store is per-process/in-memory** with a 24h TTL. Multi-instance
  deployments need a shared replay store; this R1 does not claim durable
  cross-process replay protection.
- **Key distribution/rotation/HSM** is out of scope; the ring is a file/JSON
  configuration. Production should use an approved key manager and restrict
  read access.
- **Revocation is immediate and flag-based**; R1 does not implement
  revocation-list timestamps, CRL/OCSP, or historical validity windows.
- **Ed25519 only**; unsupported algorithms fail closed. Algorithm agility is a
  future increment.
- **Payload is optional** in the API request. Without it, the receipt says
  `integrity_verified: false`; metadata authenticity is still verified, but
  payload digest coverage is not. Conformance/ingest paths that have payloads
  should pass them.
- **The old metadata-only `TrustPolicy::effective_trust_at` remains for
  compatibility/tests.** It is not used by `/v1/evidence/verify` or the
  `Verifier`; production trust elevation must go through the verifier. This
  R1 does not delete the legacy function.
- **The conformance endpoint (`/v1/conformance/checks`) remains a consumer
  that does not verify producer signatures** (it clears client trust claims);
  ingest/verification pipelines should call `/v1/evidence/verify` first.
- Clock trust: the verifier uses the process/system clock unless a caller passes
  an explicit `now`; deploy a trusted clock/NTP.
- No mTLS or transport security is added here; the API's existing bearer-token
  and network-binding controls remain separate.

## 5. Close conditions / next steps

1. Push this change and run CI (including the affected Format/Lint/Build/Test,
   Gate Self-Tests, and any API/evidence jobs); record run URL/commit SHA.
2. Independent review of the canonical claim coverage, key-ring trust boundary,
   replay semantics, and the legacy metadata-only path.
3. Decide whether to delete/deprecate the legacy metadata-only trust function
   and whether to add durable replay/key-manager integration in R1.1.
4. If the audit baseline needs it, update the REV-016 row and link this document;
   issue #47 was previously closed on metadata checks, so this implementation
   supersedes that closure substantively.