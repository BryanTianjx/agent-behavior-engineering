//! Assurance evidence view (ABE-VIS-001 §3.5, §9 Phase 4).
//!
//! This view answers one question: **how much trustworthy evidence backs the current execution?**
//! It therefore puts evidence requirements, evidence envelopes, formal verification results, and the conformance conclusion on the same page,
//! and presents a conclusion that **must not be over-read**:
//!
//! - Only "all contract-required evidence satisfied + a reproducible formal verification conclusion that all pass +
//!   payload digests recomputed + the conformance conclusion being `CONFORMANT`" can yield `Supported`;
//! - `UNKNOWN` / `TIMEOUT` / `TOOL_ERROR` / `UNSUPPORTED` **are never a pass**
//!   (ABE-ENG-001 §8.3) — they can only leave the conclusion at [`AssuranceConclusion::InsufficientEvidence`];
//! - A counterexample or `NON_CONFORMANT` → [`AssuranceConclusion::Contradicted`].
//!
//! "Model generated successfully" is not an input to this view: it consumes only `VerificationReport`
//! (with `input_digest` / assumptions / model boundary / resource limits) and uses `has_reproducible_evidence`
//! to decide whether the conclusion is **reproducible**. A model generated successfully but never verified by a tool has no report, and therefore no pass.

use serde::{Deserialize, Serialize};

use abe_contract::RuntimeContract;
use abe_evidence::clock::TrustClock;
use abe_evidence::{
    EvidenceEnvelope, EvidenceRequirementBinding, TrustLevel, TrustPolicy, VerificationReceipt,
};
use abe_model::verifier::{VerificationOutcome, VerificationReport};

use crate::events::RuntimeEventKind;
use crate::report::ConformanceStatus;
use crate::trace::ExecutionTimeline;

/// Assurance view rule set version.
pub const ASSURANCE_VIEW_RULE_SET_VERSION: &str = "0.1.0";

/// Trustworthy assurance conclusion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssuranceConclusion {
    /// Evidence complete and verification passed. **Not** a synonym for "the runtime is necessarily correct".
    Supported,
    /// A counterexample or non-conformance exists: evidence contradicts behaviour.
    Contradicted,
    /// Insufficient evidence: cannot decide (the default landing; must not be upgraded to `Supported` when evidence is missing).
    InsufficientEvidence,
}

impl AssuranceConclusion {
    /// Machine-readable name.
    pub fn as_str(&self) -> &'static str {
        match self {
            AssuranceConclusion::Supported => "supported",
            AssuranceConclusion::Contradicted => "contradicted",
            AssuranceConclusion::InsufficientEvidence => "insufficient_evidence",
        }
    }

    /// Whether it can be read as "assurance obtained".
    pub fn is_supported(&self) -> bool {
        *self == AssuranceConclusion::Supported
    }
}

/// Satisfaction of an evidence requirement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssuranceRequirementStatus {
    /// Evidence requirement identifier.
    pub requirement_id: String,
    /// Evidence type.
    pub evidence_type: String,
    /// Required trust level.
    pub trust_level: String,
    /// Whether it is required for completion.
    pub required_for_completion: bool,
    /// Whether some evidence satisfies it (binding convention consistent with the conformance verdict).
    pub satisfied: bool,
    /// Why it is unsatisfied (missing dimension).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Presentation of one piece of evidence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssuranceEvidenceItem {
    /// Evidence identifier.
    pub evidence_id: String,
    /// Evidence type.
    pub evidence_type: String,
    /// Producer.
    pub producer: String,
    /// Producer kind.
    pub producer_kind: String,
    /// Source reference.
    pub source_ref: String,
    /// Trust level (the effective value decided by the policy).
    pub trust_level: String,
    /// Verification status.
    pub verification_status: String,
    /// Whether the payload digest was recomputed (`false` when no payload was supplied; in that case integrity was **not** verified).
    pub integrity_reverified: bool,
    /// Linked execution events (linked by tool call identifier, sorted by event identifier).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linked_events: Vec<String>,
    /// Tool call identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

/// One formal verification conclusion.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormalCheckResult {
    /// Property identifier.
    pub property_id: String,
    /// Conclusion value (`VERIFIED` / `COUNTEREXAMPLE_FOUND` / `UNKNOWN` / `TIMEOUT` /
    /// `TOOL_ERROR` / `UNSUPPORTED`).
    pub outcome: String,
    /// Whether the conclusion can be read as a pass (**only** `VERIFIED` is true).
    pub passed: bool,
    /// Whether the report carries reproducible evidence (tool version, input digest, assumptions, model boundary, resource limits).
    pub reproducible_evidence: bool,
    /// Tool version.
    pub tool_version: String,
    /// Assumptions (preconditions under which the conclusion applies).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assumptions: Vec<String>,
    /// Model boundary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_boundary: Option<String>,
    /// Digest of the checked input (proves "what was checked", does not carry the conclusion).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_digest: Option<String>,
    /// Source IR digest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ir_digest: Option<String>,
    /// Semantic dimensions omitted by the projection (disclosed alongside the conclusion).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub omitted_semantics: Vec<String>,
}

