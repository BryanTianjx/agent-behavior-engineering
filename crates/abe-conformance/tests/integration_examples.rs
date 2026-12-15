//! Integration example acceptance tests (ABE-ENG-001 §7.2 Runtime Contract, §7.3 Evidence Envelope, §11 trust boundary).
//!
//! Goal: the integration examples under `integrations/` must **actually be accepted by ABE's own parsers**,
//! not merely "look like JSON".
//!
//! Maps one-to-one onto the E6 acceptance criteria:
//! 1. Each of the five integration directories has its own `README.md` / `events.example.json` / `evidence.example.json`
//!    (plus a `capability-declaration.md` and a payload directory, see `integrations/README.md`);
//! 2. Each README contains a `## capability-declaration` section;
//! 3. The examples parse successfully with `abe_conformance::RuntimeEvent` and `abe_evidence::EvidenceEnvelope`;
//! 4. Each example's `integrity_digest` matches the in-repo payload bytes (the digest is not fabricated),
//!    and the reference Runtime example is judged `CONFORMANT` under the given contract.
//!
//! Two further "must not masquerade" assertions:
//! - In the declaration, `enforced_features` and `declared_unenforced_features` do not overlap and exactly cover the feature vocabulary;
//! - A directory with no integration implementation (codex / hermes / claude / generic) must **not** declare any `enforced` feature.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use abe_conformance::{
    timeline, ConformanceEngine, ConformanceStatus, DirectoryPayloadRepository, PayloadRepository,
    RuntimeEvent,
};
use abe_contract::{RuntimeCompatibility, RuntimeContract};
use abe_core::{Digest, StableId};
use abe_evidence::{EvidenceEnvelope, TrustPolicy};

/// The five integration directories.
const INTEGRATION_DIRS: &[&str] = &["codex", "hermes", "claude", "generic", "runtime-contract"];

/// Directory -> the `runtime_id` in the declaration.
const RUNTIME_IDS: &[(&str, &str)] = &[
    ("codex", "codex"),
    ("hermes", "hermes"),
    ("claude", "claude"),
    ("generic", "my-runtime"),
    ("runtime-contract", "reference"),
];

/// Directories that have no integration implementation yet, and therefore must not declare any `enforced` feature.
const UNIMPLEMENTED_DIRS: &[&str] = &["codex", "hermes", "claude", "generic"];

/// The Contract Feature vocabulary (consistent with `integrations/README.md`).
///
/// When extending the vocabulary you must update both this constant and the docs, or the declaration fails the coverage check.
const FEATURE_UNIVERSE: &[&str] = &[
    "state_machine",
    "action_authorization",
    "capability_check",
    "retry_timeout_policies",
    "evidence_requirements",
    "prohibited_behaviors",
    "ir_traceability",
    "contract_integrity",
    "evidence_integrity",
    "trust_ceiling",
];

const CONTRACT_JSON: &str =
    include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn integration_dir(name: &str) -> PathBuf {
    repo_root().join("integrations").join(name)
}

fn read_integration_file(name: &str, file: &str) -> String {
    let path = integration_dir(name).join(file);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: failed to read {file}: {e}", path.display()))
}

/// Extracts the first ```json code block from the markdown.
fn first_json_block(markdown: &str) -> String {
    let mut in_block = false;
    let mut body: Vec<&str> = Vec::new();
    for line in markdown.lines() {
        if in_block {
            if line.trim_start().starts_with("```") {
                return body.join("\n");
            }
            body.push(line);
            continue;
        }
        if line.trim_start().starts_with("```json") {
            in_block = true;
        }
    }
    assert!(in_block, "the markdown has no ```json code block");
    panic!("the ```json code block is not closed");
}

fn shipped_contract() -> RuntimeContract {
    serde_json::from_str(CONTRACT_JSON).expect("the in-repo contract must parse")
}

