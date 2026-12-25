//! Conformance report.

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use abe_contract::RuntimeContract;
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_evidence::clock::{SystemTrustClock, TrustClock};
use abe_evidence::{
    EvidenceEnvelope, EvidenceVerifier, IntegrityError, TrustLevel, TrustPolicy,
    VerificationReceipt,
};

use crate::events::{RuntimeEvent, RuntimeEventKind};
use crate::timeline;

/// Events out of order (including unparsable timestamps): a trustworthy temporal order cannot be established.
const CONF_OUT_OF_ORDER: u16 = 13;
/// Missing event: the trajectory shows "a state never reached used as a transition source".
const CONF_MISSING_EVENT: u16 = 14;
/// Clock skew: the observed time of evidence and its matching event differ by more than the tolerance.
const CONF_CLOCK_SKEW: u16 = 15;
/// Forged evidence: the payload digest does not match the declared `integrity_digest` (or the payload is unavailable).
const CONF_FORGED_DIGEST: u16 = 16;
/// Forged evidence: `trust_level` exceeds that evidence's policy value (`TrustPolicy::evaluate`).
const CONF_TRUST_ESCALATION: u16 = 17;
/// Unresolvable element reference: the reference is non-empty, but its target is neither in the contract nor in this observation set (ABE-005).
const CONF_UNRESOLVED_ELEMENT_REF: u16 = 18;
/// No runtime observation at all: an empty event stream cannot serve as evidence of "conformant" (ABE-006).
const CONF_NO_OBSERVATION: u16 = 19;
/// Provenance chain is not closed (missing link, unbound producer, or a
/// contradiction). Emitted as a warning; see the message for whether it also
/// gates the status (only a `Contradiction` does).
const CONF_PROVENANCE_NOT_CLOSED: u16 = 25;
/// Action dispatched or executed in a state forbidden by `action_constraints.allowed_in_states`.
const CONF_ACTION_DISALLOWED_IN_STATE: u16 = 21;
/// Executed behavior explicitly matched a declared `prohibited_behaviors` entry.
const CONF_PROHIBITED_BEHAVIOR: u16 = 22;
/// Producer identity not verified by the consumer: no authenticated identity, revoked key,
/// expired key, or missing signature — trust cannot be established (ABE-AUD-002-F02).
const CONF_TRUST_IDENTITY_UNVERIFIED: u16 = 23;

/// Evidence envelope declares no integrity digest.
const EVID_MISSING_DIGEST: u16 = 1;
/// Declared integrity digest is malformed (not 64 lowercase hex characters).
const EVID_MALFORMED_DIGEST: u16 = 2;
/// Declared digest algorithm is not supported.
const EVID_UNSUPPORTED_ALGORITHM: u16 = 3;
/// Recomputed payload digest does not match the declared integrity digest.
const EVID_DIGEST_MISMATCH: u16 = 4;

/// Default clock skew tolerance (in seconds).
///
/// Within the same execution, the observed time of evidence and its matching event should be close; exceeding this tolerance shows the two
/// have different clock bases (or one of the timestamps is untrustworthy).
pub const DEFAULT_CLOCK_SKEW_TOLERANCE_SECONDS: u64 = 300;

/// Evidence payload repository: resolves `payload_ref` to the actual payload bytes.
///
/// `integrity_digest` can only be verified by recomputing the payload digest, so this repository is the input to
/// the "evidence integrity loop". When no repository is supplied, integrity must not be claimed as verified.
pub trait PayloadRepository {
    /// Read the payload pointed to by `payload_ref`. Returns `None` when the payload is unavailable.
    fn payload(&self, payload_ref: &str) -> Option<Vec<u8>>;
}

/// Conformance status.
///
/// Serialized names follow the authoritative documents (ABE-ADR-011, `docs/guides/getting-started.md` §7) four-state spellings
/// `CONFORMANT` / `NON_CONFORMANT` / `PARTIAL` / `INCONCLUSIVE`;
/// they cannot be derived directly with `SCREAMING_SNAKE_CASE` — that would turn `Conforming` into
/// `CONFORMING`, inconsistent with the canonical names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConformanceStatus {
    /// Fully conformant.
    #[serde(rename = "CONFORMANT")]
    Conforming,
    /// Non-conformant.
    #[serde(rename = "NON_CONFORMANT")]
    NonConforming,
    /// Partially conformant (insufficient observability).
    #[serde(rename = "PARTIAL")]
    Partial,
    /// Cannot be decided.
    #[serde(rename = "INCONCLUSIVE")]
    Inconclusive,
}

impl ConformanceStatus {
    /// Canonical four-state name (consistent with the serialized name).
    pub fn as_str(&self) -> &'static str {
        match self {
            ConformanceStatus::Conforming => "CONFORMANT",
            ConformanceStatus::NonConforming => "NON_CONFORMANT",
            ConformanceStatus::Partial => "PARTIAL",
            ConformanceStatus::Inconclusive => "INCONCLUSIVE",
        }
    }

    /// All four states (in a fixed order).
    pub fn all() -> [ConformanceStatus; 4] {
        [
            ConformanceStatus::Conforming,
            ConformanceStatus::NonConforming,
            ConformanceStatus::Partial,
            ConformanceStatus::Inconclusive,
        ]
    }
}

/// Violation kind.
///
/// The verdict (four states) is given independently by [`ConformanceEngine`]; this field only provides a **structured classification**,
/// so downstream views (security view, behaviour analysis) need not parse `description` text — text drifts with wording,
/// and the classification should not drift with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViolationKind {
    /// A transition that actually executed is not allowed by the contract.
    UnauthorizedTransition,
    /// An action that was actually dispatched is not in the contract's allowed list.
    UnauthorizedAction,
    /// A state transition event lacks its source / target state, so legality cannot be decided.
    MalformedTransitionEvent,
    /// The evidence's declared trust level exceeds the policy ceiling.
    TrustEscalation,
    /// The evidence payload does not match the declared `integrity_digest` (or the payload is unavailable).
    PayloadIntegrity,
    /// An executed event matched a declared prohibited behavior in the contract.
    ProhibitedBehavior,
}

impl ViolationKind {
    /// Machine-readable name.
    pub fn as_str(&self) -> &'static str {
        match self {
            ViolationKind::UnauthorizedTransition => "unauthorized_transition",
            ViolationKind::UnauthorizedAction => "unauthorized_action",
            ViolationKind::MalformedTransitionEvent => "malformed_transition_event",
            ViolationKind::TrustEscalation => "trust_escalation",
            ViolationKind::PayloadIntegrity => "payload_integrity",
            ViolationKind::ProhibitedBehavior => "prohibited_behavior",
        }
    }
}

/// A violation record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Violation {
    /// Violation kind.
    pub kind: ViolationKind,
    /// Violation description.
    pub description: String,
    /// Linked event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_id: Option<String>,
    /// Linked IR elements.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub element_refs: Vec<String>,
}

/// Evidence integrity status: whether the `integrity_digest` of each evidence envelope
/// was actually recomputed against the payload bytes.
///
/// This is independent of `ConformanceStatus`: an execution can be `CONFORMANT` in terms
/// of event/state legality while its evidence integrity is `NOT_EVALUATED` (no payloads
/// supplied) or `FAILED` (a payload digest did not match).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EvidenceIntegrityStatus {
    /// All payloads were supplied and every `integrity_digest` was recomputed and matched.
    Verified,
    /// No payload repository was supplied, so no `integrity_digest` was re-verified.
    NotEvaluated,
    /// At least one supplied payload could not be resolved or its digest did not match.
    Failed,
    /// The integrity status cannot be established.
    Unknown,
}

impl EvidenceIntegrityStatus {
    /// Machine-readable name.
    pub fn as_str(&self) -> &'static str {
        match self {
            EvidenceIntegrityStatus::Verified => "VERIFIED",
            EvidenceIntegrityStatus::NotEvaluated => "NOT_EVALUATED",
            EvidenceIntegrityStatus::Failed => "FAILED",
            EvidenceIntegrityStatus::Unknown => "UNKNOWN",
        }
    }
}

/// Conformance report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConformanceReport {
    /// Verdict.
    pub status: ConformanceStatus,
    /// Whether each evidence envelope's `integrity_digest` was re-verified against payload bytes.
    /// Independent of `status`: an execution may be `CONFORMANT` in event/state legality while
    /// its evidence integrity is `NOT_EVALUATED` or `FAILED`.
    pub evidence_integrity_status: EvidenceIntegrityStatus,
    /// Violations.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub violations: Vec<Violation>,
    /// Diagnostics.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
    /// Number of checked events.
    pub checked_events: usize,
    /// Number of checked evidence items.
    pub checked_evidence: usize,
    /// The provenance chain verdict derived from the SAME contract, events and
    /// evidence this report judged (AUD3-F14).
    ///
    /// `None` only when the chain could not be built at all. A chain that is
    /// not `Verified` (missing link, unbound producer, contradiction) means the
    /// execution's provenance is NOT closed: the report never claims `Verified`
    /// provenance. It does not by itself lower the conformance status — only a
    /// `Contradiction` does (to at most `PARTIAL`); an incomplete chain is a
    /// diagnostic + assurance note (ADR-009 decision 7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance_verdict: Option<crate::provenance::ChainVerdict>,
    /// Assurance-level note for the evaluation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assurance_note: Option<String>,
}

/// Conformance engine.
///
/// Judgement rules (ABE-ENG-001 §12.4):
/// - prohibited behaviour / illegal transition / forged evidence → `NON_CONFORMANT`;
/// - missing mandatory evidence, unestablishable temporal order, missing events, clock skew, events that cannot be linked to IR elements
///   → must not be judged fully conformant (`PARTIAL`);
/// - insufficient information → `INCONCLUSIVE`.
///
/// The negative test surface (ABE-ENG-001 §14) is carried by these diagnostic codes: `ABE-CONF-013` (out of order),
/// `ABE-CONF-014` (missing), `ABE-CONF-015` (clock skew),
/// `ABE-EVID-004` (digest mismatch), `ABE-CONF-017` (trust escalation).
#[derive(Clone)]
pub struct ConformanceEngine {
    clock_skew_tolerance_seconds: u64,
    /// The consumer-side verifier. **`None` means no verifier is configured**,
    /// and then every piece of evidence is unverified: the engine never reads
    /// the producer's own `consumer_verified` / `effective_trust_level`
    /// markers as proof.
    verifier: Option<Arc<dyn EvidenceVerifier>>,
    /// When set (and no verifier is attached), even the policy ceiling granted
    /// to unverified evidence is withheld: every envelope is `Unverified`.
    /// Consumer endpoints that accept untrusted submissions must use this mode,
    /// otherwise producer-only runtime observations could satisfy requirements
    /// through the policy fallback.
    strict_no_verifier: bool,
    /// The clock every validity decision is taken against.
    clock: Arc<dyn TrustClock>,
}

impl Default for ConformanceEngine {
    fn default() -> Self {
        Self {
            clock_skew_tolerance_seconds: DEFAULT_CLOCK_SKEW_TOLERANCE_SECONDS,
            verifier: None,
            strict_no_verifier: false,
            clock: Arc::new(SystemTrustClock),
        }
    }
}

impl ConformanceEngine {
    /// Construct the engine (using the default clock skew tolerance and **no
    /// verifier**).
    ///
    /// Without a verifier the engine treats every piece of evidence as
    /// unverified — the fail-closed default.
    pub fn new() -> Self {
        Self::default()
    }

    /// Restrict the engine to consumer-verified evidence.
    ///
    /// When no verifier is attached, every envelope is reported as
    /// `Unverified`; producer-asserted policy levels cannot satisfy a
    /// requirement. Use this for consumer endpoints that accept untrusted
    /// submissions, where a producer-only trace must not be judged conformant.
    pub fn strict_no_verifier(mut self) -> Self {
        self.strict_no_verifier = true;
        self
    }