impl FormalCheckResult {
    /// Projected from the verification report; both the conclusion and "whether it passed" are taken verbatim from the report, not re-decided.
    pub fn from_report(report: &VerificationReport) -> Self {
        Self {
            property_id: report.property_id.clone(),
            outcome: outcome_name(report.outcome).to_string(),
            passed: report.outcome.is_verified(),
            reproducible_evidence: report.has_reproducible_evidence(),
            tool_version: report.tool_version.clone(),
            assumptions: report.assumptions.clone(),
            model_boundary: report.model_boundary.clone(),
            input_digest: report
                .input_digest
                .as_ref()
                .map(|digest| digest.as_str().to_string()),
            source_ir_digest: report
                .source_ir_digest
                .as_ref()
                .map(|digest| digest.as_str().to_string()),
            omitted_semantics: report.omitted_semantics.clone(),
        }
    }
}

/// Assurance view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssuranceView {
    /// Execution identifier.
    pub execution_id: String,
    /// Rule set version.
    pub rule_set_version: String,
    /// Existing conformance conclusion (carried over verbatim).
    pub conformance_status: ConformanceStatus,
    /// Evidence requirement satisfaction (sorted by requirement identifier).
    pub requirements: Vec<AssuranceRequirementStatus>,
    /// Evidence (sorted by evidence identifier).
    pub evidence: Vec<AssuranceEvidenceItem>,
    /// Formal verification conclusions (sorted by property identifier).
    pub formal_checks: Vec<FormalCheckResult>,
    /// Conclusion.
    pub conclusion: AssuranceConclusion,
    /// Conclusion reasons (contradictions and evidence gaps listed separately; both are the real causes when non-empty).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contradictions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence_gaps: Vec<String>,
    /// Semantics that cannot be expressed (required and non-empty).
    pub known_semantic_losses: Vec<String>,
}

/// Inputs to the Assurance view.
pub struct AssuranceInputs<'a> {
    /// Contract (source of evidence requirements).
    pub contract: &'a RuntimeContract,
    /// Execution timeline (source of the existing conformance conclusion).
    pub timeline: &'a ExecutionTimeline,
    /// Evidence envelopes.
    pub evidence: &'a [EvidenceEnvelope],
    /// Formal verification reports (empty by default means "no verification conclusion", not "verification passed").
    pub formal_reports: &'a [VerificationReport],
    /// The consumer receipts that back the consumer-derived trust levels.
    ///
    /// A receipt cannot be produced from producer input, so the effective
    /// level reported by this view comes from the consumer's own verifier. An
    /// envelope without a receipt is reported at the level the consumer grants
    /// to unverified evidence.
    pub receipts: &'a [VerificationReceipt],
    /// Whether evidence payloads were supplied (determines whether `integrity_digest` is actually recomputed).
    pub payloads_supplied: bool,
}

