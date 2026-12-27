//! Provenance chain from IR element to conformance result (ABE-AUD-003 R1.0, AUD3-F14 / Issue #57).
//!
//! The chain tracks eight links, each carrying a stable correlation ID that ties it to the
//! previous link:
//!
//! ```text
//!   IR Element → Contract Declaration → Runtime Binding → ToolCall → Runtime Event →
//!   Evidence Envelope → Consumer Verification → Conformance Result
//! ```
//!
//! Each link is tagged with its source kind (Adapter observation vs Runtime self-assertion)
//! and whether the consumer has independently verified it.
//!
//! Key rule (ABE-ENG-001 §11, §14): the chain can only be `Verified` when every link is
//! present and independently verified by the consumer. A missing link, an unbound producer or
//! a contradiction means the chain is **not closed** and it never reports `Verified`.
//! How that affects the conformance *status* is decided by the report layer (ADR-009 decision
//! 7): only an explicit contradiction downgrades the status to at most `PARTIAL`; a merely
//! incomplete chain is a diagnostic + assurance note. Adapter observations are treated as
//! external claims and do not elevate trust beyond what `TrustPolicy` permits.

use abe_contract::RuntimeContract;
use abe_evidence::{EvidenceEnvelope, TrustLevel, VerificationReceipt, VerificationStatus};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::events::RuntimeEvent;

/// A link in the provenance chain.
///
/// `position` runs 0..=7:
/// - 0: IR element
/// - 1: Contract declaration
/// - 2: Runtime binding
/// - 3: ToolCall
/// - 4: Runtime Event
/// - 5: Evidence Envelope
/// - 6: Consumer Verification
/// - 7: Conformance Result
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChainLink {
    /// Position in the chain (0 = IR element, 7 = conformance result).
    pub position: u8,
    /// Human-readable name of this chain node.
    pub node_name: String,
    /// Correlation ID that ties this link to the previous link's identifier.
    ///
    /// Examples: an IR element id, a contract action id, a `tool_call_id`, an
    /// `event_id`, an `evidence_id`, a verification reference, or a report id.
    pub correlation_id: String,
    /// Whether this link was produced by an external adapter (codex, hermes, claude,
    /// generic) or by the ABE reference runtime itself.
    pub source_kind: LinkSourceKind,
    /// Whether the consumer has independently verified this link.
    ///
    /// A link produced by an adapter that the consumer has not verified is treated
    /// as unverified — it cannot elevate the chain verdict above `Partial`.
    pub verified: bool,
    /// Trust level established at this link (if any).
    pub trust_level: Option<TrustLevel>,
    /// Verification status recorded at this link.
    pub verification_status: VerificationStatus,
    /// If this link contradicts the previous link, a description of the contradiction.
    ///
    /// A contradiction means the chain is broken — e.g. a tool_call_id in the
    /// evidence envelope does not match any tool_call_id in the runtime events.
    pub contradiction: Option<String>,
}

/// Whether a chain link was produced by an external adapter or by the runtime itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkSourceKind {
    /// An external adapter/integration (codex, hermes, claude, generic).
    ///
    /// Adapter observations are external claims; they are subject to the same
    /// trust boundaries as any producer outside the ABE trust boundary.
    Adapter,
    /// The ABE reference runtime itself.
    ///
    /// Runtime self-assertions are produced inside the trust boundary and can be
    /// independently verified by the consumer.
    Runtime,
}

/// The verdict for the provenance chain itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChainVerdict {
    /// All eight links are present and independently verified by the consumer.
    Verified,
    /// All links are present but at least one is not independently verified.
    PartiallyVerified,
    /// At least one required link is missing from the chain.
    MissingLink,
    /// At least one link contradicts its predecessor — the chain is broken.
    Contradiction,
}

/// The provenance chain — an ordered list of links from IR element to conformance result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvenanceChain {
    links: Vec<ChainLink>,
    /// Producer bound per node position (AUD3-F14 producer-through-chain).
    #[serde(default)]
    producers: HashMap<u8, String>,
}

impl Default for ProvenanceChain {
    fn default() -> Self {
        Self::new()
    }
}

