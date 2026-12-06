//! Security view: association between authorization decisions and execution events, plus security violation analysis
//! (ABE-VIS-001 §3.4, §9 Phase 4).
//!
//! Core requirement (ABE-VIS-001 §3.4 "mandatory requirement"): **every authorization decision must be linked to an actual execution event**,
//! a static permission configuration graph is **not** authorization evidence. Hence every decision in this view carries
//! `decision_event_id`: an allowed decision is evidenced by the actually dispatched tool-call event,
//! while a denied decision is evidenced by the rejection event itself (nothing executed after a denial, so `executed_event_id` is empty).
//!
//! Responsibility boundary (ABE-ENG-001 §2, §11): the Runtime Contract only declares **what** capability is needed;
//! issuing, verifying, and revoking are the responsibility of S4 Security & Governance. This view must not be read as
//! "ABE granted the permission" — this point is written into [`AuthorizationBasis::declaration_note`].
//!
//! A denial is **not** a violation: it is an observable fact of enforced authorization taking effect. Only transitions /
//! dispatches that actually executed beyond authorization, and forged evidence, enter [`SecurityView::violations`].

use serde::{Deserialize, Serialize};

use abe_contract::RuntimeContract;

use crate::events::RuntimeEventKind;
use crate::report::{Violation, ViolationKind};
use crate::trace::{ExecutionTimeline, TimelineEntry};

/// Security view rule set version.
pub const SECURITY_VIEW_RULE_SET_VERSION: &str = "0.1.0";

/// Contract declaration boundary (written into each decision's `basis.declaration_note`).
const DECLARATION_NOTE: &str = "the runtime contract declares which capabilities and states are \
required; ABE does not issue, grant, verify or revoke capabilities (ABE-VIS-001 §3.4)";

/// Authorization verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthorizationVerdict {
    /// Allowed (an execution event followed).
    Allowed,
    /// Denied (no execution occurred).
    Denied,
}

impl AuthorizationVerdict {
    /// Machine-readable name.
    pub fn as_str(&self) -> &'static str {
        match self {
            AuthorizationVerdict::Allowed => "allowed",
            AuthorizationVerdict::Denied => "denied",
        }
    }
}

/// Static basis of a decision.
///
/// This is a **declaration**, not evidence: it states what the contract requires, it does not prove an authorization occurred.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizationBasis {
    /// Required capabilities declared by the contract (`capability_requirements`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required_capabilities: Vec<String>,
    /// The set of states in which the contract allows this action (`action_constraints.allowed_in_states`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_in_states: Vec<String>,
    /// Whether the contract restricts states (`false` means any contract state is allowed).
    pub state_restricted: bool,
    /// Declaration boundary note (always the same sentence, to prevent the view being read as "ABE granted the permission").
    pub declaration_note: String,
}

/// One authorization decision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizationDecision {
    /// Decision subject: `action:<id>` or `transition:<source>-><target>`.
    pub subject_ref: String,
    /// Action identifier (empty for a state transition denial).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_id: Option<String>,
    /// Verdict.
    pub verdict: AuthorizationVerdict,
    /// The execution event evidencing this decision (allowed: tool-call event; denied: rejection event).
    pub decision_event_id: String,
    /// The actual execution event (equals the tool-call event when allowed; `None` when denied, because nothing executed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executed_event_id: Option<String>,
    /// Event occurrence time (RFC 3339, taken from the event itself).
    pub occurred_at: String,
    /// Tool call identifier (usually present when allowed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    /// Static basis (a declaration, not evidence).
    pub basis: AuthorizationBasis,
    /// Denial reason (human-readable, from the rejection event).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl AuthorizationDecision {
    /// Whether it is allowed.
    pub fn is_allowed(&self) -> bool {
        self.verdict == AuthorizationVerdict::Allowed
    }

    /// Whether the decision is linked to an actual execution event.
    pub fn has_execution_link(&self) -> bool {
        self.verdict == AuthorizationVerdict::Allowed && self.executed_event_id.is_some()
    }
}

/// One security violation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecurityViolation {
    /// Violation kind (reuses the structured classification of the conformance verdict).
    pub kind: ViolationKind,
    /// Violation subject (an element reference or an event identifier).
    pub subject_ref: String,
    /// Linked event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_id: Option<String>,
    /// Description.
    pub detail: String,
}

/// Security view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecurityView {
    /// Execution identifier.
    pub execution_id: String,
    /// Rule set version.
    pub rule_set_version: String,
    /// Authorization decisions (in event occurrence order).
    pub decisions: Vec<AuthorizationDecision>,
    /// Security violations (only genuine over-authorization / forgery, not normally denied attempts).
    pub violations: Vec<SecurityViolation>,
    /// Policy source description.
    pub policy_source: String,
    /// Semantics that cannot be expressed (required and non-empty).
    pub known_semantic_losses: Vec<String>,
}

impl SecurityView {
    /// Number of allowed decisions.
    pub fn allowed_count(&self) -> usize {
        self.decisions.iter().filter(|d| d.is_allowed()).count()
    }

    /// Number of denied decisions.
    pub fn denied_count(&self) -> usize {
        self.decisions.len() - self.allowed_count()
    }

    /// Decisions for a given action (in occurrence order).
    pub fn decisions_for(&self, action_id: &str) -> Vec<&AuthorizationDecision> {
        self.decisions
            .iter()
            .filter(|decision| decision.action_id.as_deref() == Some(action_id))
            .collect()
    }

    /// Whether every allowed decision is linked to an execution event.
    pub fn every_allowed_decision_has_an_execution_event(&self) -> bool {
        self.decisions
            .iter()
            .filter(|decision| decision.is_allowed())
            .all(AuthorizationDecision::has_execution_link)
    }
}