/// Construct the Assurance view.
pub fn assurance_view(inputs: AssuranceInputs<'_>) -> AssuranceView {
    let mut requirements: Vec<AssuranceRequirementStatus> = inputs
        .contract
        .evidence_requirements
        .iter()
        .map(|requirement| {
            let binding = EvidenceRequirementBinding {
                evidence_type: requirement.evidence_type.as_str(),
                trust_level: requirement.trust_level.as_str(),
                producer_kind: requirement.producer_kind.as_deref(),
                source: requirement.source.as_str(),
            };
            let satisfied = inputs.evidence.iter().any(|envelope| {
                binding.is_satisfied_by_with_level(
                    envelope,
                    Some(consumer_level(envelope, inputs.receipts)),
                )
            });
            AssuranceRequirementStatus {
                requirement_id: requirement.evidence_requirement_id.as_str().to_string(),
                evidence_type: requirement.evidence_type.clone(),
                trust_level: requirement.trust_level.clone(),
                required_for_completion: requirement.required_for_completion,
                satisfied,
                detail: if satisfied {
                    None
                } else {
                    Some(requirement_gap_detail(
                        &binding,
                        inputs.evidence,
                        inputs.receipts,
                    ))
                },
            }
        })
        .collect();
    requirements.sort_by(|left, right| left.requirement_id.cmp(&right.requirement_id));

    let mut evidence: Vec<AssuranceEvidenceItem> = inputs
        .evidence
        .iter()
        .map(|envelope| {
            evidence_item(
                inputs.timeline,
                envelope,
                inputs.receipts,
                inputs.payloads_supplied,
            )
        })
        .collect();
    evidence.sort_by(|left, right| left.evidence_id.cmp(&right.evidence_id));

    let mut formal_checks: Vec<FormalCheckResult> = inputs
        .formal_reports
        .iter()
        .map(FormalCheckResult::from_report)
        .collect();
    formal_checks.sort_by(|left, right| left.property_id.cmp(&right.property_id));

    let mut contradictions = Vec::new();
    let mut evidence_gaps = Vec::new();
    let status = inputs.timeline.status();

    if status == ConformanceStatus::NonConforming {
        contradictions.push(
            "the conformance verdict is NON_CONFORMANT: observed behaviour violates the contract"
                .to_string(),
        );
    } else if status != ConformanceStatus::Conforming {
        evidence_gaps.push(format!(
            "the conformance verdict is {} — observation or evidence is incomplete",
            status.as_str()
        ));
    }

    for check in &formal_checks {
        if check.outcome == outcome_name(VerificationOutcome::CounterexampleFound) {
            contradictions.push(format!(
                "formal property `{}` has a counterexample",
                check.property_id
            ));
        } else if !check.passed {
            evidence_gaps.push(format!(
                "formal property `{}` reports {} — not a pass",
                check.property_id, check.outcome
            ));
        } else if !check.reproducible_evidence {
            evidence_gaps.push(format!(
                "formal property `{}` is VERIFIED but its report lacks reproducible evidence \
                 (tool version, input digest, assumptions, model boundary or resource limits)",
                check.property_id
            ));
        }
    }
    if formal_checks.is_empty() {
        evidence_gaps.push(
            "no formal verification report supplied — model checking result is unknown, not passed"
                .to_string(),
        );
    }

    for requirement in requirements.iter().filter(|item| !item.satisfied) {
        evidence_gaps.push(format!(
            "evidence requirement `{}` is not satisfied{}",
            requirement.requirement_id,
            requirement
                .detail
                .as_deref()
                .map(|detail| format!(": {detail}"))
                .unwrap_or_default()
        ));
    }

    if inputs.evidence.is_empty() {
        evidence_gaps.push("no evidence envelope supplied".to_string());
    }
    if !inputs.payloads_supplied {
        evidence_gaps.push(
            "evidence payloads were not supplied, so no integrity_digest was re-verified"
                .to_string(),
        );
    }

    let conclusion = if !contradictions.is_empty() {
        AssuranceConclusion::Contradicted
    } else if evidence_gaps.is_empty()
        && status == ConformanceStatus::Conforming
        && !formal_checks.is_empty()
        && !evidence.is_empty()
    {
        AssuranceConclusion::Supported
    } else {
        AssuranceConclusion::InsufficientEvidence
    };

    AssuranceView {
        execution_id: inputs.timeline.execution_id.clone(),
        rule_set_version: ASSURANCE_VIEW_RULE_SET_VERSION.to_string(),
        conformance_status: status,
        requirements,
        evidence,
        formal_checks,
        conclusion,
        contradictions,
        evidence_gaps,
        known_semantic_losses: vec![
            "assurance evidence is only as complete as what the collector persisted: a requirement \
             satisfied here is satisfied by an envelope, not re-observed by this view".to_string(),
            "formal conclusions are projected from VerificationReport; this view never re-runs the \
             external tool, so a stale report still looks VERIFIED".to_string(),
            "supported means the collected evidence and the supplied verification reports agree — \
             it is not a claim that the runtime behaviour is correct in all executions".to_string(),
        ],
    }
}

/// The consumer-derived trust level of an envelope.
///
/// With a receipt the level is the one the consumer established (and the
/// receipt's own verification instant is the clock); without one the level is
/// what the trust policy grants to unverified evidence — never the producer's
/// declared level.
fn consumer_level(envelope: &EvidenceEnvelope, receipts: &[VerificationReceipt]) -> TrustLevel {
    let receipt = receipts
        .iter()
        .find(|receipt| receipt.evidence_id() == envelope.evidence_id.as_str());
    let now = receipt
        .map(|receipt| receipt.verified_at_unix())
        .unwrap_or_else(|| abe_evidence::SystemTrustClock.now_unix());
    let Some(receipt) = receipt else {
        // Without a consumer receipt, a producer-asserted verification claim
        // (verification_status, producer identity, or a declared trust level)
        // is declarative only and must not satisfy a requirement. Plain
        // unclaimed evidence keeps the policy floor.
        let claimed = envelope.verification_status == abe_evidence::VerificationStatus::Verified
            || envelope.producer_identity.is_some()
            || envelope.consumer_verified
            || envelope.effective_trust_level.is_some()
            || envelope.trust_level != abe_evidence::TrustPolicy::unverified_policy_level(envelope);
        return if claimed {
            abe_evidence::TrustLevel::Unverified
        } else {
            abe_evidence::TrustPolicy::unverified_policy_level(envelope)
        };
    };
    TrustPolicy::effective_trust_at(envelope, Some(receipt), now)
}