    /// Set the clock skew tolerance (in seconds).
    pub fn with_clock_skew_tolerance_seconds(mut self, seconds: u64) -> Self {
        self.clock_skew_tolerance_seconds = seconds;
        self
    }

    /// Attach the consumer-side verifier.
    ///
    /// The verifier produces the receipts that are the **only** source of trust
    /// for this engine: without it, no evidence can be consumer-verified.
    pub fn with_verifier(mut self, verifier: Arc<dyn EvidenceVerifier>) -> Self {
        self.verifier = Some(verifier);
        self
    }

    /// Attach the clock the validity decisions are taken against.
    pub fn with_clock(mut self, clock: Arc<dyn TrustClock>) -> Self {
        self.clock = clock;
        self
    }

    /// The configured verifier (if any).
    pub fn verifier(&self) -> Option<&Arc<dyn EvidenceVerifier>> {
        self.verifier.as_ref()
    }

    /// Current clock skew tolerance (in seconds).
    pub fn clock_skew_tolerance_seconds(&self) -> u64 {
        self.clock_skew_tolerance_seconds
    }

    /// Run the conformance check (envelope layer only, without recomputing `integrity_digest`).
    ///
    /// Digest verification needs the payload bytes; see [`ConformanceEngine::check_with_payloads`].
    /// When the digest is not recomputed, `assurance_note` states this limitation explicitly.
    pub fn check(
        &self,
        contract: &RuntimeContract,
        events: &[RuntimeEvent],
        evidence: &[EvidenceEnvelope],
    ) -> ConformanceReport {
        self.evaluate(contract, events, evidence, None)
    }

    /// Run the conformance check, recomputing `integrity_digest` with the payload repository.
    ///
    /// A `None` return (payload unavailable) is treated as "incomplete evidence" and yields an error-level diagnostic
    /// — full conformance must not be judged when evidence is missing.
    pub fn check_with_payloads(
        &self,
        contract: &RuntimeContract,
        events: &[RuntimeEvent],
        evidence: &[EvidenceEnvelope],
        payloads: &dyn PayloadRepository,
    ) -> ConformanceReport {
        self.evaluate(contract, events, evidence, Some(payloads))
    }