/// Construct the security view.
///
/// Decisions come **only** from actual events: capability requirements in the contract produce no decision by themselves
/// (no event, no decision; see the empty-event behaviour of [`security_view`]).
pub fn security_view(contract: &RuntimeContract, timeline: &ExecutionTimeline) -> SecurityView {
    let mut decisions = Vec::new();
    for entry in &timeline.entries {
        match entry.kind() {
            RuntimeEventKind::ToolCall | RuntimeEventKind::ActionDispatched => {
                if let Some(decision) = allowed_decision(contract, entry) {
                    decisions.push(decision);
                }
            }
            RuntimeEventKind::ActionRejected => {
                decisions.push(denied_decision(contract, entry));
            }
            _ => {}
        }
    }

    let violations = timeline
        .violations()
        .iter()
        .filter_map(security_violation)
        .collect();

    SecurityView {
        execution_id: timeline.execution_id.clone(),
        rule_set_version: SECURITY_VIEW_RULE_SET_VERSION.to_string(),
        decisions,
        violations,
        policy_source:
            "runtime contract (capability / state requirements) + runtime event stream \
             (decisions are evidenced by execution events, never by static configuration)"
                .to_string(),
        known_semantic_losses: vec![
            "RuntimeEvent carries no separate allow-decision record: an allowed decision is \
             evidenced by the dispatched tool-call event, so the decision instant is inferred from \
             the execution it authorised"
                .to_string(),
            "a denial is evidenced by the rejection event itself; nothing executed, so no execution \
             event can be paired with it"
                .to_string(),
            "the contract stores no capability token and no policy-engine decision log, so the \
             decision basis is the declared requirement, not an inspected credential".to_string(),
            "tool inputs and outputs and human approval chains are not part of RuntimeEvent"
                .to_string(),
        ],
    }
}

fn allowed_decision(
    contract: &RuntimeContract,
    entry: &TimelineEntry,
) -> Option<AuthorizationDecision> {
    let action = entry.event.action_id.as_ref()?;
    let action_id = action.as_str();
    Some(AuthorizationDecision {
        subject_ref: format!("action:{action_id}"),
        action_id: Some(action_id.to_string()),
        verdict: AuthorizationVerdict::Allowed,
        decision_event_id: entry.event_id().to_string(),
        executed_event_id: Some(entry.event_id().to_string()),
        occurred_at: entry.occurred_at.clone(),
        tool_call_id: entry
            .event
            .tool_call_id
            .as_ref()
            .map(|call| call.as_str().to_string()),
        basis: basis_for(contract, action_id),
        detail: None,
    })
}

fn denied_decision(contract: &RuntimeContract, entry: &TimelineEntry) -> AuthorizationDecision {
    let action_id = entry
        .event
        .action_id
        .as_ref()
        .map(|a| a.as_str().to_string());
    let reason = entry
        .event
        .behavior_element_refs
        .iter()
        .find_map(|reference| reference.strip_prefix("rejection:"));
    let detail = entry
        .event
        .behavior_element_refs
        .iter()
        .find_map(|reference| reference.strip_prefix("rejection_detail:"))
        .map(|message| message.to_string())
        .or_else(|| reason.map(|reason| format!("rejection reason `{reason}`")));

    let subject_ref = match (&action_id, reason) {
        (Some(action_id), _) => format!("action:{action_id}"),
        (None, Some(reason)) => format!("rejection:{reason}"),
        (None, None) => format!("event:{}", entry.event_id()),
    };
    let basis = match &action_id {
        Some(action_id) => basis_for(contract, action_id),
        None => AuthorizationBasis {
            required_capabilities: Vec::new(),
            allowed_in_states: Vec::new(),
            state_restricted: false,
            declaration_note: DECLARATION_NOTE.to_string(),
        },
    };

    AuthorizationDecision {
        subject_ref,
        action_id,
        verdict: AuthorizationVerdict::Denied,
        decision_event_id: entry.event_id().to_string(),
        executed_event_id: None,
        occurred_at: entry.occurred_at.clone(),
        tool_call_id: None,
        basis,
        detail,
    }
}

fn basis_for(contract: &RuntimeContract, action_id: &str) -> AuthorizationBasis {
    let required_capabilities: Vec<String> = contract
        .capability_requirements
        .iter()
        .filter(|requirement| requirement.action_id.as_str() == action_id)
        .map(|requirement| match &requirement.scope {
            Some(scope) if !scope.to_string().trim().is_empty() => {
                format!("{} (scope: {})", requirement.capability, scope)
            }
            _ => requirement.capability.clone(),
        })
        .collect();
    let allowed_in_states: Vec<String> = contract
        .action_constraint(action_id)
        .map(|constraint| {
            constraint
                .allowed_in_states
                .iter()
                .map(|state| state.as_str().to_string())
                .collect()
        })
        .unwrap_or_default();

    AuthorizationBasis {
        state_restricted: !allowed_in_states.is_empty(),
        required_capabilities,
        allowed_in_states,
        declaration_note: DECLARATION_NOTE.to_string(),
    }
}

fn security_violation(violation: &Violation) -> Option<SecurityViolation> {
    // `malformed_transition_event` is an observability defect, not a security violation: it stays in the behaviour analysis.
    if violation.kind == ViolationKind::MalformedTransitionEvent {
        return None;
    }
    Some(SecurityViolation {
        kind: violation.kind,
        subject_ref: violation
            .element_refs
            .first()
            .cloned()
            .or_else(|| violation.event_id.clone())
            .unwrap_or_else(|| format!("violation:{}", violation.kind.as_str())),
        event_id: violation.event_id.clone(),
        detail: violation.description.clone(),
    })
}