/// The stable identifiers of the eight provenance stages plus the producing
/// sources for the `tool_call` (3) and `runtime_event` (4) nodes.
///
/// Used by [`ProvenanceChain::from_runtime_stages`] to build a full chain from
/// runtime execution data (AUD3-F14 producer-through-chain).
#[derive(Clone, Debug, Default)]
pub struct ChainStageIds {
    /// IR element identifier (stage 0).
    pub ir_element_id: String,
    /// Contract declaration identifier (stage 1).
    pub contract_id: String,
    /// Runtime binding contract identifier (stage 2).
    pub binding_contract_id: String,
    /// Tool call identifier (stage 3).
    pub tool_call_id: String,
    /// Runtime event identifier (stage 4).
    pub runtime_event_id: String,
    /// Evidence envelope identifier (stage 5).
    pub evidence_id: String,
    /// Consumer verification reference (stage 6).
    pub verification_ref: String,
    /// Conformance result report identifier (stage 7).
    pub report_id: String,
    /// Producer of the tool call (stage 3), if known.
    pub tool_call_producer: Option<String>,
    /// Producer of the runtime event (stage 4), if known.
    pub runtime_event_producer: Option<String>,
}

impl ProvenanceChain {
    /// Creates an empty provenance chain.
    pub fn new() -> Self {
        Self {
            links: Vec::new(),
            producers: HashMap::new(),
        }
    }

    /// Adds a link to the chain. Links should be added in position order (0..=7).
    ///
    /// Returns `false` if a link at the same position already exists (idempotent:
    /// the existing link is kept, the new one is ignored).
    pub fn add_link(&mut self, link: ChainLink) -> bool {
        if self.links.iter().any(|l| l.position == link.position) {
            return false;
        }
        self.links.push(link);
        self.links.sort_by_key(|l| l.position);
        true
    }

    /// Binds the producing source (AUD3-F14 producer-through-chain) to a node.
    ///
    /// The `tool_call` (3) and `runtime_event` (4) nodes must carry a producer
    /// for the chain to reach `Verified`; a present node without a bound producer
    /// yields `PartiallyVerified` (never `Verified`).
    pub fn bind_producer(&mut self, position: u8, producer: impl Into<String>) {
        self.producers.insert(position, producer.into());
    }

    /// Builds the full 8-stage chain from runtime execution data, binding the
    /// producer of the tool_call (3) and runtime_event (4) nodes from the
    /// producing sources — the `RuntimeEvent.producer` / tool-call origin values
    /// (AUD3-F14 E2E: producer flows into the chain verdict through construction,
    /// not only manual wiring).
    ///
    /// Pass `None` for a producer to leave that node unbound; the verdict then
    /// becomes `PartiallyVerified` (never `Verified`).
    pub fn from_runtime_stages(stages: ChainStageIds) -> Self {
        let rt = LinkSourceKind::Runtime;
        let mut chain = ProvenanceChain::new();
        chain.add_link(ProvenanceChain::ir_element(&stages.ir_element_id, rt, true));
        chain.add_link(ProvenanceChain::contract_declaration(
            &stages.contract_id,
            rt,
            true,
        ));
        chain.add_link(ProvenanceChain::runtime_binding(
            &stages.binding_contract_id,
            rt,
            true,
            None,
        ));
        chain.add_link(ProvenanceChain::tool_call(&stages.tool_call_id, rt, true));
        chain.add_link(ProvenanceChain::runtime_event(
            &stages.runtime_event_id,
            rt,
            true,
        ));
        chain.add_link(ProvenanceChain::evidence_envelope(
            &stages.evidence_id,
            rt,
            true,
            None,
            VerificationStatus::Verified,
        ));
        chain.add_link(ProvenanceChain::consumer_verification(
            &stages.verification_ref,
            true,
            None,
        ));
        chain.add_link(ProvenanceChain::conformance_result(&stages.report_id, true));
        if let Some(p) = stages.tool_call_producer.as_deref() {
            chain.bind_producer(3, p);
        }
        if let Some(p) = stages.runtime_event_producer.as_deref() {
            chain.bind_producer(4, p);
        }
        chain
    }