    fn evaluate(
        &self,
        contract: &RuntimeContract,
        events: &[RuntimeEvent],
        evidence: &[EvidenceEnvelope],
        payloads: Option<&dyn PayloadRepository>,
    ) -> ConformanceReport {
        let mut violations = Vec::new();
        let mut diagnostics = Vec::new();

        // Idempotent: count each Evidence ID only once
        let mut seen_evidence: Vec<&str> = Vec::new();
        let mut unique_evidence: Vec<&EvidenceEnvelope> = Vec::new();
        for envelope in evidence {
            let id = envelope.evidence_id.as_str();
            if seen_evidence.contains(&id) {
                diagnostics.push(
                    Diagnostic::warning(
                        DiagnosticCode::new(DiagnosticCategory::Conformance, 12),
                        format!("duplicate evidence id `{id}` ignored (idempotent handling)"),
                    )
                    .element_ref(id.to_string())
                    .build(),
                );
                continue;
            }
            seen_evidence.push(id);
            unique_evidence.push(envelope);
        }

        // State transition legality
        for event in events {
            if event.kind != RuntimeEventKind::StateTransition {
                continue;
            }
            let (source, target) = match (&event.source_state, &event.target_state) {
                (Some(s), Some(t)) => (s.as_str(), t.as_str()),
                _ => {
                    violations.push(Violation {
                        kind: ViolationKind::MalformedTransitionEvent,
                        description: "state transition event is missing source or target state"
                            .to_string(),
                        event_id: Some(event.event_id.as_str().to_string()),
                        element_refs: event.behavior_element_refs.clone(),
                    });
                    continue;
                }
            };
            if !contract.is_transition_allowed(source, target) {
                violations.push(Violation {
                    kind: ViolationKind::UnauthorizedTransition,
                    description: format!(
                        "transition `{source}` -> `{target}` is not allowed by the contract"
                    ),
                    event_id: Some(event.event_id.as_str().to_string()),
                    element_refs: event.behavior_element_refs.clone(),
                });
            }
        }

        // The action must be in the contract's allowed list and respect `action_constraints.allowed_in_states`.
        let mut tracked_state: Option<&str> = contract
            .allowed_states
            .iter()
            .find(|s| s.initial)
            .map(|s| s.state_id.as_str());
        for event in events {
            if event.kind == RuntimeEventKind::StateTransition {
                if let Some(target) = &event.target_state {
                    tracked_state = Some(target.as_str());
                }
                continue;
            }
            if !matches!(
                event.kind,
                RuntimeEventKind::ActionDispatched | RuntimeEventKind::ToolCall
            ) {
                continue;
            }
            if let Some(action_id) = &event.action_id {
                let allowed = contract
                    .allowed_actions
                    .iter()
                    .any(|a| a.action_id == *action_id);
                if !allowed {
                    violations.push(Violation {
                        kind: ViolationKind::UnauthorizedAction,
                        description: format!(
                            "action `{}` is not present in the contract's allowed actions",
                            action_id
                        ),
                        event_id: Some(event.event_id.as_str().to_string()),
                        element_refs: event.behavior_element_refs.clone(),
                    });
                } else if let Some(constraint) = contract.action_constraint(action_id.as_str()) {
                    if !constraint.allowed_in_states.is_empty() {
                        if let Some(active_state) = event
                            .source_state
                            .as_ref()
                            .map(|s| s.as_str())
                            .or(tracked_state)
                        {
                            let permitted = constraint
                                .allowed_in_states
                                .iter()
                                .any(|s| s.as_str() == active_state);
                            if !permitted {
                                violations.push(Violation {
                                    kind: ViolationKind::UnauthorizedAction,
                                    description: format!(
                                        "action `{action_id}` is not allowed in state `{active_state}`"
                                    ),
                                    event_id: Some(event.event_id.as_str().to_string()),
                                    element_refs: vec![
                                        format!("action:{action_id}"),
                                        format!("state:{active_state}"),
                                    ],
                                });
                                diagnostics.push(
                                    Diagnostic::error(
                                        DiagnosticCode::new(
                                            DiagnosticCategory::Conformance,
                                            CONF_ACTION_DISALLOWED_IN_STATE,
                                        ),
                                        format!(
                                            "event `{}` executed action `{action_id}` in disallowed state `{active_state}`",
                                            event.event_id
                                        ),
                                    )
                                    .element_ref(format!("action:{action_id}"))
                                    .element_ref(format!("state:{active_state}"))
                                    .remediation(
                                        "only dispatch this action when the state machine is in one of its allowed_in_states",
                                    )
                                    .build(),
                                );
                            }
                        }
                    }
                }
            }
        }

        // Prohibited behaviors: executed (non-rejected) events must not reference a declared prohibition.
        for event in events {
            if event.kind == RuntimeEventKind::ActionRejected {
                continue;
            }
            for prohibited in &contract.prohibited_behaviors {
                let id_str = prohibited.prohibition_id.as_str();
                let constraint_ref = format!("constraint:{id_str}");
                let prohibition_ref = format!("prohibition:{id_str}");
                let matched = event.behavior_element_refs.iter().any(|r| {
                    r == id_str
                        || r == &constraint_ref
                        || r == &prohibition_ref
                        || prohibited.ir_element_ref.as_deref() == Some(r.as_str())
                });
                if matched {
                    let elem_ref = prohibited
                        .ir_element_ref
                        .clone()
                        .unwrap_or_else(|| constraint_ref.clone());
                    violations.push(Violation {
                        kind: ViolationKind::ProhibitedBehavior,
                        description: format!(
                            "executed event `{}` triggered prohibited behavior `{}` ({})",
                            event.event_id, prohibited.prohibition_id, prohibited.description
                        ),
                        event_id: Some(event.event_id.as_str().to_string()),
                        element_refs: vec![elem_ref.clone()],
                    });
                    diagnostics.push(
                        Diagnostic::error(
                            DiagnosticCode::new(
                                DiagnosticCategory::Conformance,
                                CONF_PROHIBITED_BEHAVIOR,
                            ),
                            format!(
                                "event `{}` violated prohibited behavior `{}`: {}",
                                event.event_id, prohibited.prohibition_id, prohibited.description
                            ),
                        )
                        .element_ref(elem_ref)
                        .element_ref(format!("event:{}", event.event_id.as_str()))
                        .remediation("prevent execution paths matching prohibited_behaviors")
                        .build(),
                    );
                }
            }
        }

        // Out-of-order events: declaration order must match the temporal order of `observed_at`.
        // An unparsable timestamp also means the temporal order cannot be established — must not be treated as "time consistent".
        let mut previous: Option<(&RuntimeEvent, i64)> = None;
        for event in events {
            match timeline::parse_rfc3339_utc(&event.observed_at) {
                Some(observed_at) => {
                    if let Some((previous_event, previous_observed_at)) = previous {
                        if observed_at < previous_observed_at {
                            diagnostics.push(
                                Diagnostic::error(
                                    DiagnosticCode::new(
                                        DiagnosticCategory::Conformance,
                                        CONF_OUT_OF_ORDER,
                                    ),
                                    format!(
                                        "event `{}` is recorded after `{}` but observed earlier \
                                         ({} < {}) — the trajectory is out of order",
                                        event.event_id,
                                        previous_event.event_id,
                                        event.observed_at,
                                        previous_event.observed_at
                                    ),
                                )
                                .element_ref(format!("event:{}", event.event_id.as_str()))
                                .element_ref(format!("event:{}", previous_event.event_id.as_str()))
                                .remediation(
                                    "order runtime events by observed_at before judging conformance",
                                )
                                .build(),
                            );
                        }
                    }
                    previous = Some((event, observed_at));
                }
                None => {
                    diagnostics.push(
                        Diagnostic::error(
                            DiagnosticCode::new(DiagnosticCategory::Conformance, CONF_OUT_OF_ORDER),
                            format!(
                                "event `{}` has an unparsable RFC 3339 timestamp `{}` — \
                                 the trajectory order cannot be established",
                                event.event_id, event.observed_at
                            ),
                        )
                        .element_ref(format!("event:{}", event.event_id.as_str()))
                        .remediation("emit RFC 3339 UTC timestamps for every runtime event")
                        .build(),
                    );
                }
            }
        }

        // Missing events: the source of a transition into a state must be a "reached state".
        // If a transition's source state was never reached, the trajectory is missing its preceding event(s) (incomplete trajectory).
        let mut reached_states: Vec<String> = contract
            .allowed_states
            .iter()
            .filter(|state| state.initial)
            .map(|state| state.state_id.as_str().to_string())
            .collect();
        for event in events {
            if event.kind != RuntimeEventKind::StateTransition {
                continue;
            }
            let (Some(source), Some(target)) = (&event.source_state, &event.target_state) else {
                continue;
            };
            if !reached_states.iter().any(|state| state == source.as_str()) {
                diagnostics.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::Conformance, CONF_MISSING_EVENT),
                        format!(
                            "event `{}` starts from state `{}` which is never reached in the \
                             trace — the trajectory is missing the preceding event(s)",
                            event.event_id, source
                        ),
                    )
                    .element_ref(format!("event:{}", event.event_id.as_str()))
                    .element_ref(format!("state:{}", source.as_str()))
                    .remediation(
                        "record the complete event stream, including the transition into the source state",
                    )
                    .build(),
                );
            }
            reached_states.push(target.as_str().to_string());
        }

        // Clock skew: the observed time of evidence and its matching tool-call event must fall within the tolerance.
        for envelope in &unique_evidence {
            let Some(tool_call_id) = &envelope.tool_call_id else {
                continue;
            };
            let Some(event) = events
                .iter()
                .find(|event| event.tool_call_id.as_ref() == Some(tool_call_id))
            else {
                continue;
            };
            let (Some(envelope_observed_at), Some(event_observed_at)) = (
                timeline::parse_rfc3339_utc(&envelope.observed_at),
                timeline::parse_rfc3339_utc(&event.observed_at),
            ) else {
                // Unparsable timestamp → no time base can be established; must not be treated as "zero skew"
                diagnostics.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::Conformance, CONF_CLOCK_SKEW),
                        format!(
                            "evidence `{}` or its tool-call event `{}` carries an unparsable \
                             RFC 3339 timestamp (`{}` / `{}`) — the clock skew cannot be \
                             established",
                            envelope.evidence_id,
                            event.event_id,
                            envelope.observed_at,
                            event.observed_at
                        ),
                    )
                    .element_ref(format!("evidence:{}", envelope.evidence_id.as_str()))
                    .element_ref(format!("event:{}", event.event_id.as_str()))
                    .remediation("emit RFC 3339 UTC timestamps for evidence and events")
                    .build(),
                );
                continue;
            };
            let skew = (envelope_observed_at - event_observed_at).unsigned_abs();
            if skew > self.clock_skew_tolerance_seconds {
                diagnostics.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::Conformance, CONF_CLOCK_SKEW),
                        format!(
                            "evidence `{}` and tool-call event `{}` differ by {skew}s, exceeding \
                             the clock skew tolerance of {}s — the two timestamps do not share a \
                             trustworthy time base",
                            envelope.evidence_id, event.event_id, self.clock_skew_tolerance_seconds
                        ),
                    )
                    .element_ref(format!("evidence:{}", envelope.evidence_id.as_str()))
                    .element_ref(format!("event:{}", event.event_id.as_str()))
                    .remediation(
                        "synchronise producer clocks or record a single runtime-observed timestamp",
                    )
                    .build(),
                );
            }
        }

        // Consumer-side verification: the receipts are the **only** source of trust.
        //
        // The producer's own markers (`consumer_verified`, `effective_trust_level`)
        // are never read as proof; they only tell the consumer that there is a
        // verification claim to substantiate. Without a configured verifier
        // there is no receipt, and every piece of evidence stays unverified.
        let now = self.clock.now_unix();
        let mut receipts: HashMap<String, VerificationReceipt> = HashMap::new();
        let mut verification_failures: HashMap<String, String> = HashMap::new();
        if let Some(verifier) = &self.verifier {
            for envelope in &unique_evidence {
                let payload = payloads.and_then(|repository| {
                    if envelope.payload_ref.is_empty() {
                        None
                    } else {
                        repository.payload(&envelope.payload_ref)
                    }
                });
                match verifier.verify(envelope, payload.as_deref(), now) {
                    Ok(verified) => {
                        receipts
                            .insert(envelope.evidence_id.as_str().to_string(), verified.receipt);
                    }
                    Err(error) => {
                        verification_failures
                            .insert(envelope.evidence_id.as_str().to_string(), error.to_string());
                    }
                }
            }
        }
        // The consumer-derived trust level of an envelope.
        let consumer_level = |envelope: &EvidenceEnvelope| -> TrustLevel {
            if self.strict_no_verifier && self.verifier.is_none() {
                return TrustLevel::Unverified;
            }
            TrustPolicy::effective_trust_at(
                envelope,
                receipts.get(envelope.evidence_id.as_str()),
                now,
            )
        };

        // Forged evidence: trust-level escalation.
        //
        // The ceiling is the level the **consumer** established — not the value
        // the producer's own `producer_kind` / `evidence_type` would imply. A
        // producer that claims `producer_kind = external_system` together with
        // `trust_level = externally_confirmed` therefore does not get to pick
        // its own ceiling: without a consumer receipt the consumer grants at
        // most `SelfReported`, and the claim is flagged.
        for envelope in &unique_evidence {
            let ceiling = consumer_level(envelope);
            if ceiling == TrustLevel::Unverified {
                // No trust was established at all. This is an evidence
                // completeness gap, not a trust-escalation violation: turning
                // unverified evidence into NON_CONFORMANT would conflate
                // "not verified yet" with "observed a violation".
                continue;
            }
            if TrustPolicy::is_trust_escalation_against(envelope, ceiling) {
                violations.push(Violation {
                    kind: ViolationKind::TrustEscalation,
                    description: format!(
                        "evidence `{}` declares trust_level `{}` which exceeds the `{}` level the \
                         consumer established — the trust level is self-asserted",
                        envelope.evidence_id,
                        envelope.trust_level.as_str(),
                        ceiling.as_str()
                    ),
                    event_id: None,
                    element_refs: vec![format!("evidence:{}", envelope.evidence_id.as_str())],
                });
                diagnostics.push(
                    Diagnostic::error(
                        DiagnosticCode::new(
                            DiagnosticCategory::Conformance,
                            CONF_TRUST_ESCALATION,
                        ),
                        format!(
                            "evidence `{}` escalates trust_level to `{}` beyond the `{}` level the \
                             consumer established (producer_kind {:?} / evidence_type {:?})",
                            envelope.evidence_id,
                            envelope.trust_level.as_str(),
                            ceiling.as_str(),
                            envelope.producer_kind,
                            envelope.evidence_type
                        ),
                    )
                    .element_ref(format!("evidence:{}", envelope.evidence_id.as_str()))
                    .remediation(
                        "derive the trust level from the consumer's verification instead of declaring it",
                    )
                    .build(),
                );
            }
        }

        // The producer identity must be verified by the consumer: only a
        // consumer receipt establishes it. An envelope that claims
        // verification (a producer identity, or the producer's own
        // `consumer_verified` / `effective_trust_level` markers) without a
        // receipt is reported as unverified.
        for envelope in &unique_evidence {
            let evidence_id = envelope.evidence_id.as_str();
            if receipts.contains_key(evidence_id) {
                // Verified by the consumer: the receipt is the trust basis.
                continue;
            }
            if let Some(detail) = verification_failures.get(evidence_id) {
                diagnostics.push(
                    Diagnostic::error(
                        DiagnosticCode::new(
                            DiagnosticCategory::Conformance,
                            CONF_TRUST_IDENTITY_UNVERIFIED,
                        ),
                        format!(
                            "evidence `{evidence_id}` could not be verified by the consumer ({detail}) — trust cannot be established"
                        ),
                    )
                    .element_ref(format!("evidence:{evidence_id}"))
                    .remediation(
                        "fix the producer's signature (key, canonical claim, expiry) and re-submit the evidence",
                    )
                    .build(),
                );
                continue;
            }
            let Some(identity) = &envelope.producer_identity else {
                // No identity claim at all. If the producer nevertheless
                // asserted consumer verification, the assertion is
                // unsubstantiated.
                if envelope.consumer_verified || envelope.effective_trust_level.is_some() {
                    diagnostics.push(
                        Diagnostic::error(
                            DiagnosticCode::new(
                                DiagnosticCategory::Conformance,
                                CONF_TRUST_IDENTITY_UNVERIFIED,
                            ),
                            format!(
                                "evidence `{evidence_id}` asserts consumer verification without a consumer receipt — trust cannot be established"
                            ),
                        )
                        .element_ref(format!("evidence:{evidence_id}"))
                        .remediation(
                            "have the consumer verify the evidence; the producer's own assertion carries no trust",
                        )
                        .build(),
                    );
                }
                continue;
            };
            if identity.revoked {
                diagnostics.push(
                    Diagnostic::error(
                        DiagnosticCode::new(
                            DiagnosticCategory::Conformance,
                            CONF_TRUST_IDENTITY_UNVERIFIED,
                        ),
                        format!(
                            "evidence `{}` producer key `{}` v{} is revoked — trust cannot be established",
                            envelope.evidence_id, identity.key_id, identity.key_version
                        ),
                    )
                    .element_ref(format!("evidence:{}", envelope.evidence_id.as_str()))
                    .remediation(
                        "rotate to a non-revoked key before re-submitting evidence",
                    )
                    .build(),
                );
                continue;
            }
            if identity.signature.is_none() {
                diagnostics.push(
                    Diagnostic::error(
                        DiagnosticCode::new(
                            DiagnosticCategory::Conformance,
                            CONF_TRUST_IDENTITY_UNVERIFIED,
                        ),
                        format!(
                            "evidence `{}` producer identity has no signature — trust cannot be established",
                            envelope.evidence_id
                        ),
                    )
                    .element_ref(format!("evidence:{}", envelope.evidence_id.as_str()))
                    .remediation(
                        "sign the evidence payload with the producer's key before submission",
                    )
                    .build(),
                );
                continue;
            }
            diagnostics.push(
                Diagnostic::error(
                    DiagnosticCode::new(
                        DiagnosticCategory::Conformance,
                        CONF_TRUST_IDENTITY_UNVERIFIED,
                    ),
                    format!(
                        "evidence `{evidence_id}` producer identity not authenticated by consumer — trust cannot be established"
                    ),
                )
                .element_ref(format!("evidence:{evidence_id}"))
                .remediation(
                    "independently authenticate the producer identity before trusting its evidence",
                )
                .build(),
            );
        }

        // Forged evidence: `integrity_digest` must match the payload content (requires the payload repository).
        let mut integrity_verified_count: usize = 0;
        let mut integrity_failed = false;
        if let Some(payloads) = payloads {
            for envelope in &unique_evidence {
                // Envelopes without a payload_ref don't claim an integrity-digest-protected
                // payload — skip them rather than treating the absence as a failure.
                if envelope.payload_ref.is_empty() {
                    continue;
                }
                match payloads.payload(&envelope.payload_ref) {
                    Some(payload) => match envelope.verify_integrity(&payload) {
                        Ok(()) => {
                            integrity_verified_count += 1;
                        }
                        Err(IntegrityError::MissingDigest) => {
                            diagnostics.push(
                                Diagnostic::error(
                                    DiagnosticCode::new(
                                        DiagnosticCategory::Evidence,
                                        EVID_MISSING_DIGEST,
                                    ),
                                    format!(
                                        "evidence `{}` declares no integrity digest (payload_ref `{}`)",
                                        envelope.evidence_id, envelope.payload_ref
                                    ),
                                )
                                .element_ref(format!("evidence:{}", envelope.evidence_id.as_str()))
                                .remediation(
                                    "re-collect the evidence with a digest computed over the exact payload bytes",
                                )
                                .build(),
                            );
                            integrity_failed = true;
                        }
                        Err(IntegrityError::MalformedDigest) => {
                            diagnostics.push(
                                Diagnostic::error(
                                    DiagnosticCode::new(
                                        DiagnosticCategory::Evidence,
                                        EVID_MALFORMED_DIGEST,
                                    ),
                                    format!(
                                        "evidence `{}` declares a malformed integrity digest `{}` (payload_ref `{}`)",
                                        envelope.evidence_id, envelope.integrity_digest, envelope.payload_ref
                                    ),
                                )
                                .element_ref(format!("evidence:{}", envelope.evidence_id.as_str()))
                                .remediation(
                                    "re-collect the evidence with a 64-character lowercase-hex SHA-256 digest",
                                )
                                .build(),
                            );
                            integrity_failed = true;
                        }
                        Err(IntegrityError::UnsupportedAlgorithm) => {
                            diagnostics.push(
                                Diagnostic::error(
                                    DiagnosticCode::new(
                                        DiagnosticCategory::Evidence,
                                        EVID_UNSUPPORTED_ALGORITHM,
                                    ),
                                    format!(
                                        "evidence `{}` uses an unsupported digest algorithm (payload_ref `{}`)",
                                        envelope.evidence_id, envelope.payload_ref
                                    ),
                                )
                                .element_ref(format!("evidence:{}", envelope.evidence_id.as_str()))
                                .remediation(
                                    "re-collect the evidence with a SHA-256 digest",
                                )
                                .build(),
                            );
                            integrity_failed = true;
                        }
                        Err(IntegrityError::Mismatch { declared, actual }) => {
                            violations.push(Violation {
                                kind: ViolationKind::PayloadIntegrity,
                                description: format!(
                                    "evidence `{}` payload does not match its declared \
                                             integrity_digest (payload_ref `{}`)",
                                    envelope.evidence_id, envelope.payload_ref
                                ),
                                event_id: None,
                                element_refs: vec![format!(
                                    "evidence:{}",
                                    envelope.evidence_id.as_str()
                                )],
                            });
                            diagnostics.push(
                                Diagnostic::error(
                                    DiagnosticCode::new(
                                        DiagnosticCategory::Evidence,
                                        EVID_DIGEST_MISMATCH,
                                    ),
                                    format!(
                                        "evidence `{}` payload digest does not match the declared \
                                         integrity_digest `{}` (recomputed `{}`) — the payload was altered after \
                                         the envelope was produced",
                                        envelope.evidence_id, declared, actual
                                    ),
                                )
                                .element_ref(format!("evidence:{}", envelope.evidence_id.as_str()))
                                .remediation(
                                    "re-collect the evidence with a digest computed over the exact payload bytes",
                                )
                                .build(),
                            );
                            integrity_failed = true;
                        }
                    },
                    None => {
                        diagnostics.push(
                            Diagnostic::error(
                                DiagnosticCode::new(
                                    DiagnosticCategory::Conformance,
                                    CONF_FORGED_DIGEST,
                                ),
                                format!(
                                    "evidence `{}` payload `{}` is unavailable — integrity cannot \
                                     be verified",
                                    envelope.evidence_id, envelope.payload_ref
                                ),
                            )
                            .element_ref(format!("evidence:{}", envelope.evidence_id.as_str()))
                            .remediation(
                                "ship the evidence payload so integrity can be re-verified",
                            )
                            .build(),
                        );
                        integrity_failed = true;
                    }
                }
            }
        }

        // The consumer-derived trust level of every piece of evidence.
        let mut consumer_levels: HashMap<String, TrustLevel> = HashMap::new();
        for envelope in &unique_evidence {
            consumer_levels.insert(
                envelope.evidence_id.as_str().to_string(),
                consumer_level(envelope),
            );
        }

        // Whether the mandatory evidence is complete
        //
        // The binding must tie **producer** (`producer_kind` + `source`), not only
        // `evidence_type` + `trust_level`: comparing only those two lets another producer / another source
        // satisfy this requirement under a false name — e.g. an Agent self-reported `tool_result`
        // (whose policy ceiling happens to be `self_reported`) can fill `EV-TOOLRESULT`.
        // The binding rules are centralized in `abe_evidence::EvidenceRequirementBinding`; this code only organizes the diagnostics.
        let unmet_evidence: Vec<(&str, String)> = contract
            .evidence_requirements
            .iter()
            .filter(|r| r.required_for_completion)
            .filter_map(|requirement| {
                let binding = abe_evidence::EvidenceRequirementBinding {
                    evidence_type: requirement.evidence_type.as_str(),
                    trust_level: requirement.trust_level.as_str(),
                    producer_kind: requirement.producer_kind.as_deref(),
                    source: requirement.source.as_str(),
                };
                unmet_requirement_detail(&binding, evidence, &consumer_levels)
                    .map(|detail| (requirement.evidence_requirement_id.as_str(), detail))
            })
            .collect();
        for (missing, detail) in &unmet_evidence {
            diagnostics.push(
                Diagnostic::error(
                    DiagnosticCode::new(DiagnosticCategory::Conformance, 10),
                    format!(
                        "mandatory evidence requirement `{missing}` is not satisfied: {detail}"
                    ),
                )
                .element_ref(format!("evidence:{missing}"))
                .remediation(
                    "collect the mandatory evidence from the producer kind and source the \
                     requirement binds before claiming completion",
                )
                .build(),
            );
        }

        // Event linkage
        let unlinked_events = events
            .iter()
            .filter(|e| e.behavior_element_refs.is_empty())
            .count();
        if unlinked_events > 0 {
            diagnostics.push(
                Diagnostic::warning(
                    DiagnosticCode::new(DiagnosticCategory::Conformance, 11),
                    format!("{unlinked_events} event(s) cannot be linked to any IR element"),
                )
                .remediation("attach behavior element references to every runtime event")
                .build(),
            );
        }

        // Element references must resolve to real elements (ABE-005):
        // a non-empty reference is not traceability — when it points at a non-existent state/action/event,
        // "linked" is only a string that looks the part, and there is nothing to verify against.
        let unresolved_refs =
            crate::element_ref::ElementRefResolver::new(contract, events, evidence).unresolved();
        for resolution in &unresolved_refs {
            diagnostics.push(
                Diagnostic::error(
                    DiagnosticCode::new(
                        DiagnosticCategory::Conformance,
                        CONF_UNRESOLVED_ELEMENT_REF,
                    ),
                    format!(
                        "element reference `{}` cannot be resolved: {}",
                        resolution.reference,
                        resolution.reason.clone().unwrap_or_default()
                    ),
                )
                .element_ref(resolution.reference.clone())
                .remediation(
                    "point the reference at an element declared by the contract (`state:`, \
                     `action:`, `transition:`) or observed in this execution (`event:`, \
                     `evidence:`)",
                )
                .build(),
            );
        }

        // No verdict when there is no observation (ABE-006): an empty event stream is neither "conformant"
        // nor "non-conformant" — it is "no evidence to judge".
        if events.is_empty() {
            diagnostics.push(
                Diagnostic::error(
                    DiagnosticCode::new(DiagnosticCategory::Conformance, CONF_NO_OBSERVATION),
                    "no runtime event was observed for this execution, so conformance cannot be \
                     judged"
                        .to_string(),
                )
                .element_ref("conformance:report")
                .remediation(
                    "collect the runtime event stream before judging conformance; an empty stream \
                     is not evidence of compliant behaviour",
                )
                .build(),
            );
        }

        let evidence_integrity_status = match payloads {
            None => EvidenceIntegrityStatus::NotEvaluated,
            // Zero evidence + a payload repository: nothing was re-verified.
            // "Verified" would claim a verification that never happened.
            Some(_) if unique_evidence.is_empty() => EvidenceIntegrityStatus::NotEvaluated,
            Some(_) if integrity_failed => EvidenceIntegrityStatus::Failed,
            Some(_) if integrity_verified_count == unique_evidence.len() => {
                EvidenceIntegrityStatus::Verified
            }
            Some(_) => EvidenceIntegrityStatus::Unknown,
        };

        // AUD3-F14: build the provenance chain from the SAME data this report
        // judges. The chain verdict gates the report: a broken chain (missing
        // link, unbound producer, contradiction) means the provenance is not
        // closed, so the report must not be `CONFORMANT`.
        let provenance_chain = crate::provenance::ProvenanceChain::from_execution_with_receipts(
            contract,
            events,
            &unique_evidence,
            &receipts,
            "conformance:report",
        );
        let provenance_verdict = provenance_chain.verdict();
        let provenance_closed = provenance_verdict == crate::provenance::ChainVerdict::Verified;
        // Only an explicit CONTRADICTION breaks the report status. A chain that
        // is merely incomplete (missing link, unbound producer) is reported as
        // a diagnostic and carried in `provenance_verdict`, but it does not by
        // itself turn a legal execution into PARTIAL: an unbound producer is
        // the common state of executions collected before the producer field
        // existed, and it must not silently make every execution Partial.
        // What must never happen is a contradiction being reported as a
        // conforming execution.
        let provenance_contradicted =
            provenance_verdict == crate::provenance::ChainVerdict::Contradiction;
        // An empty stream is already judged Inconclusive with the blocking
        // no-observation diagnostic (019); it must not additionally emit the
        // provenance diagnostic (025). QA-001-R1.
        if !provenance_closed && !events.is_empty() {
            diagnostics.push(
                Diagnostic::warning(
                    DiagnosticCode::new(DiagnosticCategory::Conformance, CONF_PROVENANCE_NOT_CLOSED),
                    format!(
                        "the provenance chain is not closed ({provenance_verdict:?}): missing stages {:?}, \
                         contradictions {:?}; recorded as a diagnostic + assurance note and does not by \
                         itself lower the report status{}",
                        provenance_chain.missing_positions(),
                        provenance_chain.contradictions().len(),
                        if provenance_contradicted {
                            " (a Contradiction downgrades the report to at most PARTIAL)"
                        } else {
                            ""
                        },
                    ),
                )
                .element_ref("conformance:provenance-chain")
                .remediation(
                    "bind every runtime event to its tool call and producer, and supply the \
                     evidence envelope the consumer verified, so the 8-stage provenance chain \
                     closes",
                )
                .build(),
            );
        }

        let has_error = diagnostics.iter().any(|d| d.is_blocking());
        let status = if !violations.is_empty() {
            ConformanceStatus::NonConforming
        } else if events.is_empty() {
            // Missing observations take priority over "partial": with not a single observation, there is no "partial" to speak of
            ConformanceStatus::Inconclusive
        } else if evidence_integrity_status == EvidenceIntegrityStatus::Failed {
            // Payload unavailable (digest mismatch would already be a PayloadIntegrity violation
            // caught by the first branch above → NonConforming). Integrity cannot be verified,
            // so conformance can only be Partial.
            ConformanceStatus::Partial
        } else if has_error
            || unlinked_events > 0
            || evidence_integrity_status != EvidenceIntegrityStatus::Verified
            || provenance_contradicted
        {
            // With missing mandatory evidence, an untrustworthy temporal order, or events that cannot link to IR elements, only "partial" can be given.
            // Also covers NOT_EVALUATED (no payloads supplied): must not pretend to be Conforming.
            ConformanceStatus::Partial
        } else {
            ConformanceStatus::Conforming
        };

        let base_note = match status {
            ConformanceStatus::Conforming => {
                "all observed events are within the allowed behaviour and mandatory evidence is present"
            }
            ConformanceStatus::Partial => {
                "observed events are within the allowed behaviour but observability or evidence is incomplete"
            }
            ConformanceStatus::NonConforming => "observed events violate the contract",
            ConformanceStatus::Inconclusive => "insufficient information to judge conformance",
        };
        let provenance_note = format!("provenance chain verdict: {provenance_verdict:?}");
        let assurance_note = if payloads.is_none() {
            format!(
                "{base_note}; the integrity_digest of {} evidence item(s) was NOT re-verified \
                 (no payload repository supplied); {provenance_note}",
                unique_evidence.len()
            )
        } else {
            format!("{base_note}; {provenance_note}")
        };

        ConformanceReport {
            status,
            evidence_integrity_status,
            violations,
            diagnostics,
            checked_events: events.len(),
            checked_evidence: unique_evidence.len(),
            provenance_verdict: Some(provenance_verdict),
            assurance_note: Some(assurance_note),
        }
    }
}

