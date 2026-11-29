//! Runtime Contract safety invariant tests.
//!
//! ABE-ENG-001 §11: a Contract must not contain secrets or Capability Tokens.

use abe_contract::RuntimeContract;

fn minimal_contract_json() -> serde_json::Value {
    serde_json::json!({
        "contract_id": "contract:test",
        "contract_version": "0.1.0",
        "source_ir_id": "pkg:test",
        "source_ir_digest": "0000000000000000000000000000000000000000000000000000000000000000",
        "behavior_profile_id": "BP-01",
        "profile_version": "0.1.0",
        "runtime_compatibility": {
            "runtime_id": "reference",
            "min_contract_version": "0.1.0",
            "max_contract_version": "0.1.0",
            "enforced_features": []
        },
        "mapping_manifest_ref": "generated/manifests/test.json"
    })
}

#[test]
fn clean_contract_has_no_forbidden_secrets() {
    let contract: RuntimeContract =
        serde_json::from_value(minimal_contract_json()).expect("contract parses");
    assert!(
        contract.contains_forbidden_secrets().is_empty(),
        "A normal contract must not contain secret markers"
    );
}

#[test]
fn contract_with_secret_is_detected() {
    let mut json = minimal_contract_json();
    // Injected into a field that survives serialization (`mapping_manifest_ref` is a free-form text reference)
    json["mapping_manifest_ref"] =
        serde_json::json!("generated/manifests/-----BEGIN PRIVATE KEY-----.json");
    let contract: RuntimeContract = serde_json::from_value(json).expect("contract parses");
    let found = contract.contains_forbidden_secrets();
    assert!(
        !found.is_empty(),
        "A contract carrying a secret marker must be detected (fail-closed)"
    );
}

#[test]
fn contract_with_bearer_token_is_detected() {
    let mut json = minimal_contract_json();
    json["behavior_profile_id"] = serde_json::json!("BP-01; Authorization: Bearer abc123");
    let contract: RuntimeContract = serde_json::from_value(json).expect("contract parses");
    assert!(
        !contract.contains_forbidden_secrets().is_empty(),
        "A contract carrying a bearer token must be detected"
    );
}

#[test]
fn unknown_fields_are_ignored_not_silently_retained() {
    // Unknown fields are dropped during deserialization, so they **do not** enter the serialized contract content.
    // This reduces the risk of smuggling secrets in unknown fields, but it is not the security boundary itself:
    // the real boundary is the `contains_forbidden_secrets` scan over known fields.
    let mut json = minimal_contract_json();
    json["unknown_field"] = serde_json::json!("-----BEGIN PRIVATE KEY-----");
    let contract: RuntimeContract = serde_json::from_value(json).expect("contract parses");
    assert!(
        contract.contains_forbidden_secrets().is_empty(),
        "Unknown fields do not enter the contract content"
    );
}