#[test]
fn every_integration_dir_ships_the_required_assets() {
    for name in INTEGRATION_DIRS {
        let dir = integration_dir(name);
        assert!(
            dir.is_dir(),
            "{}: the integration directory must exist",
            dir.display()
        );
        for required in [
            "README.md",
            "events.example.json",
            "evidence.example.json",
            "capability-declaration.md",
        ] {
            let path = dir.join(required);
            assert!(
                path.is_file(),
                "{}: missing required file {required}",
                dir.display()
            );
            let size = std::fs::metadata(&path)
                .unwrap_or_else(|e| panic!("{}: failed to read metadata: {e}", path.display()))
                .len();
            assert!(size > 0, "{}: {required} must not be empty", path.display());
        }
        // Payload directory: the evidence digest must be recomputable over bytes, so the payload must ship in-repo.
        let payload_dir = dir.join("payload");
        assert!(
            payload_dir.is_dir(),
            "{}: missing payload/ directory (evidence digest cannot be recomputed)",
            dir.display()
        );
        let payload_count = std::fs::read_dir(&payload_dir)
            .unwrap_or_else(|e| panic!("{}: failed to read directory: {e}", payload_dir.display()))
            .count();
        assert!(
            payload_count > 0,
            "{}: payload/ is empty",
            payload_dir.display()
        );
    }
}

/// Acceptance criterion 2: every README must have a capability-declaration section.
#[test]
fn readmes_declare_the_capability_section() {
    for name in INTEGRATION_DIRS {
        let readme = read_integration_file(name, "README.md");
        assert!(
            readme.contains("## capability-declaration"),
            "integrations/{name}/README.md is missing the `## capability-declaration` section"
        );
        // The section must actually mention the enforced/unenforced distinction, not just have a heading.
        assert!(
            readme.contains("enforced_features") || readme.contains("enforced"),
            "the capability-declaration section of integrations/{name}/README.md does not declare enforced features"
        );
    }
}

/// Acceptance criterion 3: all five examples (events + evidence) are accepted by ABE's own parsers.
#[test]
fn samples_parse_with_abe_parsers() {
    for name in INTEGRATION_DIRS {
        let raw_events = read_integration_file(name, "events.example.json");
        let events: Vec<abe_conformance::RuntimeEvent> = serde_json::from_str(&raw_events)
            .unwrap_or_else(|e| {
                panic!("integrations/{name}/events.example.json failed to parse: {e}")
            });
        assert!(
            !events.is_empty(),
            "integrations/{name}/events.example.json must not be an empty array"
        );

        let raw_evidence = read_integration_file(name, "evidence.example.json");
        let evidence: Vec<abe_evidence::EvidenceEnvelope> = serde_json::from_str(&raw_evidence)
            .unwrap_or_else(|e| {
                panic!("integrations/{name}/evidence.example.json failed to parse: {e}")
            });
        assert!(
            !evidence.is_empty(),
            "integrations/{name}/evidence.example.json must not be an empty array"
        );
    }
}

/// The identifiers in the examples must actually be valid: deserialization does not validate `StableId`, so this re-checks them explicitly.
#[test]
fn sample_identifiers_are_valid_stable_ids() {
    for name in INTEGRATION_DIRS {
        let events = load_events(name);
        let evidence = load_evidence(name);

        for event in &events {
            check_stable_id(name, "event.event_id", event.event_id.as_str());
            check_stable_id(name, "event.execution_id", event.execution_id.as_str());
            for (field, value) in [
                ("event.attempt_id", event.attempt_id.as_ref()),
                ("event.tool_call_id", event.tool_call_id.as_ref()),
                ("event.action_id", event.action_id.as_ref()),
                ("event.source_state", event.source_state.as_ref()),
                ("event.target_state", event.target_state.as_ref()),
            ] {
                if let Some(value) = value {
                    check_stable_id(name, field, value.as_str());
                }
            }
        }

        for envelope in &evidence {
            check_stable_id(name, "evidence.evidence_id", envelope.evidence_id.as_str());
            check_stable_id(
                name,
                "evidence.execution_id",
                envelope.execution_id.as_str(),
            );
            assert!(
                !envelope.producer.trim().is_empty(),
                "integrations/{name}: evidence `{}` has an empty producer",
                envelope.evidence_id
            );
            assert!(
                !envelope.source_ref.trim().is_empty(),
                "integrations/{name}: evidence `{}` has an empty source_ref",
                envelope.evidence_id
            );
        }
    }
}