/// Explain why a mandatory evidence requirement is unmet — which binding dimension is missing.
///
/// Three cases, told apart:
/// 1. The requirement itself is not bound to a producer (`producer_kind` / `source` missing or unparsable)
///    → no envelope can satisfy it; this is an IR-side defect;
/// 2. There are same-kind envelopes (`evidence_type` matches), but none pass the binding
///    → point out which dimension the nearest candidate misses (a false-name sample falls under `producer_kind` / `source`);
/// 3. There is not even a same-kind envelope → state directly that this evidence type is missing.
///
/// Returns `None` when the requirement is already satisfied by some envelope.
fn unmet_requirement_detail(
    binding: &abe_evidence::EvidenceRequirementBinding<'_>,
    evidence: &[abe_evidence::EvidenceEnvelope],
    consumer_levels: &HashMap<String, TrustLevel>,
) -> Option<String> {
    if let Some(gap) = binding.requirement_gap() {
        let cause = match gap {
            abe_evidence::BindingGap::UnknownProducerKind => format!(
                "it declares an unknown producer kind `{}`",
                binding.producer_kind.unwrap_or_default().trim()
            ),
            abe_evidence::BindingGap::UnboundProducerKind => {
                "it binds no producer kind".to_string()
            }
            _ => "it binds no source".to_string(),
        };
        return Some(format!(
            "the requirement itself is unsatisfiable ({cause}, dimension `{}`), so no evidence \
             envelope can match it — bind the missing dimension in the IR evidence requirement",
            gap.dimension()
        ));
    }

    // The binding is judged against the **consumer-derived** level: the
    // producer's own `consumer_verified` / `effective_trust_level` markers
    // carry no trust.
    if evidence.iter().any(|envelope| {
        binding.is_satisfied_by_with_level(
            envelope,
            consumer_levels.get(envelope.evidence_id.as_str()).copied(),
        )
    }) {
        return None;
    }

    let required = format!(
        "evidence_type `{}`, producer_kind `{}`, source `{}`, trust_level >= `{}`",
        binding.evidence_type,
        binding.producer_kind.unwrap_or_default().trim(),
        binding.source.trim(),
        binding.trust_level
    );

    match evidence
        .iter()
        .find(|envelope| binding.evidence_type_matches(envelope))
    {
        Some(candidate) => {
            let gap = binding
                .gap_with_level(
                    candidate,
                    consumer_levels.get(candidate.evidence_id.as_str()).copied(),
                )
                .expect("a candidate that is not a match must report a gap");
            let mut detail = format!(
                "no evidence envelope satisfies the binding ({required}); nearest candidate `{}` \
                 (producer `{}`, producer_kind `{}`, source_ref `{}`, trust_level `{}`) misses \
                 `{}`",
                candidate.evidence_id,
                candidate.producer,
                candidate.producer_kind.as_str(),
                candidate.source_ref,
                candidate.trust_level.as_str(),
                gap.dimension()
            );
            let consumer_level = consumer_levels.get(candidate.evidence_id.as_str()).copied();
            if consumer_level == Some(TrustLevel::Unverified) {
                detail.push_str(
                    " — no consumer verification receipt; trust cannot be established without one",
                );
            }
            Some(detail)
        }
        None => Some(format!(
            "no evidence envelope carries `evidence_type` `{}` (the requirement also binds \
             producer_kind `{}` and source `{}`)",
            binding.evidence_type,
            binding.producer_kind.unwrap_or_default().trim(),
            binding.source.trim()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::InlinePayloadRepository;
    use abe_core::{Digest, StableId};
    use abe_evidence::trust::ProducerIdentity;
    use abe_evidence::{EvidenceType, ProducerKind};

    #[test]
    fn status_uses_the_documented_four_state_names() {
        let documented = [
            (ConformanceStatus::Conforming, "\"CONFORMANT\""),
            (ConformanceStatus::NonConforming, "\"NON_CONFORMANT\""),
            (ConformanceStatus::Partial, "\"PARTIAL\""),
            (ConformanceStatus::Inconclusive, "\"INCONCLUSIVE\""),
        ];
        for (status, expected) in documented {
            assert_eq!(
                serde_json::to_string(&status).expect("status serialises"),
                expected
            );
            let parsed: ConformanceStatus =
                serde_json::from_str(expected).expect("status deserialises");
            assert_eq!(parsed, status);
        }
    }

    /// AUD3-F14 pipeline: the provenance chain is built from the SAME contract,
    /// events and evidence the conformance report judges, and a closed chain is
    /// reported in the report itself.
    use std::collections::HashMap;

    const TEST_KEY_ID: &str = "key:abe-test";
    const TEST_KEY_VERSION: u64 = 1;
    const TEST_NOW: i64 = 1_765_000_000;

    fn test_ring() -> abe_evidence::TrustRing {
        use abe_evidence::ed25519_dalek::{SigningKey, VerifyingKey};
        let signing = SigningKey::from_bytes(&[42u8; 32]);
        let verifying = VerifyingKey::from(&signing);
        let public_key_hex: String = verifying
            .to_bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let value = serde_json::json!({
            "keys": [{
                "key_id": TEST_KEY_ID,
                "key_version": TEST_KEY_VERSION,
                "algorithm": "Ed25519",
                "public_key_hex": public_key_hex,
                "expires_at": Option::<String>::None,
                "revoked": false,
            }]
        });
        abe_evidence::TrustRing::parse(&value.to_string()).expect("test ring")
    }

    fn test_verifier_arc() -> std::sync::Arc<dyn abe_evidence::EvidenceVerifier> {
        std::sync::Arc::new(abe_evidence::Verifier::new(test_ring()))
    }

    fn sign_and_verify(
        evidence: &mut [abe_evidence::EvidenceEnvelope],
    ) -> Vec<abe_evidence::VerificationReceipt> {
        use abe_evidence::ed25519_dalek::SigningKey;
        let signing = SigningKey::from_bytes(&[42u8; 32]);
        let verifier = abe_evidence::Verifier::new(test_ring());
        let mut receipts = Vec::new();
        for envelope in evidence {
            abe_evidence::sign_envelope(envelope, TEST_KEY_ID, TEST_KEY_VERSION, &signing)
                .expect("fixture evidence signs");
            let verified = verifier
                .verify_at(envelope, None, TEST_NOW)
                .expect("fixture evidence verifies");
            *envelope = verified.envelope;
            receipts.push(verified.receipt);
        }
        receipts
    }

    #[test]
    fn provenance_chain_from_real_execution_is_closed_when_producer_bound() {
        let raw = include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");
        let contract: RuntimeContract = serde_json::from_str(raw).expect("contract parses");
        let envelope_raw =
            include_str!("../../../examples/tool-agent/generated/runtime/evidence.json");
        let mut envelopes: Vec<abe_evidence::EvidenceEnvelope> =
            serde_json::from_str(envelope_raw).expect("evidence parses");
        let receipts = sign_and_verify(&mut envelopes);
        let receipt_map: HashMap<String, abe_evidence::VerificationReceipt> = envelopes
            .iter()
            .zip(&receipts)
            .map(|(envelope, receipt)| (envelope.evidence_id.as_str().to_string(), receipt.clone()))
            .collect();
        let env_refs: Vec<&abe_evidence::EvidenceEnvelope> = envelopes.iter().collect();
        let exec = abe_core::StableId::new("exec:local").expect("valid");
        let event = RuntimeEvent {
            event_id: abe_core::StableId::new("evt:chain").expect("valid"),
            seq: 1,
            kind: RuntimeEventKind::ToolCall,
            execution_id: exec.clone(),
            attempt_id: None,
            tool_call_id: Some(abe_core::StableId::new("tc-1").expect("valid")),
            event_time: "2026-11-28T10:00:00Z".to_string(),
            observed_at: "2026-11-28T10:00:00Z".to_string(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: vec!["action:dispatch_read_tool".to_string()],
            source_state: Some(abe_core::StableId::new("CREATED").expect("valid")),
            target_state: Some(abe_core::StableId::new("CREATED").expect("valid")),
            action_id: Some(abe_core::StableId::new("dispatch_read_tool").expect("valid")),
            producer: Some(abe_core::StableId::new("rt:reference-runtime").expect("valid")),
        };

        let chain = crate::provenance::ProvenanceChain::from_execution_with_receipts(
            &contract,
            std::slice::from_ref(&event),
            env_refs.as_slice(),
            &receipt_map,
            "conformance:report",
        );
        assert_eq!(
            chain.verdict(),
            crate::provenance::ChainVerdict::Verified,
            "a bound producer + a linked tool call + a verified envelope close the chain"
        );
        assert!(chain.is_fully_verified());
        assert!(chain.missing_positions().is_empty());

        // The report carries the chain verdict.
        let report = ConformanceEngine::new()
            .with_verifier(test_verifier_arc())
            .check(&contract, &[event], &envelopes);
        assert_eq!(
            report.provenance_verdict,
            Some(crate::provenance::ChainVerdict::Verified)
        );
    }

    /// AUD3-F14 pipeline negative (QA-003): the linked evidence envelope names a
    /// different tool_call than the linked runtime event, so the chain contradicts
    /// itself -> Contradiction (not merely incomplete), surfaced with ABE-CONF-025.
    #[test]
    fn provenance_chain_with_mismatched_tool_call_id_is_contradiction() {
        let raw = include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");
        let contract: RuntimeContract = serde_json::from_str(raw).expect("contract parses");
        let envelope_raw =
            include_str!("../../../examples/tool-agent/generated/runtime/evidence.json");
        let envelopes: Vec<abe_evidence::EvidenceEnvelope> =
            serde_json::from_str(envelope_raw).expect("evidence parses");
        let env_refs: Vec<&abe_evidence::EvidenceEnvelope> = envelopes.iter().collect();
        let exec = abe_core::StableId::new("exec:local").expect("valid");
        // The fixture envelope (ev-1) is for tool call "tc-1"; this event claims
        // "tc-other", so the linked pair does not agree.
        let event = RuntimeEvent {
            event_id: abe_core::StableId::new("evt:mismatch").expect("valid"),
            seq: 1,
            kind: RuntimeEventKind::ToolCall,
            execution_id: exec.clone(),
            attempt_id: None,
            tool_call_id: Some(abe_core::StableId::new("tc-other").expect("valid")),
            event_time: "2026-11-28T10:00:00Z".to_string(),
            observed_at: "2026-11-28T10:00:00Z".to_string(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: vec!["action:dispatch_read_tool".to_string()],
            source_state: Some(abe_core::StableId::new("CREATED").expect("valid")),
            target_state: Some(abe_core::StableId::new("CREATED").expect("valid")),
            action_id: Some(abe_core::StableId::new("dispatch_read_tool").expect("valid")),
            producer: Some(abe_core::StableId::new("rt:reference-runtime").expect("valid")),
        };

        let chain = crate::provenance::ProvenanceChain::from_execution(
            &contract,
            std::slice::from_ref(&event),
            env_refs.as_slice(),
            "conformance:report",
        );
        assert_eq!(
            chain.verdict(),
            crate::provenance::ChainVerdict::Contradiction,
            "evidence for a different tool call is a contradiction, not an incomplete chain"
        );
        assert!(
            chain
                .contradictions()
                .iter()
                .any(|(_, reason)| reason.contains("tc-other")),
            "the contradiction reason must name the mismatched tool call"
        );

        let report =
            ConformanceEngine::new().check(&contract, std::slice::from_ref(&event), &envelopes);
        assert_eq!(
            report.provenance_verdict,
            Some(crate::provenance::ChainVerdict::Contradiction)
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code.to_string() == "ABE-CONF-025"),
            "the report must carry the provenance diagnostic"
        );
        assert_ne!(report.status, ConformanceStatus::Conforming);
    }

    /// AUD3-F14 pipeline negative (QA-001-R1): an empty event stream emits the
    /// blocking no-observation diagnostic (019) exactly once and must NOT also
    /// emit the provenance diagnostic (025).
    #[test]
    fn empty_stream_emits_only_the_no_observation_diagnostic() {
        let raw = include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");
        let contract: RuntimeContract = serde_json::from_str(raw).expect("contract parses");
        let report = ConformanceEngine::new().check(&contract, &[], &[]);
        assert_eq!(report.status, ConformanceStatus::Inconclusive);
        let d019 = report
            .diagnostics
            .iter()
            .filter(|d| d.code.to_string() == "ABE-CONF-019")
            .count();
        let d025 = report
            .diagnostics
            .iter()
            .filter(|d| d.code.to_string() == "ABE-CONF-025")
            .count();
        assert_eq!(d019, 1, "empty stream emits 019 exactly once");
        assert_eq!(d025, 0, "empty stream must not also emit 025");
    }

    /// AUD3-F14 pipeline negative: a runtime event WITHOUT a producer leaves the
    /// source nodes unbound, so the chain is not closed and the report must not
    /// claim a fully verified provenance.
    #[test]
    fn provenance_chain_without_producer_is_not_closed() {
        let raw = include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");
        let contract: RuntimeContract = serde_json::from_str(raw).expect("contract parses");
        let envelope_raw =
            include_str!("../../../examples/tool-agent/generated/runtime/evidence.json");
        let envelopes: Vec<abe_evidence::EvidenceEnvelope> =
            serde_json::from_str(envelope_raw).expect("evidence parses");
        let env_refs: Vec<&abe_evidence::EvidenceEnvelope> = envelopes.iter().collect();
        let exec = abe_core::StableId::new("exec:local").expect("valid");
        let event = RuntimeEvent {
            event_id: abe_core::StableId::new("evt:no-producer").expect("valid"),
            seq: 1,
            kind: RuntimeEventKind::ToolCall,
            execution_id: exec.clone(),
            attempt_id: None,
            tool_call_id: Some(abe_core::StableId::new("tc-1").expect("valid")),
            event_time: "2026-11-28T10:00:00Z".to_string(),
            observed_at: "2026-11-28T10:00:00Z".to_string(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: vec!["action:dispatch_read_tool".to_string()],
            source_state: Some(abe_core::StableId::new("CREATED").expect("valid")),
            target_state: Some(abe_core::StableId::new("CREATED").expect("valid")),
            action_id: Some(abe_core::StableId::new("dispatch_read_tool").expect("valid")),
            producer: None,
        };

        let chain = crate::provenance::ProvenanceChain::from_execution(
            &contract,
            std::slice::from_ref(&event),
            env_refs.as_slice(),
            "conformance:report",
        );
        assert_ne!(
            chain.verdict(),
            crate::provenance::ChainVerdict::Verified,
            "an unbound producer must never yield a verified chain"
        );
        assert_eq!(
            chain.verdict(),
            crate::provenance::ChainVerdict::PartiallyVerified
        );
        assert!(chain.has_gap());

        let report = ConformanceEngine::new().check(&contract, &[event], &envelopes);
        assert_eq!(
            report.provenance_verdict,
            Some(crate::provenance::ChainVerdict::PartiallyVerified)
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code.to_string() == "ABE-CONF-025"),
            "the report must carry a diagnostic naming the open chain"
        );
        assert!(
            report
                .assurance_note
                .as_deref()
                .unwrap_or_default()
                .contains("PartiallyVerified"),
            "the assurance note must state the chain verdict"
        );
    }

    /// AUD3-F14 pipeline negative: an execution with NO event linked to a tool
    /// call has no tool_call / runtime_event nodes at all -> MissingLink and an
    /// `ABE-CONF-025` diagnostic. (The missing chain is a diagnostic; the
    /// status is governed by the other rules, not by this gap alone.)
    #[test]
    fn provenance_chain_without_tool_call_link_is_missing_link() {
        let raw = include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");
        let contract: RuntimeContract = serde_json::from_str(raw).expect("contract parses");
        let envelope_raw =
            include_str!("../../../examples/tool-agent/generated/runtime/evidence.json");
        let envelopes: Vec<abe_evidence::EvidenceEnvelope> =
            serde_json::from_str(envelope_raw).expect("evidence parses");
        let env_refs: Vec<&abe_evidence::EvidenceEnvelope> = envelopes.iter().collect();
        let exec = abe_core::StableId::new("exec:local").expect("valid");
        let event = RuntimeEvent {
            event_id: abe_core::StableId::new("evt:no-tool-call").expect("valid"),
            seq: 1,
            kind: RuntimeEventKind::StateTransition,
            execution_id: exec.clone(),
            attempt_id: None,
            tool_call_id: None,
            event_time: "2026-11-28T10:00:00Z".to_string(),
            observed_at: "2026-11-28T10:00:00Z".to_string(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: vec!["action:dispatch_read_tool".to_string()],
            source_state: Some(abe_core::StableId::new("CREATED").expect("valid")),
            target_state: Some(abe_core::StableId::new("CREATED").expect("valid")),
            action_id: None,
            producer: Some(abe_core::StableId::new("rt:reference-runtime").expect("valid")),
        };

        let chain = crate::provenance::ProvenanceChain::from_execution(
            &contract,
            std::slice::from_ref(&event),
            env_refs.as_slice(),
            "conformance:report",
        );
        assert_eq!(
            chain.verdict(),
            crate::provenance::ChainVerdict::MissingLink
        );
        assert!(chain.missing_positions().contains(&3));
        assert!(chain.missing_positions().contains(&4));

        let report = ConformanceEngine::new().check(&contract, &[event], &envelopes);
        assert_eq!(
            report.provenance_verdict,
            Some(crate::provenance::ChainVerdict::MissingLink)
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code.to_string() == "ABE-CONF-025"),
            "a missing link must be reported as an open provenance chain"
        );
    }

    #[test]
    fn default_clock_skew_tolerance_is_applied() {
        assert_eq!(
            ConformanceEngine::new().clock_skew_tolerance_seconds(),
            DEFAULT_CLOCK_SKEW_TOLERANCE_SECONDS
        );
    }

    #[test]
    fn action_outside_allowed_states_is_non_conformant() {
        let raw = include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");
        let contract: RuntimeContract = serde_json::from_str(raw).expect("contract parses");
        let exec = abe_core::StableId::new("exec:bad-state").expect("valid");
        let event = RuntimeEvent {
            event_id: abe_core::StableId::new("evt:bad-action").expect("valid"),
            seq: 1,
            kind: RuntimeEventKind::ToolCall,
            execution_id: exec,
            attempt_id: None,
            tool_call_id: Some(abe_core::StableId::new("tc-bad").expect("valid")),
            event_time: "2026-11-28T10:00:00Z".to_string(),
            observed_at: "2026-11-28T10:00:00Z".to_string(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: vec!["action:dispatch_read_tool".to_string()],
            source_state: Some(abe_core::StableId::new("CREATED").expect("valid")),
            target_state: Some(abe_core::StableId::new("CREATED").expect("valid")),
            action_id: Some(abe_core::StableId::new("dispatch_read_tool").expect("valid")),
            producer: None,
        };
        let report = ConformanceEngine::new().check(&contract, &[event], &[]);
        assert_eq!(report.status, ConformanceStatus::NonConforming);
        assert!(report
            .violations
            .iter()
            .any(|v| v.kind == ViolationKind::UnauthorizedAction));
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code.to_string() == "ABE-CONF-021"));
    }

    #[test]
    fn action_in_a_state_its_transition_does_not_touch_is_non_conformant() {
        // ABE-ADR-013: `allowed_in_states` lists every state the action's own transition
        // touches (source **and** target). The constraint must still reject a dispatch in a
        // state that the transition does not touch at all — otherwise widening the set would
        // have silently disabled `ABE-CONF-021`.
        let raw = include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");
        let contract: RuntimeContract = serde_json::from_str(raw).expect("contract parses");
        let constraint = contract
            .action_constraints
            .iter()
            .find(|c| c.action_id.as_str() == "dispatch_read_tool")
            .expect("dispatch_read_tool constraint");
        let allowed: Vec<&str> = constraint
            .allowed_in_states
            .iter()
            .map(|s| s.as_str())
            .collect();
        assert_eq!(
            allowed,
            vec!["WAITING_TOOL", "RUNNING"],
            "the constraint lists both ends of TR-004 (WAITING_TOOL -> RUNNING)"
        );

        // A state outside that set must still be rejected.
        let exec = abe_core::StableId::new("exec:unrelated-state").expect("valid");
        let event = RuntimeEvent {
            event_id: abe_core::StableId::new("evt:unrelated-state").expect("valid"),
            kind: RuntimeEventKind::ToolCall,
            seq: 2,
            execution_id: exec,
            attempt_id: None,
            tool_call_id: Some(abe_core::StableId::new("tc-unrelated").expect("valid")),
            event_time: "2026-11-28T10:00:00Z".to_string(),

            observed_at: "2026-11-28T10:00:00Z".to_string(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: vec!["action:dispatch_read_tool".to_string()],
            source_state: Some(abe_core::StableId::new("READY").expect("valid")),
            target_state: Some(abe_core::StableId::new("READY").expect("valid")),
            action_id: Some(abe_core::StableId::new("dispatch_read_tool").expect("valid")),
            producer: None,
        };
        let report = ConformanceEngine::new().check(&contract, &[event], &[]);
        assert_eq!(report.status, ConformanceStatus::NonConforming);
        assert!(
            report
                .violations
                .iter()
                .any(|v| v.kind == ViolationKind::UnauthorizedAction),
            "an action dispatched in a state its transition does not touch must be a violation"
        );
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code.to_string() == "ABE-CONF-021"));
    }

    #[test]
    fn prohibited_behavior_ref_in_executed_event_is_non_conformant() {
        let raw = include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");
        let contract: RuntimeContract = serde_json::from_str(raw).expect("contract parses");
        let exec = abe_core::StableId::new("exec:prohibited").expect("valid");
        let event = RuntimeEvent {
            event_id: abe_core::StableId::new("evt:prohibited").expect("valid"),
            kind: RuntimeEventKind::ActionDispatched,
            seq: 3,
            execution_id: exec,
            attempt_id: None,
            tool_call_id: None,
            event_time: "2026-11-28T10:00:00Z".to_string(),

            observed_at: "2026-11-28T10:00:00Z".to_string(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: vec!["constraint:CON-001".to_string()],
            source_state: None,
            target_state: None,
            action_id: Some(abe_core::StableId::new("authorize_read_tool").expect("valid")),
            producer: None,
        };
        let report = ConformanceEngine::new().check(&contract, &[event], &[]);
        assert_eq!(report.status, ConformanceStatus::NonConforming);
        assert!(report
            .violations
            .iter()
            .any(|v| v.kind == ViolationKind::ProhibitedBehavior));
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code.to_string() == "ABE-CONF-022"));
    }

    #[test]
    fn prohibited_behavior_ref_on_rejected_event_is_not_a_violation() {
        let raw = include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");
        let contract: RuntimeContract = serde_json::from_str(raw).expect("contract parses");
        let exec = abe_core::StableId::new("exec:rejected").expect("valid");
        let event = RuntimeEvent {
            event_id: abe_core::StableId::new("evt:rejected").expect("valid"),
            kind: RuntimeEventKind::ActionRejected,
            seq: 4,
            execution_id: exec,
            attempt_id: None,
            tool_call_id: None,
            event_time: "2026-11-28T10:00:00Z".to_string(),

            observed_at: "2026-11-28T10:00:00Z".to_string(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: vec!["constraint:CON-001".to_string()],
            source_state: None,
            target_state: None,
            action_id: None,
            producer: None,
        };
        let report = ConformanceEngine::new().check(&contract, &[event], &[]);
        assert!(!report
            .violations
            .iter()
            .any(|v| v.kind == ViolationKind::ProhibitedBehavior));
    }

    #[test]
    fn evidence_integrity_not_evaluated_when_no_payloads() {
        // F01: API must not report complete Evidence Integrity when payloads are not supplied.
        // check() without payloads => evidence_integrity_status = NOT_EVALUATED, status != Conforming.
        let raw = include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");
        let contract: RuntimeContract = serde_json::from_str(raw).expect("contract parses");
        let exec = StableId::new("exec:no-payloads").expect("valid");
        let event = RuntimeEvent {
            event_id: StableId::new("evt:no-payloads").expect("valid"),
            kind: RuntimeEventKind::StateTransition,
            seq: 5,
            execution_id: exec.clone(),
            attempt_id: None,
            tool_call_id: None,
            event_time: "2026-11-28T10:00:00Z".to_string(),

            observed_at: "2026-11-28T10:00:00Z".to_string(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: vec![
                "state:CREATED".to_string(),
                "state:WAITING_TOOL".to_string(),
            ],
            source_state: Some(StableId::new("CREATED").expect("valid")),
            target_state: Some(StableId::new("WAITING_TOOL").expect("valid")),
            action_id: None,
            producer: None,
        };
        let mut envelope = EvidenceEnvelope::new(
            StableId::new("ev:no-payloads").expect("valid"),
            EvidenceType::ToolResult,
            "reference-tool",
            ProducerKind::Tool,
            exec.clone(),
            "2026-11-28T10:00:00Z".to_string(),
            "tc-1".to_string(),
            "tool://tc-1".to_string(),
            Digest::of_str("payload"),
        );
        envelope.payload_ref = "payload/tool-result.json".to_string();
        let report = ConformanceEngine::new().check(&contract, &[event], &[envelope]);
        assert_eq!(
            report.evidence_integrity_status,
            EvidenceIntegrityStatus::NotEvaluated,
            "without payloads, integrity must not be evaluated"
        );
        assert_ne!(
            report.status,
            ConformanceStatus::Conforming,
            "must not be Conforming when evidence integrity was not re-verified"
        );
    }

    #[test]
    fn evidence_integrity_failed_when_payload_digest_mismatch() {
        // F01: tampered payload (content changed, digest unchanged) => FAILED + NonConforming.
        let raw = include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");
        let contract: RuntimeContract = serde_json::from_str(raw).expect("contract parses");
        let exec = StableId::new("exec:mismatch").expect("valid");
        let event = RuntimeEvent {
            event_id: StableId::new("evt:mismatch").expect("valid"),
            kind: RuntimeEventKind::ToolCall,
            seq: 6,
            execution_id: exec.clone(),
            attempt_id: None,
            tool_call_id: Some(StableId::new("tc-mismatch").expect("valid")),
            event_time: "2026-11-28T10:00:00Z".to_string(),

            observed_at: "2026-11-28T10:00:00Z".to_string(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: vec!["action:dispatch_read_tool".to_string()],
            source_state: Some(StableId::new("WAITING_TOOL").expect("valid")),
            target_state: Some(StableId::new("WAITING_TOOL").expect("valid")),
            action_id: Some(StableId::new("dispatch_read_tool").expect("valid")),
            producer: None,
        };
        let mut envelope = EvidenceEnvelope::new(
            StableId::new("ev:mismatch").expect("valid"),
            EvidenceType::ToolResult,
            "reference-tool",
            ProducerKind::Tool,
            exec.clone(),
            "2026-11-28T10:00:00Z".to_string(),
            "tc-mismatch".to_string(),
            "tool://tc-mismatch".to_string(),
            Digest::of_str("original-payload"), // digest claims original
        );
        envelope.payload_ref = "payload/mismatch.json".to_string();
        envelope.tool_call_id = Some(StableId::new("tc-mismatch").expect("valid"));

        // Actual payload is different from what the digest declares
        let mut repository = InlinePayloadRepository::new();
        repository.insert("payload/mismatch.json", b"tampered-payload".to_vec());

        let report = ConformanceEngine::new().check_with_payloads(
            &contract,
            &[event],
            &[envelope],
            &repository,
        );
        assert_eq!(
            report.evidence_integrity_status,
            EvidenceIntegrityStatus::Failed,
            "digest mismatch must yield Failed"
        );
        assert_eq!(
            report.status,
            ConformanceStatus::NonConforming,
            "digest mismatch must yield NonConforming"
        );
        assert!(
            report
                .violations
                .iter()
                .any(|v| v.kind == ViolationKind::PayloadIntegrity),
            "must report a PayloadIntegrity violation"
        );
    }

    #[test]
    fn evidence_integrity_failed_when_payload_unavailable() {
        // F01: payload_ref that cannot be resolved => FAILED + NonConforming.
        let raw = include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");
        let contract: RuntimeContract = serde_json::from_str(raw).expect("contract parses");
        let exec = StableId::new("exec:unavailable").expect("valid");
        let event = RuntimeEvent {
            event_id: StableId::new("evt:unavailable").expect("valid"),
            kind: RuntimeEventKind::ToolCall,
            seq: 7,
            execution_id: exec.clone(),
            attempt_id: None,
            tool_call_id: Some(StableId::new("tc-unavailable").expect("valid")),
            event_time: "2026-11-28T10:00:00Z".to_string(),

            observed_at: "2026-11-28T10:00:00Z".to_string(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: vec!["action:dispatch_read_tool".to_string()],
            source_state: Some(StableId::new("WAITING_TOOL").expect("valid")),
            target_state: Some(StableId::new("WAITING_TOOL").expect("valid")),
            action_id: Some(StableId::new("dispatch_read_tool").expect("valid")),
            producer: None,
        };
        let mut envelope = EvidenceEnvelope::new(
            StableId::new("ev:unavailable").expect("valid"),
            EvidenceType::ToolResult,
            "reference-tool",
            ProducerKind::Tool,
            exec.clone(),
            "2026-11-28T10:00:00Z".to_string(),
            "tc-unavailable".to_string(),
            "tool://tc-unavailable".to_string(),
            Digest::of_str("some-payload"),
        );
        envelope.payload_ref = "payload/missing.json".to_string(); // ref that does not exist in the repository
        envelope.tool_call_id = Some(StableId::new("tc-unavailable").expect("valid"));

        let repository = InlinePayloadRepository::new(); // empty - payload unavailable

        let report = ConformanceEngine::new().check_with_payloads(
            &contract,
            &[event],
            &[envelope],
            &repository,
        );
        assert_eq!(
            report.evidence_integrity_status,
            EvidenceIntegrityStatus::Failed,
            "unavailable payload must yield Failed"
        );
        assert_eq!(
            report.status,
            ConformanceStatus::Partial,
            "unavailable payload must yield Partial (integrity cannot be verified, but no tampering detected)"
        );
    }

    #[test]
    fn evidence_integrity_verified_when_all_payloads_match() {
        // F01: all payloads supplied and digests match => VERIFIED + Conforming.
        let raw = include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");
        let mut contract: RuntimeContract = serde_json::from_str(raw).expect("contract parses");
        // No evidence requirements in this test: we only want to verify the integrity-status logic,
        // not the evidence-requirement binding logic.
        contract.evidence_requirements = vec![];
        let exec = StableId::new("exec:match").expect("valid");
        let payload_bytes = b"{\"result\":\"ok\"}";
        let mut envelope = EvidenceEnvelope::new(
            StableId::new("ev:match").expect("valid"),
            EvidenceType::ToolResult,
            "reference-tool",
            ProducerKind::Tool,
            exec.clone(),
            "2026-11-28T10:00:00Z".to_string(),
            "tc-match".to_string(),
            "tool://tc-match".to_string(),
            Digest::of_bytes(payload_bytes), // digest matches payload
        );
        envelope.payload_ref = "payload/match.json".to_string();
        envelope.tool_call_id = Some(StableId::new("tc-match").expect("valid"));

        let event = RuntimeEvent {
            event_id: StableId::new("evt:match").expect("valid"),
            kind: RuntimeEventKind::ToolCall,
            seq: 8,
            execution_id: exec.clone(),
            attempt_id: None,
            tool_call_id: Some(StableId::new("tc-match").expect("valid")),
            event_time: "2026-11-28T10:00:00Z".to_string(),

            observed_at: "2026-11-28T10:00:00Z".to_string(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: vec!["action:dispatch_read_tool".to_string()],
            source_state: Some(StableId::new("WAITING_TOOL").expect("valid")),
            target_state: Some(StableId::new("WAITING_TOOL").expect("valid")),
            action_id: Some(StableId::new("dispatch_read_tool").expect("valid")),
            producer: None,
        };

        let mut repository = InlinePayloadRepository::new();
        repository.insert("payload/match.json", payload_bytes.to_vec());

        let report = ConformanceEngine::new().check_with_payloads(
            &contract,
            &[event],
            &[envelope],
            &repository,
        );
        assert_eq!(
            report.evidence_integrity_status,
            EvidenceIntegrityStatus::Verified,
            "matching digests must yield Verified"
        );
        assert_eq!(
            report.status,
            ConformanceStatus::Conforming,
            "matching digests with no other issues must yield Conforming"
        );
    }

    #[test]
    fn evidence_integrity_unknown_when_some_envelopes_lack_payload_ref() {
        // F01/F08: when some envelopes carry a verifiable payload_ref and others do not,
        // integrity cannot be established for the whole evidence set → Unknown.
        let raw = include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");
        let mut contract: RuntimeContract = serde_json::from_str(raw).expect("contract parses");
        contract.evidence_requirements = vec![];
        let exec = StableId::new("exec:unknown").expect("valid");
        let payload_bytes = b"{\"result\":\"ok\"}";

        // Envelope 1: verifiable payload, digest matches
        let mut envelope_verified = EvidenceEnvelope::new(
            StableId::new("ev:verified").expect("valid"),
            EvidenceType::ToolResult,
            "reference-tool",
            ProducerKind::Tool,
            exec.clone(),
            "2026-11-28T10:00:00Z".to_string(),
            "tc-1".to_string(),
            "tool://tc-1".to_string(),
            Digest::of_bytes(payload_bytes),
        );
        envelope_verified.payload_ref = "payload/match.json".to_string();
        envelope_verified.tool_call_id = Some(StableId::new("tc-1").expect("valid"));

        // Envelope 2: no payload_ref — cannot be integrity-checked
        let mut envelope_skip = EvidenceEnvelope::new(
            StableId::new("ev:skip").expect("valid"),
            EvidenceType::ToolResult,
            "reference-tool",
            ProducerKind::Tool,
            exec.clone(),
            "2026-11-28T10:00:00Z".to_string(),
            "tc-2".to_string(),
            "tool://tc-2".to_string(),
            Digest::of_str("some-payload"),
        );
        // payload_ref left empty intentionally
        envelope_skip.tool_call_id = Some(StableId::new("tc-2").expect("valid"));

        let event = RuntimeEvent {
            event_id: StableId::new("evt:unknown").expect("valid"),
            kind: RuntimeEventKind::ToolCall,
            seq: 9,
            execution_id: exec.clone(),
            attempt_id: None,
            tool_call_id: Some(StableId::new("tc-1").expect("valid")),
            event_time: "2026-11-28T10:00:00Z".to_string(),

            observed_at: "2026-11-28T10:00:00Z".to_string(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: vec!["action:dispatch_read_tool".to_string()],
            source_state: Some(StableId::new("WAITING_TOOL").expect("valid")),
            target_state: Some(StableId::new("WAITING_TOOL").expect("valid")),
            action_id: Some(StableId::new("dispatch_read_tool").expect("valid")),
            producer: None,
        };

        let mut repository = InlinePayloadRepository::new();
        repository.insert("payload/match.json", payload_bytes.to_vec());

        let report = ConformanceEngine::new().check_with_payloads(
            &contract,
            &[event],
            &[envelope_verified, envelope_skip],
            &repository,
        );
        assert_eq!(
            report.evidence_integrity_status,
            EvidenceIntegrityStatus::Unknown,
            "one verifiable + one uncheckable envelope must yield Unknown"
        );
        assert_eq!(
            report.status,
            ConformanceStatus::Partial,
            "Unknown integrity must not be judged Conforming"
        );
    }

    #[test]
    fn trust_identity_no_identity_claim_is_backward_compatible() {
        // F02: evidence with no producer identity claim → no CONF_TRUST_IDENTITY_UNVERIFIED
        // (backward-compatible; identity claim is optional for legacy evidence).
        let raw = include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");
        let contract: RuntimeContract = serde_json::from_str(raw).expect("contract parses");
        let exec = StableId::new("exec:no-identity").expect("valid");
        let event = RuntimeEvent {
            event_id: StableId::new("evt:no-identity").expect("valid"),
            kind: RuntimeEventKind::ToolCall,
            seq: 10,
            execution_id: exec.clone(),
            attempt_id: None,
            tool_call_id: Some(StableId::new("tc-no-identity").expect("valid")),
            event_time: "2026-11-28T10:00:00Z".to_string(),

            observed_at: "2026-11-28T10:00:00Z".to_string(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: vec!["action:dispatch_read_tool".to_string()],
            source_state: Some(StableId::new("WAITING_TOOL").expect("valid")),
            target_state: Some(StableId::new("WAITING_TOOL").expect("valid")),
            action_id: Some(StableId::new("dispatch_read_tool").expect("valid")),
            producer: None,
        };
        let mut envelope = EvidenceEnvelope::new(
            StableId::new("ev:no-identity").expect("valid"),
            EvidenceType::ToolResult,
            "reference-tool",
            ProducerKind::Tool,
            exec.clone(),
            "2026-11-28T10:00:00Z".to_string(),
            "tc-no-identity".to_string(),
            "tool://tc-no-identity".to_string(),
            Digest::of_str("payload"),
        );
        envelope.payload_ref = "payload/no-identity.json".to_string();
        envelope.tool_call_id = Some(StableId::new("tc-no-identity").expect("valid"));
        // No producer_identity set at all.

        let report = ConformanceEngine::new().check(&contract, &[event], &[envelope]);
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|d| d.code.to_string() == "ABE-CONF-023"),
            "no producer identity claim must not report ABE-CONF-023 (backward compatible)"
        );
    }

    #[test]
    fn trust_identity_unverified_when_not_consumer_verified() {
        // F02: producer_identity present but consumer_verified=false → CONF_TRUST_IDENTITY_UNVERIFIED.
        let raw = include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");
        let contract: RuntimeContract = serde_json::from_str(raw).expect("contract parses");
        let exec = StableId::new("exec:not-verified").expect("valid");
        let event = RuntimeEvent {
            event_id: StableId::new("evt:not-verified").expect("valid"),
            kind: RuntimeEventKind::ToolCall,
            seq: 11,
            execution_id: exec.clone(),
            attempt_id: None,
            tool_call_id: Some(StableId::new("tc-not-verified").expect("valid")),
            event_time: "2026-11-28T10:00:00Z".to_string(),

            observed_at: "2026-11-28T10:00:00Z".to_string(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: vec!["action:dispatch_read_tool".to_string()],
            source_state: Some(StableId::new("WAITING_TOOL").expect("valid")),
            target_state: Some(StableId::new("WAITING_TOOL").expect("valid")),
            action_id: Some(StableId::new("dispatch_read_tool").expect("valid")),
            producer: None,
        };
        let mut envelope = EvidenceEnvelope::new(
            StableId::new("ev:not-verified").expect("valid"),
            EvidenceType::ToolResult,
            "reference-tool",
            ProducerKind::Tool,
            exec.clone(),
            "2026-11-28T10:00:00Z".to_string(),
            "tc-not-verified".to_string(),
            "tool://tc-not-verified".to_string(),
            Digest::of_str("payload"),
        );
        envelope.payload_ref = "payload/not-verified.json".to_string();
        envelope.tool_call_id = Some(StableId::new("tc-not-verified").expect("valid"));
        envelope.producer_identity = Some(ProducerIdentity {
            key_id: "key:good".to_string(),
            key_version: 1,
            signature: Some("sig".to_string()),
            signature_algorithm: Some("Ed25519".to_string()),
            expires_at: Some("2099-12-31T23:59:59Z".to_string()),
            revoked: false,
            authenticated: true,
            signature_valid: true,
            signature_verified_by: Some("test-verifier".to_string()),
            signature_verification_method: Some("Ed25519".to_string()),
        });
        // consumer_verified is false by default.

        let report = ConformanceEngine::new().check(&contract, &[event], &[envelope]);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code.to_string() == "ABE-CONF-023"),
            "unauthenticated consumer verification must report ABE-CONF-023"
        );
    }

    #[test]
    fn trust_identity_unverified_when_key_revoked() {
        // F02: revoked key → CONF_TRUST_IDENTITY_UNVERIFIED.
        let raw = include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");
        let contract: RuntimeContract = serde_json::from_str(raw).expect("contract parses");
        let exec = StableId::new("exec:revoked").expect("valid");
        let event = RuntimeEvent {
            event_id: StableId::new("evt:revoked").expect("valid"),
            kind: RuntimeEventKind::ToolCall,
            seq: 12,
            execution_id: exec.clone(),
            attempt_id: None,
            tool_call_id: Some(StableId::new("tc-revoked").expect("valid")),
            event_time: "2026-11-28T10:00:00Z".to_string(),

            observed_at: "2026-11-28T10:00:00Z".to_string(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: vec!["action:dispatch_read_tool".to_string()],
            source_state: Some(StableId::new("WAITING_TOOL").expect("valid")),
            target_state: Some(StableId::new("WAITING_TOOL").expect("valid")),
            action_id: Some(StableId::new("dispatch_read_tool").expect("valid")),
            producer: None,
        };
        let mut envelope = EvidenceEnvelope::new(
            StableId::new("ev:revoked").expect("valid"),
            EvidenceType::ToolResult,
            "reference-tool",
            ProducerKind::Tool,
            exec.clone(),
            "2026-11-28T10:00:00Z".to_string(),
            "tc-revoked".to_string(),
            "tool://tc-revoked".to_string(),
            Digest::of_str("payload"),
        );
        envelope.payload_ref = "payload/revoked.json".to_string();
        envelope.tool_call_id = Some(StableId::new("tc-revoked").expect("valid"));
        envelope.consumer_verified = true;
        envelope.producer_identity = Some(ProducerIdentity {
            key_id: "key:revoked".to_string(),
            key_version: 1,
            signature: Some("sig".to_string()),
            signature_algorithm: Some("Ed25519".to_string()),
            expires_at: Some("2099-12-31T23:59:59Z".to_string()),
            revoked: true,
            authenticated: true,
            signature_valid: true,
            signature_verified_by: Some("test-verifier".to_string()),
            signature_verification_method: Some("Ed25519".to_string()),
        });

        let report = ConformanceEngine::new().check(&contract, &[event], &[envelope]);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code.to_string() == "ABE-CONF-023"),
            "revoked key must report ABE-CONF-023"
        );
    }

    #[test]
    fn trust_identity_unverified_when_no_signature() {
        // F02: missing signature → CONF_TRUST_IDENTITY_UNVERIFIED.
        let raw = include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");
        let contract: RuntimeContract = serde_json::from_str(raw).expect("contract parses");
        let exec = StableId::new("exec:nosig").expect("valid");
        let event = RuntimeEvent {
            event_id: StableId::new("evt:nosig").expect("valid"),
            kind: RuntimeEventKind::ToolCall,
            seq: 13,
            execution_id: exec.clone(),
            attempt_id: None,
            tool_call_id: Some(StableId::new("tc-nosig").expect("valid")),
            event_time: "2026-11-28T10:00:00Z".to_string(),

            observed_at: "2026-11-28T10:00:00Z".to_string(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: vec!["action:dispatch_read_tool".to_string()],
            source_state: Some(StableId::new("WAITING_TOOL").expect("valid")),
            target_state: Some(StableId::new("WAITING_TOOL").expect("valid")),
            action_id: Some(StableId::new("dispatch_read_tool").expect("valid")),
            producer: None,
        };
        let mut envelope = EvidenceEnvelope::new(
            StableId::new("ev:nosig").expect("valid"),
            EvidenceType::ToolResult,
            "reference-tool",
            ProducerKind::Tool,
            exec.clone(),
            "2026-11-28T10:00:00Z".to_string(),
            "tc-nosig".to_string(),
            "tool://tc-nosig".to_string(),
            Digest::of_str("payload"),
        );
        envelope.payload_ref = "payload/nosig.json".to_string();
        envelope.tool_call_id = Some(StableId::new("tc-nosig").expect("valid"));
        envelope.consumer_verified = true;
        envelope.producer_identity = Some(ProducerIdentity {
            key_id: "key:nosig".to_string(),
            key_version: 1,
            signature: None,
            signature_algorithm: None,
            expires_at: Some("2099-12-31T23:59:59Z".to_string()),
            revoked: false,
            authenticated: true,
            signature_valid: false,
            signature_verified_by: None,
            signature_verification_method: None,
        });

        let report = ConformanceEngine::new().check(&contract, &[event], &[envelope]);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code.to_string() == "ABE-CONF-023"),
            "missing signature must report ABE-CONF-023"
        );
    }

    #[test]
    fn trust_identity_verified_when_fully_authenticated() {
        // F02: fully authenticated identity → no CONF_TRUST_IDENTITY_UNVERIFIED diagnostic.
        let raw = include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");
        let contract: RuntimeContract = serde_json::from_str(raw).expect("contract parses");
        let exec = StableId::new("exec:good").expect("valid");
        let event = RuntimeEvent {
            event_id: StableId::new("evt:good").expect("valid"),
            kind: RuntimeEventKind::ToolCall,
            seq: 14,
            execution_id: exec.clone(),
            attempt_id: None,
            tool_call_id: Some(StableId::new("tc-good").expect("valid")),
            event_time: "2026-11-28T10:00:00Z".to_string(),

            observed_at: "2026-11-28T10:00:00Z".to_string(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: vec!["action:dispatch_read_tool".to_string()],
            source_state: Some(StableId::new("WAITING_TOOL").expect("valid")),
            target_state: Some(StableId::new("WAITING_TOOL").expect("valid")),
            action_id: Some(StableId::new("dispatch_read_tool").expect("valid")),
            producer: None,
        };
        let mut envelope = EvidenceEnvelope::new(
            StableId::new("ev:good").expect("valid"),
            EvidenceType::ToolResult,
            "reference-tool",
            ProducerKind::Tool,
            exec.clone(),
            "2026-11-28T10:00:00Z".to_string(),
            "tc-good".to_string(),
            "tool://tc-good".to_string(),
            Digest::of_str("payload"),
        );
        envelope.payload_ref = "payload/good.json".to_string();
        envelope.tool_call_id = Some(StableId::new("tc-good").expect("valid"));
        // Sign with the test key and verify: the identity must be consumer-establishing,
        // not a producer-declared `authenticated` marker.
        sign_and_verify(std::slice::from_mut(&mut envelope));

        let report = ConformanceEngine::new()
            .with_verifier(test_verifier_arc())
            .check(&contract, &[event], &[envelope]);
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|d| d.code.to_string() == "ABE-CONF-023"),
            "fully authenticated identity must not report ABE-CONF-023"
        );
    }
}