    /// Builds the provenance chain from a REAL execution: a runtime contract,
    /// the collected runtime events and the evidence envelopes (AUD3-F14
    /// pipeline wiring).
    ///
    /// This is the production path: the chain is derived from the same data the
    /// conformance engine judges, so a broken association shows up in the
    /// verdict instead of being asserted by hand.
    ///
    /// Rules (ABE-AUD-003 §AUD3-F14):
    /// - The `tool_call` (3) and `runtime_event` (4) nodes require a runtime
    ///   event that carries a `tool_call_id`; when no such event exists the
    ///   nodes are absent, and the verdict is `MissingLink` — never `Verified`.
    /// - The producer of those nodes is the event's `RuntimeEvent.producer`.
    ///   A missing producer leaves the node unbound, and the verdict is
    ///   `PartiallyVerified` — never `Verified`.
    /// - The `consumer_verification` (6) node is verified only when the
    ///   evidence envelope is itself verified by the consumer; an unverified
    ///   envelope yields `PartiallyVerified`.
    /// - The `conformance_result` (7) node carries the report identifier the
    ///   caller passes in, so the chain ends at the produced report.
    ///
    /// The IR element (0) is the contract's source IR, the contract
    /// declaration (1) and runtime binding (2) are the contract itself.
    pub fn from_execution(
        contract: &RuntimeContract,
        events: &[RuntimeEvent],
        evidence: &[&EvidenceEnvelope],
        report_id: &str,
    ) -> Self {
        // Without receipts the consumer verification link stays unverified:
        // the chain never reports `Verified` on the producer's word alone.
        Self::from_execution_with_receipts(contract, events, evidence, &HashMap::new(), report_id)
    }

    /// Builds the provenance chain from a REAL execution, with the
    /// **consumer receipts** that back the consumer verification link.
    ///
    /// The `consumer_verification` (6) node is verified only when a consumer
    /// receipt exists for the evidence envelope **and** is bound to it (same
    /// evidence id, same execution). The producer's declared
    /// `verification_status` and `trust_level` are never read as proof.
    pub fn from_execution_with_receipts(
        contract: &RuntimeContract,
        events: &[RuntimeEvent],
        evidence: &[&EvidenceEnvelope],
        receipts: &HashMap<String, VerificationReceipt>,
        report_id: &str,
    ) -> Self {
        let rt = LinkSourceKind::Runtime;
        let mut chain = ProvenanceChain::new();

        chain.add_link(ProvenanceChain::ir_element(
            contract.source_ir_id.as_str(),
            rt,
            true,
        ));
        chain.add_link(ProvenanceChain::contract_declaration(
            contract.contract_id.as_str(),
            rt,
            true,
        ));
        chain.add_link(ProvenanceChain::runtime_binding(
            contract.contract_id.as_str(),
            rt,
            true,
            None,
        ));

        // The tool_call / runtime_event pair comes from the first runtime event
        // that is actually associated with a tool call. A tool-call event
        // without a `tool_call_id` cannot be linked, so it is skipped rather
        // than guessed. Bound to a variable so the evidence cross-check below
        // can use the same event.
        let linked_event = events.iter().find(|event| event.tool_call_id.is_some());
        if let Some(event) = linked_event {
            let tool_call_id = event
                .tool_call_id
                .as_ref()
                .map(|id| id.as_str().to_string())
                .unwrap_or_default();
            chain.add_link(ProvenanceChain::tool_call(&tool_call_id, rt, true));
            chain.add_link(ProvenanceChain::runtime_event(
                event.event_id.as_str(),
                rt,
                true,
            ));
            // The producer is the origin of the runtime event; it is bound on
            // both nodes because the tool call is emitted by the same source.
            if let Some(producer) = event.producer.as_ref() {
                let producer = producer.as_str().to_string();
                chain.bind_producer(3, producer.clone());
                chain.bind_producer(4, producer);
            }
        }

        // The evidence envelope (5) and the consumer verification (6) come
        // from the first envelope; the consumer verification node is verified
        // only when the envelope itself is verified.
        if let Some(envelope) = evidence.first() {
            let envelope_id = envelope.evidence_id.as_str().to_string();
            // The consumer verification link is backed by a receipt, and only
            // by a receipt: the producer's declared `verification_status` and
            // `trust_level` are not proof.
            let receipt = receipts.get(&envelope_id);
            let consumer_verified = receipt.is_some_and(|receipt| {
                receipt.evidence_id() == envelope_id
                    && receipt.execution_id() == envelope.execution_id.as_str()
            });
            let trust_level = receipt.map(|receipt| receipt.trust_level());
            let verification_status = if consumer_verified {
                VerificationStatus::Verified
            } else {
                VerificationStatus::Unverified
            };
            chain.add_link(ProvenanceChain::evidence_envelope(
                &envelope_id,
                rt,
                consumer_verified,
                trust_level,
                verification_status,
            ));
            chain.add_link(ProvenanceChain::consumer_verification(
                &format!("consumer:{}", envelope_id),
                consumer_verified,
                trust_level,
            ));
        }

        // Contradiction detector (QA-003): the linked evidence envelope must be
        // evidence for the linked tool call. If the envelope names a different
        // tool_call_id than the linked runtime event, the chain contradicts
        // itself — that is a real contradiction, not an incomplete chain.
        if let (Some(event), Some(envelope)) = (linked_event, evidence.first()) {
            // Execution binding: the evidence must belong to the execution the
            // runtime event belongs to. Evidence of another execution is a
            // contradiction, never a pass.
            if event.execution_id != envelope.execution_id {
                chain.mark_contradiction(
                    5,
                    format!(
                        "evidence envelope {} belongs to execution {}, but the linked runtime event \
                         belongs to execution {}",
                        envelope.evidence_id, envelope.execution_id, event.execution_id
                    ),
                );
            }
            if let (Some(event_tc), Some(env_tc)) =
                (event.tool_call_id.as_ref(), envelope.tool_call_id.as_ref())
            {
                if event_tc != env_tc {
                    chain.mark_contradiction(
                        5,
                        format!(
                            "evidence envelope {} references tool_call {}, but the linked runtime event \
                             tool_call is {}",
                            envelope.evidence_id,
                            env_tc,
                            event_tc
                        ),
                    );
                }
            }
        }

        chain.add_link(ProvenanceChain::conformance_result(report_id, true));
        chain
    }