/// Timestamps must be parseable RFC 3339 UTC -- otherwise the temporal order cannot be established (`ABE-CONF-013`).
#[test]
fn sample_timestamps_are_rfc3339() {
    for name in INTEGRATION_DIRS {
        let events = load_events(name);
        let evidence = load_evidence(name);

        for event in &events {
            assert!(
                timeline::parse_rfc3339_utc(&event.observed_at).is_some(),
                "integrations/{name}: event `{}` timestamp `{}` is not parseable",
                event.event_id,
                event.observed_at
            );
            assert!(
                !event.behavior_element_refs.is_empty(),
                "integrations/{name}: event `{}` is not linked to any IR element (which causes PARTIAL)",
                event.event_id
            );
        }
        for envelope in &evidence {
            assert!(
                timeline::parse_rfc3339_utc(&envelope.observed_at).is_some(),
                "integrations/{name}: evidence `{}` timestamp `{}` is not parseable",
                envelope.evidence_id,
                envelope.observed_at
            );
        }

        // Event declaration order must match temporal order (out-of-order is judged PARTIAL).
        let mut previous: Option<i64> = None;
        for event in &events {
            let observed_at = timeline::parse_rfc3339_utc(&event.observed_at)
                .expect("already asserted parseable above");
            if let Some(previous) = previous {
                assert!(
                    observed_at >= previous,
                    "integrations/{name}: example event order is inconsistent with temporal order (`{}` is earlier than the previous one)",
                    event.event_id
                );
            }
            previous = Some(observed_at);
        }
    }
}

/// The evidence digest must match the in-repo payload bytes -- this keeps "fabricated digests" out.
#[test]
fn evidence_digests_match_shipped_payloads() {
    for name in INTEGRATION_DIRS {
        let dir = integration_dir(name);
        let repository = DirectoryPayloadRepository::new(&dir);
        let evidence = load_evidence(name);

        for envelope in &evidence {
            let payload = repository
                .payload(&envelope.payload_ref)
                .unwrap_or_else(|| {
                    panic!(
                        "integrations/{name}: payload `{}` of evidence `{}` is unavailable",
                        envelope.evidence_id, envelope.payload_ref
                    )
                });
            assert_eq!(
                Digest::of_bytes(&payload),
                envelope.integrity_digest,
                "integrations/{name}: the integrity_digest of evidence `{}` does not match payload `{}`",
                envelope.evidence_id,
                envelope.payload_ref
            );
        }
    }
}

/// An example must not self-certify a higher trust level (§11 / `ABE-CONF-017`).
#[test]
fn samples_do_not_escalate_trust() {
    for name in INTEGRATION_DIRS {
        for envelope in load_evidence(name) {
            assert!(
                !TrustPolicy::is_trust_escalation(&envelope),
                "integrations/{name}: evidence `{}` declares trust_level `{}` above the policy upper bound -- the example itself is forged",
                envelope.evidence_id,
                envelope.trust_level.as_str()
            );
        }
    }
}

/// The declaration must parse and exactly cover the ten Contract Features (no overlap, no omission).
#[test]
fn capability_declarations_cover_the_feature_universe() {
    let universe: BTreeSet<&str> = FEATURE_UNIVERSE.iter().copied().collect();
    assert_eq!(
        universe.len(),
        10,
        "the feature vocabulary must have exactly ten items"
    );

    for (name, expected_runtime_id) in RUNTIME_IDS {
        let markdown = read_integration_file(name, "capability-declaration.md");
        let json = first_json_block(&markdown);
        let declaration: RuntimeCompatibility = serde_json::from_str(&json).unwrap_or_else(|e| {
            panic!("the declaration in integrations/{name}/capability-declaration.md failed to parse: {e}")
        });

        assert_eq!(
            declaration.runtime_id, *expected_runtime_id,
            "integrations/{name}: runtime_id is inconsistent with the directory convention"
        );
        assert!(
            declaration.min_contract_version <= declaration.max_contract_version,
            "integrations/{name}: the contract version range lower bound exceeds the upper bound"
        );

        let enforced: BTreeSet<&str> = declaration
            .enforced_features
            .iter()
            .map(String::as_str)
            .collect();
        let unenforced: BTreeSet<&str> = declaration
            .declared_unenforced_features
            .iter()
            .map(String::as_str)
            .collect();

        let overlap: Vec<&&str> = enforced.intersection(&unenforced).collect();
        assert!(
            overlap.is_empty(),
            "integrations/{name}: a feature appears in both enforced and unenforced: {overlap:?}"
        );

        let union: BTreeSet<&str> = enforced.union(&unenforced).copied().collect();
        assert_eq!(
            union,
            universe,
            "integrations/{name}: the declaration does not exactly cover the Contract Feature vocabulary (missing: {:?}, extra: {:?})",
            universe.difference(&union).collect::<Vec<_>>(),
            union.difference(&universe).collect::<Vec<_>>()
        );
    }
}

