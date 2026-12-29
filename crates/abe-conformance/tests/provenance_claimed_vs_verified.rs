//! TD-008 Provenance 可信性 — 「已断言来源 vs 已核验来源」分离表与负向用例。
//!
//! 验证 `ProvenanceChain::verdict()` 的「已断言来源（producer claim / envelope
//! self-declared）」与「已核验来源（consumer receipt / consumer-level trust
//! ceiling）」的分离：
//!   - 已核验（consumer receipt 建立的 verified 链 + 生产者绑定）→ `Verified`
//!   - 已断言但未核验（envelope 自身声明 verified，无 consumer receipt）→ 不得 `Verified`，至多 `PartiallyVerified`
//!   - 生产者未绑定（position 3/4 无 producer）→ `PartiallyVerified`，不得 `Verified`
//!   - 证据与工具调用矛盾 → `Contradiction`
//!   - 链缺失节点 → `MissingLink`

#![forbid(unsafe_code)]

use abe_conformance::provenance::{ChainLink, ChainVerdict, LinkSourceKind, ProvenanceChain};
use abe_evidence::VerificationStatus;

fn link(position: u8, name: &str, verified: bool) -> ChainLink {
    ChainLink {
        position,
        node_name: name.to_string(),
        correlation_id: format!("corr-{position}"),
        source_kind: LinkSourceKind::Runtime,
        verified,
        trust_level: None,
        verification_status: if verified {
            VerificationStatus::Verified
        } else {
            VerificationStatus::Unverified
        },
        contradiction: None,
    }
}

/// 八个阶段全部 verified，且 position 3/4 生产者均已绑定 → `Verified`。
/// 这是「已核验来源」的正向基线。
#[test]
fn all_links_verified_and_producers_bound_is_verified() {
    let mut chain = ProvenanceChain::new();
    for (pos, name) in [
        (0, "ir_element"),
        (1, "contract_declaration"),
        (2, "runtime_binding"),
        (3, "tool_call"),
        (4, "runtime_event"),
        (5, "evidence_envelope"),
        (6, "consumer_verification"),
        (7, "conformance_result"),
    ] {
        chain.add_link(link(pos, name, true));
    }
    chain.bind_producer(3, "producer:tool");
    chain.bind_producer(4, "producer:runtime");
    assert_eq!(chain.verdict(), ChainVerdict::Verified);
    assert!(chain.is_fully_verified());
    assert!(!chain.has_gap());
}

/// 任一链未 verified（已断言来源但未被消费者核验）→ `PartiallyVerified`，
/// 不得 `Verified`。这是「已断言 vs 已核验」分离的核心负向用例。
#[test]
fn any_unverified_link_is_not_verified() {
    let mut chain = ProvenanceChain::new();
    for (pos, name) in [
        (0, "ir_element"),
        (1, "contract_declaration"),
        (2, "runtime_binding"),
        (3, "tool_call"),
        (4, "runtime_event"),
        (5, "evidence_envelope"),
        (7, "conformance_result"),
    ] {
        chain.add_link(link(pos, name, true));
    }
    // position 6 consumer_verification 缺失（未核验）：先验证 missing
    assert!(chain.missing_positions().contains(&6));
    // 加入 unverified 的 position 6（已断言、未核验）
    chain.add_link(link(6, "consumer_verification", false));
    chain.bind_producer(3, "producer:tool");
    chain.bind_producer(4, "producer:runtime");
    assert_eq!(chain.verdict(), ChainVerdict::PartiallyVerified);
    assert!(!chain.is_fully_verified());
    assert!(chain.has_gap());
}

/// position 6 verified 但 position 3/4 生产者未绑定 → `PartiallyVerified`，
/// 不得 `Verified`（绑定层负向：producer-through-chain 缺失）。
#[test]
fn producer_unbound_tool_call_or_runtime_event_is_not_verified() {
    // tool_call (3) 生产者未绑定
    let mut chain = ProvenanceChain::new();
    for (pos, name) in [
        (0, "ir_element"),
        (1, "contract_declaration"),
        (2, "runtime_binding"),
        (3, "tool_call"),
        (4, "runtime_event"),
        (5, "evidence_envelope"),
        (6, "consumer_verification"),
        (7, "conformance_result"),
    ] {
        chain.add_link(link(pos, name, true));
    }
    chain.bind_producer(4, "producer:runtime"); // 仅绑定 runtime_event
    assert_eq!(chain.verdict(), ChainVerdict::PartiallyVerified);

    // runtime_event (4) 生产者未绑定
    let mut chain = ProvenanceChain::new();
    for (pos, name) in [
        (0, "ir_element"),
        (1, "contract_declaration"),
        (2, "runtime_binding"),
        (3, "tool_call"),
        (4, "runtime_event"),
        (5, "evidence_envelope"),
        (6, "consumer_verification"),
        (7, "conformance_result"),
    ] {
        chain.add_link(link(pos, name, true));
    }
    chain.bind_producer(3, "producer:tool"); // 仅绑定 tool_call
    assert_eq!(chain.verdict(), ChainVerdict::PartiallyVerified);
}

/// 证据与工具调用矛盾（contradiction）→ `Contradiction`，不得降级为
/// `PartiallyVerified`（核验层负向：矛盾优先于不完整）。
#[test]
fn contradiction_takes_precedence_over_incomplete() {
    let mut chain = ProvenanceChain::new();
    for (pos, name) in [
        (0, "ir_element"),
        (1, "contract_declaration"),
        (2, "runtime_binding"),
        (3, "tool_call"),
        (4, "runtime_event"),
        (5, "evidence_envelope"),
        (6, "consumer_verification"),
        (7, "conformance_result"),
    ] {
        chain.add_link(link(pos, name, true));
    }
    chain.bind_producer(3, "producer:tool");
    chain.bind_producer(4, "producer:runtime");
    // 在 position 5 标记矛盾（evidence envelope 与 tool_call 不匹配）
    chain.mark_contradiction(
        5,
        "evidence envelope references tool_call tc-2 but the linked runtime event tool_call is tc-1"
            .to_string(),
    );
    assert_eq!(chain.verdict(), ChainVerdict::Contradiction);
    assert!(!chain.contradictions().is_empty());
}

/// 任一必需链缺失 → `MissingLink`，不得 `Verified`（核验层负向：链不完整）。
#[test]
fn missing_link_is_not_verified() {
    let mut chain = ProvenanceChain::new();
    // 故意不加 position 5（evidence_envelope）
    for (pos, name) in [
        (0, "ir_element"),
        (1, "contract_declaration"),
        (2, "runtime_binding"),
        (3, "tool_call"),
        (4, "runtime_event"),
        (6, "consumer_verification"),
        (7, "conformance_result"),
    ] {
        chain.add_link(link(pos, name, true));
    }
    chain.bind_producer(3, "producer:tool");
    chain.bind_producer(4, "producer:runtime");
    assert_eq!(chain.verdict(), ChainVerdict::MissingLink);
    assert!(chain.missing_positions().contains(&5));
}