    /// Returns the link at the given position, if present.
    pub fn link_at(&self, position: u8) -> Option<&ChainLink> {
        self.links.iter().find(|l| l.position == position)
    }

    /// Returns all links in position order.
    pub fn links(&self) -> &[ChainLink] {
        &self.links
    }

    /// Returns the positions of missing links (gaps in 0..=7).
    pub fn missing_positions(&self) -> Vec<u8> {
        let present: Vec<u8> = self.links.iter().map(|l| l.position).collect();
        (0u8..=7).filter(|p| !present.contains(p)).collect()
    }

    /// Marks the link at `position` as contradicting its predecessor, with a
    /// human-readable reason. This is how `from_execution` turns a detected
    /// inconsistency (e.g. evidence for a different tool call) into a
    /// `Contradiction` verdict instead of silently ignoring it (AUD3-F14).
    pub fn mark_contradiction(&mut self, position: u8, reason: String) {
        if let Some(link) = self.links.iter_mut().find(|link| link.position == position) {
            link.contradiction = Some(reason);
        }
    }

    /// Returns all contradictions found in the chain.
    pub fn contradictions(&self) -> Vec<(u8, String)> {
        self.links
            .iter()
            .filter_map(|l| l.contradiction.as_ref().map(|c| (l.position, c.clone())))
            .collect()
    }

    /// Computes the chain verdict.
    ///
    /// - Any contradiction → `Contradiction`
    /// - Any missing link → `MissingLink`
    /// - All links present but some unverified → `PartiallyVerified`
    /// - All links present and verified → `Verified`
    pub fn verdict(&self) -> ChainVerdict {
        if !self.contradictions().is_empty() {
            return ChainVerdict::Contradiction;
        }
        if !self.missing_positions().is_empty() {
            return ChainVerdict::MissingLink;
        }
        if self.links.iter().any(|l| !l.verified) {
            return ChainVerdict::PartiallyVerified;
        }
        // AUD3-F14: required source nodes (tool_call 3 / runtime_event 4) must
        // have their producer bound; otherwise the chain is only partially
        // verified and must NOT be reported as Verified.
        if (self.link_at(3).is_some() && !self.producers.contains_key(&3))
            || (self.link_at(4).is_some() && !self.producers.contains_key(&4))
        {
            return ChainVerdict::PartiallyVerified;
        }
        ChainVerdict::Verified
    }

