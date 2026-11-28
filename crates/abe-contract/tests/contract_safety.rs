//! Runtime Contract 安全不变式测试。
//!
//! ABE-ENG-001 §11：Contract 不得包含密钥或 Capability Token。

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
        "正常契约不得包含密钥标记"
    );
}

#[test]
fn contract_with_secret_is_detected() {
    let mut json = minimal_contract_json();
    // 注入到会被序列化保留的字段（`mapping_manifest_ref` 是自由文本引用）
    json["mapping_manifest_ref"] =
        serde_json::json!("generated/manifests/-----BEGIN PRIVATE KEY-----.json");
    let contract: RuntimeContract = serde_json::from_value(json).expect("contract parses");
    let found = contract.contains_forbidden_secrets();
    assert!(
        !found.is_empty(),
        "携带密钥标记的契约必须被检出（fail-closed）"
    );
}

#[test]
fn contract_with_bearer_token_is_detected() {
    let mut json = minimal_contract_json();
    json["behavior_profile_id"] = serde_json::json!("BP-01; Authorization: Bearer abc123");
    let contract: RuntimeContract = serde_json::from_value(json).expect("contract parses");
    assert!(
        !contract.contains_forbidden_secrets().is_empty(),
        "携带 bearer token 的契约必须被检出"
    );
}

#[test]
fn unknown_fields_are_ignored_not_silently_retained() {
    // 反序列化时未知字段被丢弃，因此**不会**进入序列化后的契约内容。
    // 这降低了未知字段夹带密钥的风险，但不是安全边界本身：
    // 真正的边界是 `contains_forbidden_secrets` 对已知字段的扫描。
    let mut json = minimal_contract_json();
    json["unknown_field"] = serde_json::json!("-----BEGIN PRIVATE KEY-----");
    let contract: RuntimeContract = serde_json::from_value(json).expect("contract parses");
    assert!(
        contract.contains_forbidden_secrets().is_empty(),
        "未知字段不进入契约内容"
    );
}