/// A directory with no integration implementation must not declare any `enforced` feature (§7.2 "unimplemented must not masquerade as executed").
#[test]
fn unimplemented_integrations_claim_nothing_enforced() {
    for name in UNIMPLEMENTED_DIRS {
        let markdown = read_integration_file(name, "capability-declaration.md");
        let declaration: RuntimeCompatibility = serde_json::from_str(&first_json_block(&markdown))
            .unwrap_or_else(|e| panic!("integrations/{name}: declaration failed to parse: {e}"));
        assert!(
            declaration.enforced_features.is_empty(),
            "integrations/{name}: no integration implementation yet it declares enforced features {:?}",
            declaration.enforced_features
        );
    }
}

/// The reference Runtime's declaration must match the `runtime_compatibility` in the in-repo contract (the same fact).
#[test]
fn reference_declaration_matches_generated_contract() {
    let markdown = read_integration_file("runtime-contract", "capability-declaration.md");
    let declaration: RuntimeCompatibility = serde_json::from_str(&first_json_block(&markdown))
        .expect("the reference declaration must parse");
    let contract = shipped_contract();

    assert_eq!(
        declaration.runtime_id, contract.runtime_compatibility.runtime_id,
        "the reference declaration's runtime_id does not match the generated contract"
    );
    let declared: BTreeSet<&str> = declaration
        .enforced_features
        .iter()
        .map(String::as_str)
        .collect();
    let shipped: BTreeSet<&str> = contract
        .runtime_compatibility
        .enforced_features
        .iter()
        .map(String::as_str)
        .collect();
    assert_eq!(
        declared, shipped,
        "the reference declaration and the generated contract disagree on which features are enforced"
    );
    assert!(
        !shipped.is_empty(),
        "the reference Runtime should at least declare state_machine / action_authorization / capability_check"
    );
}

/// The reference Runtime's example must be judged `CONFORMANT` under the in-repo contract (with payload-recomputed digests).
#[test]
fn reference_sample_is_conformant_with_payloads() {
    let contract = shipped_contract();
    let events = load_events("runtime-contract");
    let mut evidence = load_evidence("runtime-contract");
    verify_consumer_evidence(&mut evidence);
    let repository = DirectoryPayloadRepository::new(integration_dir("runtime-contract"));

    let report =
        ConformanceEngine::new().check_with_payloads(&contract, &events, &evidence, &repository);

    assert!(
        report.violations.is_empty(),
        "the reference example has violations: {:?}",
        report.violations
    );
    assert_eq!(
        report.status,
        ConformanceStatus::Conforming,
        "the reference example should be CONFORMANT, actual {:?}, diagnostics: {:?}",
        report.status,
        report.diagnostics
    );
    assert!(
        report
            .assurance_note
            .as_deref()
            .is_some_and(|note| !note.contains("NOT re-verified")),
        "when a payload store is provided, the assurance_note should not claim the digest was not recomputed: {:?}",
        report.assurance_note
    );
    assert_eq!(report.checked_events, events.len());
    assert_eq!(report.checked_evidence, evidence.len());
}

fn load_events(name: &str) -> Vec<RuntimeEvent> {
    let raw = read_integration_file(name, "events.example.json");
    serde_json::from_str(&raw)
        .unwrap_or_else(|e| panic!("integrations/{name}: events failed to parse: {e}"))
}

fn load_evidence(name: &str) -> Vec<EvidenceEnvelope> {
    let raw = read_integration_file(name, "evidence.example.json");
    serde_json::from_str(&raw)
        .unwrap_or_else(|e| panic!("integrations/{name}: evidence failed to parse: {e}"))
}

/// Marks the reference example's evidence as consumer-verified with the consumer's effective
/// trust level; the JSON fixture carries producer claims, not consumer verification.
fn verify_consumer_evidence(evidence: &mut [EvidenceEnvelope]) {
    for envelope in evidence {
        envelope.consumer_verified = true;
        envelope.effective_trust_level = Some(envelope.trust_level);
    }
}

fn check_stable_id(dir: &str, field: &str, value: &str) {
    StableId::new(value).unwrap_or_else(|e| {
        panic!("integrations/{dir}: {field} = `{value}` is not a valid StableId: {e}")
    });
}