    /// Returns `true` when the chain is fully verified (all links present and verified).
    pub fn is_fully_verified(&self) -> bool {
        matches!(self.verdict(), ChainVerdict::Verified)
    }

    /// Returns `true` when the chain has any gap (missing link, contradiction,
    /// or an unbound required producer).
    ///
    /// When this is `true`, the chain is not closed and never reports `Verified`.
    /// This does not by itself force the conformance status away from
    /// `Conforming`: per ADR-009 decision 7 only a `Contradiction` downgrades the
    /// status (to at most `PARTIAL`); an incomplete chain is a diagnostic + note.
    pub fn has_gap(&self) -> bool {
        !matches!(self.verdict(), ChainVerdict::Verified)
    }

    /// The highest trust level established across all verified links.
    ///
    /// Unverified links do not contribute. Returns `None` when no link is verified.
    pub fn highest_trust_level(&self) -> Option<TrustLevel> {
        self.links
            .iter()
            .filter(|l| l.verified)
            .filter_map(|l| l.trust_level)
            .max()
    }

    /// Builds a chain link for an IR element (position 0).
    pub fn ir_element(
        ir_element_id: &str,
        source_kind: LinkSourceKind,
        verified: bool,
    ) -> ChainLink {
        ChainLink {
            position: 0,
            node_name: "ir_element".to_string(),
            correlation_id: ir_element_id.to_string(),
            source_kind,
            verified,
            trust_level: None,
            verification_status: VerificationStatus::Unverified,
            contradiction: None,
        }
    }

    /// Builds a chain link for a contract declaration (position 1).
    pub fn contract_declaration(
        contract_id: &str,
        source_kind: LinkSourceKind,
        verified: bool,
    ) -> ChainLink {
        ChainLink {
            position: 1,
            node_name: "contract_declaration".to_string(),
            correlation_id: contract_id.to_string(),
            source_kind,
            verified,
            trust_level: None,
            verification_status: VerificationStatus::Unverified,
            contradiction: None,
        }
    }

    /// Builds a chain link for a runtime binding (position 2).
    pub fn runtime_binding(
        contract_id: &str,
        source_kind: LinkSourceKind,
        verified: bool,
        trust_level: Option<TrustLevel>,
    ) -> ChainLink {
        ChainLink {
            position: 2,
            node_name: "runtime_binding".to_string(),
            correlation_id: contract_id.to_string(),
            source_kind,
            verified,
            trust_level,
            verification_status: VerificationStatus::Unverified,
            contradiction: None,
        }
    }

    /// Builds a chain link for a ToolCall (position 3).
    pub fn tool_call(tool_call_id: &str, source_kind: LinkSourceKind, verified: bool) -> ChainLink {
        ChainLink {
            position: 3,
            node_name: "tool_call".to_string(),
            correlation_id: tool_call_id.to_string(),
            source_kind,
            verified,
            trust_level: None,
            verification_status: VerificationStatus::Unverified,
            contradiction: None,
        }
    }

    /// Builds a chain link for a Runtime Event (position 4).
    pub fn runtime_event(event_id: &str, source_kind: LinkSourceKind, verified: bool) -> ChainLink {
        ChainLink {
            position: 4,
            node_name: "runtime_event".to_string(),
            correlation_id: event_id.to_string(),
            source_kind,
            verified,
            trust_level: None,
            verification_status: VerificationStatus::Unverified,
            contradiction: None,
        }
    }

    /// Builds a chain link for an Evidence Envelope (position 5).
    pub fn evidence_envelope(
        evidence_id: &str,
        source_kind: LinkSourceKind,
        verified: bool,
        trust_level: Option<TrustLevel>,
        verification_status: VerificationStatus,
    ) -> ChainLink {
        ChainLink {
            position: 5,
            node_name: "evidence_envelope".to_string(),
            correlation_id: evidence_id.to_string(),
            source_kind,
            verified,
            trust_level,
            verification_status,
            contradiction: None,
        }
    }