fn evidence_item(
    timeline: &ExecutionTimeline,
    envelope: &EvidenceEnvelope,
    receipts: &[VerificationReceipt],
    payloads_supplied: bool,
) -> AssuranceEvidenceItem {
    let tool_call_id = envelope
        .tool_call_id
        .as_ref()
        .map(|id| id.as_str().to_string());
    let mut linked_events: Vec<String> = timeline
        .entries
        .iter()
        .filter(|entry| {
            matches!(
                entry.kind(),
                RuntimeEventKind::ToolCall | RuntimeEventKind::ActionDispatched
            )
        })
        .filter(
            |entry| match (&entry.event.tool_call_id, &envelope.tool_call_id) {
                (Some(event_call), Some(evidence_call)) => event_call == evidence_call,
                _ => false,
            },
        )
        .map(|entry| entry.event_id().to_string())
        .collect();
    linked_events.sort();

    AssuranceEvidenceItem {
        evidence_id: envelope.evidence_id.as_str().to_string(),
        evidence_type: envelope.evidence_type.as_str().to_string(),
        producer: envelope.producer.clone(),
        producer_kind: envelope.producer_kind.as_str().to_string(),
        source_ref: envelope.source_ref.clone(),
        trust_level: consumer_level(envelope, receipts).as_str().to_string(),
        verification_status: verification_status_name(envelope.verification_status).to_string(),
        integrity_reverified: payloads_supplied && !envelope.payload_ref.trim().is_empty(),
        linked_events,
        tool_call_id,
    }
}

/// Canonical name of a verification status (consistent with the serialized name).
///
/// `VerificationStatus` has no `as_str()` of its own; this exhaustive match,
/// so adding a variant forces this spot to be updated at compile time, preventing names from silently drifting.
fn verification_status_name(status: abe_evidence::VerificationStatus) -> &'static str {
    use abe_evidence::VerificationStatus;
    match status {
        VerificationStatus::Unverified => "unverified",
        VerificationStatus::Verified => "verified",
        VerificationStatus::Failed => "failed",
        VerificationStatus::Inconclusive => "inconclusive",
    }
}

fn requirement_gap_detail(
    binding: &EvidenceRequirementBinding<'_>,
    evidence: &[EvidenceEnvelope],
    receipts: &[VerificationReceipt],
) -> String {
    if let Some(gap) = binding.requirement_gap() {
        return format!(
            "the requirement itself is unsatisfiable (dimension `{}`)",
            gap.dimension()
        );
    }
    let nearest = evidence
        .iter()
        .find(|envelope| binding.evidence_type_matches(envelope));
    match nearest {
        Some(candidate) => {
            let level = consumer_level(candidate, receipts);
            match binding.gap_with_level(candidate, Some(level)) {
                Some(gap) => {
                    let mut detail = format!(
                        "no envelope satisfies the binding; nearest candidate `{}` misses `{}`",
                        candidate.evidence_id,
                        gap.dimension()
                    );
                    if level == TrustLevel::Unverified {
                        detail.push_str(
                            " — no consumer verification receipt; trust cannot be established without one",
                        );
                    }
                    detail
                }
                None => "no envelope satisfies the binding".to_string(),
            }
        }
        None => format!(
            "no envelope carries evidence_type `{}` (producer_kind `{}`, source `{}`)",
            binding.evidence_type,
            binding.producer_kind.unwrap_or_default().trim(),
            binding.source.trim()
        ),
    }
}

/// Canonical name of a conclusion (consistent with the serialized name of `VerificationOutcome`).
fn outcome_name(outcome: VerificationOutcome) -> &'static str {
    match outcome {
        VerificationOutcome::Verified => "VERIFIED",
        VerificationOutcome::CounterexampleFound => "COUNTEREXAMPLE_FOUND",
        VerificationOutcome::Unknown => "UNKNOWN",
        VerificationOutcome::Timeout => "TIMEOUT",
        VerificationOutcome::ToolError => "TOOL_ERROR",
        VerificationOutcome::Unsupported => "UNSUPPORTED",
    }
}