    /// Builds a chain link for Consumer Verification (position 6).
    pub fn consumer_verification(
        verification_ref: &str,
        verified: bool,
        trust_level: Option<TrustLevel>,
    ) -> ChainLink {
        ChainLink {
            position: 6,
            node_name: "consumer_verification".to_string(),
            correlation_id: verification_ref.to_string(),
            source_kind: LinkSourceKind::Runtime,
            verified,
            trust_level,
            verification_status: if verified {
                VerificationStatus::Verified
            } else {
                VerificationStatus::Unverified
            },
            contradiction: None,
        }
    }

    /// Builds a chain link for the Conformance Result (position 7).
    pub fn conformance_result(report_id: &str, verified: bool) -> ChainLink {
        ChainLink {
            position: 7,
            node_name: "conformance_result".to_string(),
            correlation_id: report_id.to_string(),
            source_kind: LinkSourceKind::Runtime,
            verified,
            trust_level: None,
            verification_status: VerificationStatus::Unverified,
            contradiction: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_verified_link(position: u8, node_name: &str, id: &str) -> ChainLink {
        ChainLink {
            position,
            node_name: node_name.to_string(),
            correlation_id: id.to_string(),
            source_kind: LinkSourceKind::Runtime,
            verified: true,
            trust_level: None,
            verification_status: VerificationStatus::Unverified,
            contradiction: None,
        }
    }

    #[test]
    fn empty_chain_verdict_is_missing_link() {
        let chain = ProvenanceChain::new();
        assert_eq!(chain.verdict(), ChainVerdict::MissingLink);
        assert!(!chain.is_fully_verified());
        assert!(chain.has_gap());
    }

    #[test]
    fn all_links_verified_yields_verified() {
        let mut chain = ProvenanceChain::new();
        for (pos, name, id) in [
            (0, "ir_element", "ir-1"),
            (1, "contract_declaration", "contract-1"),
            (2, "runtime_binding", "binding-1"),
            (3, "tool_call", "tc-1"),
            (4, "runtime_event", "evt-1"),
            (5, "evidence_envelope", "ev-1"),
            (6, "consumer_verification", "verify-1"),
            (7, "conformance_result", "report-1"),
        ] {
            chain.add_link(make_verified_link(pos, name, id));
        }
        // AUD3-F14: bind producers on the required source nodes (3/4).
        chain.bind_producer(3, "tc-1");
        chain.bind_producer(4, "evt-1");
        assert_eq!(chain.verdict(), ChainVerdict::Verified);
        assert!(chain.is_fully_verified());
        assert!(!chain.has_gap());
    }

    #[test]
    fn unbound_producer_on_required_link_prevents_verified() {
        let mut chain = ProvenanceChain::new();
        for (pos, name, id) in [
            (0, "ir_element", "ir-1"),
            (1, "contract_declaration", "contract-1"),
            (2, "runtime_binding", "binding-1"),
            (3, "tool_call", "tc-1"),
            (4, "runtime_event", "evt-1"),
            (5, "evidence_envelope", "ev-1"),
            (6, "consumer_verification", "verify-1"),
            (7, "conformance_result", "report-1"),
        ] {
            chain.add_link(make_verified_link(pos, name, id));
        }
        // No producers bound: chain must NOT be Verified.
        assert_ne!(chain.verdict(), ChainVerdict::Verified);
        assert_eq!(chain.verdict(), ChainVerdict::PartiallyVerified);
        assert!(chain.has_gap());
        assert!(!chain.is_fully_verified());
    }

    #[test]
    fn from_runtime_stages_binds_producers_yields_verified() {
        let chain = ProvenanceChain::from_runtime_stages(ChainStageIds {
            ir_element_id: "ir-1".to_string(),
            contract_id: "contract-1".to_string(),
            binding_contract_id: "binding-1".to_string(),
            tool_call_id: "tc-1".to_string(),
            runtime_event_id: "evt-1".to_string(),
            evidence_id: "ev-1".to_string(),
            verification_ref: "verify-1".to_string(),
            report_id: "report-1".to_string(),
            tool_call_producer: Some("rt:adapter".to_string()),
            runtime_event_producer: Some("rt:adapter".to_string()),
        });
        assert_eq!(chain.verdict(), ChainVerdict::Verified);
        assert!(chain.is_fully_verified());
        assert!(!chain.has_gap());
    }

    #[test]
    fn from_runtime_stages_unbound_runtime_event_is_not_verified() {
        let chain = ProvenanceChain::from_runtime_stages(ChainStageIds {
            ir_element_id: "ir-1".to_string(),
            contract_id: "contract-1".to_string(),
            binding_contract_id: "binding-1".to_string(),
            tool_call_id: "tc-1".to_string(),
            runtime_event_id: "evt-1".to_string(),
            evidence_id: "ev-1".to_string(),
            verification_ref: "verify-1".to_string(),
            report_id: "report-1".to_string(),
            tool_call_producer: Some("rt:adapter".to_string()),
            runtime_event_producer: None,
        });
        assert_ne!(chain.verdict(), ChainVerdict::Verified);
        assert_eq!(chain.verdict(), ChainVerdict::PartiallyVerified);
        assert!(chain.has_gap());
    }

    #[test]
    fn missing_link_yields_missing_link_verdict() {
        let mut chain = ProvenanceChain::new();
        chain.add_link(make_verified_link(0, "ir_element", "ir-1"));
        chain.add_link(make_verified_link(1, "contract_declaration", "contract-1"));
        // skip position 2
        chain.add_link(make_verified_link(3, "tool_call", "tc-1"));
        assert_eq!(chain.verdict(), ChainVerdict::MissingLink);
        assert_eq!(chain.missing_positions(), vec![2, 4, 5, 6, 7]);
        assert!(!chain.is_fully_verified());
        assert!(chain.has_gap());
    }

    #[test]
    fn unverified_link_yields_partially_verified() {
        let mut chain = ProvenanceChain::new();
        for pos in 0..=7 {
            let link = ChainLink {
                position: pos,
                node_name: "test".to_string(),
                correlation_id: format!("id-{pos}"),
                source_kind: LinkSourceKind::Runtime,
                verified: pos != 5, // position 5 (evidence) is unverified
                trust_level: None,
                verification_status: VerificationStatus::Unverified,
                contradiction: None,
            };
            chain.add_link(link);
        }
        assert_eq!(chain.verdict(), ChainVerdict::PartiallyVerified);
        assert!(!chain.is_fully_verified());
        assert!(chain.has_gap());
    }

    #[test]
    fn contradiction_yields_contradiction_verdict() {
        let mut chain = ProvenanceChain::new();
        for pos in 0..=7 {
            let link = if pos == 4 {
                ChainLink {
                    position: pos,
                    node_name: "runtime_event".to_string(),
                    correlation_id: "evt-1".to_string(),
                    source_kind: LinkSourceKind::Runtime,
                    verified: true,
                    trust_level: None,
                    verification_status: VerificationStatus::Verified,
                    contradiction: Some(
                        "tool_call_id does not match any pending tool call".to_string(),
                    ),
                }
            } else {
                make_verified_link(pos, "test", &format!("id-{pos}"))
            };
            chain.add_link(link);
        }
        assert_eq!(chain.verdict(), ChainVerdict::Contradiction);
        assert_eq!(chain.contradictions().len(), 1);
        assert_eq!(chain.contradictions()[0].0, 4);
        assert!(chain.has_gap());
    }

    #[test]
    fn contradiction_takes_priority_over_missing_link() {
        let mut chain = ProvenanceChain::new();
        chain.add_link(make_verified_link(0, "ir_element", "ir-1"));
        chain.add_link(make_verified_link(1, "contract_declaration", "contract-1"));
        let contradictory = ChainLink {
            position: 3,
            node_name: "tool_call".to_string(),
            correlation_id: "tc-1".to_string(),
            source_kind: LinkSourceKind::Runtime,
            verified: true,
            trust_level: None,
            verification_status: VerificationStatus::Verified,
            contradiction: Some("duplicate tool_call_id".to_string()),
        };
        chain.add_link(contradictory);
        // positions 4-7 are missing, but contradiction takes priority
        assert_eq!(chain.verdict(), ChainVerdict::Contradiction);
    }

    #[test]
    fn adapter_observations_are_distinguished_from_runtime_assertions() {
        let adapter_link = ChainLink {
            position: 4,
            node_name: "runtime_event".to_string(),
            correlation_id: "evt-1".to_string(),
            source_kind: LinkSourceKind::Adapter,
            verified: false,
            trust_level: None,
            verification_status: VerificationStatus::Unverified,
            contradiction: None,
        };
        let runtime_link = ChainLink {
            position: 4,
            node_name: "runtime_event".to_string(),
            correlation_id: "evt-1".to_string(),
            source_kind: LinkSourceKind::Runtime,
            verified: true,
            trust_level: None,
            verification_status: VerificationStatus::Verified,
            contradiction: None,
        };
        assert_eq!(adapter_link.source_kind, LinkSourceKind::Adapter);
        assert_eq!(runtime_link.source_kind, LinkSourceKind::Runtime);
        assert!(!adapter_link.verified);
        assert!(runtime_link.verified);
    }

    #[test]
    fn highest_trust_level_only_counts_verified_links() {
        let mut chain = ProvenanceChain::new();
        chain.add_link(ChainLink {
            position: 0,
            node_name: "ir_element".to_string(),
            correlation_id: "ir-1".to_string(),
            source_kind: LinkSourceKind::Runtime,
            verified: false,
            trust_level: Some(TrustLevel::HumanAuthorized),
            verification_status: VerificationStatus::Verified,
            contradiction: None,
        });
        chain.add_link(ChainLink {
            position: 1,
            node_name: "contract_declaration".to_string(),
            correlation_id: "contract-1".to_string(),
            source_kind: LinkSourceKind::Runtime,
            verified: true,
            trust_level: Some(TrustLevel::SelfReported),
            verification_status: VerificationStatus::Verified,
            contradiction: None,
        });
        assert_eq!(chain.highest_trust_level(), Some(TrustLevel::SelfReported));
    }

    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn duplicate_position_is_ignored_idempotently() {
        let mut chain = ProvenanceChain::new();
        let link1 = make_verified_link(0, "ir_element", "ir-1");
        let link2 = make_verified_link(0, "ir_element", "ir-2");
        assert!(chain.add_link(link1));
        assert!(!chain.add_link(link2));
        assert_eq!(chain.links().len(), 1);
        assert_eq!(chain.link_at(0).unwrap().correlation_id, "ir-1");
    }

    #[test]
    fn convenience_constructors_set_correct_positions() {
        assert_eq!(
            ProvenanceChain::ir_element("ir-1", LinkSourceKind::Runtime, true).position,
            0
        );
        assert_eq!(
            ProvenanceChain::contract_declaration("c-1", LinkSourceKind::Runtime, true).position,
            1
        );
        assert_eq!(
            ProvenanceChain::runtime_binding("c-1", LinkSourceKind::Runtime, true, None).position,
            2
        );
        assert_eq!(
            ProvenanceChain::tool_call("tc-1", LinkSourceKind::Runtime, true).position,
            3
        );
        assert_eq!(
            ProvenanceChain::runtime_event("evt-1", LinkSourceKind::Runtime, true).position,
            4
        );
        assert_eq!(
            ProvenanceChain::evidence_envelope(
                "ev-1",
                LinkSourceKind::Runtime,
                true,
                None,
                VerificationStatus::Unverified
            )
            .position,
            5
        );
        assert_eq!(
            ProvenanceChain::consumer_verification("v-1", true, None).position,
            6
        );
        assert_eq!(ProvenanceChain::conformance_result("r-1", true).position, 7);
    }

    #[test]
    fn consumer_verification_unverified_has_unverified_status() {
        let link = ProvenanceChain::consumer_verification("v-1", false, None);
        assert!(!link.verified);
        assert_eq!(link.verification_status, VerificationStatus::Unverified);
    }

    #[test]
    fn consumer_verification_verified_has_verified_status() {
        let link = ProvenanceChain::consumer_verification("v-1", true, None);
        assert!(link.verified);
        assert_eq!(link.verification_status, VerificationStatus::Verified);
    }
}
