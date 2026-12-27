//! Element reference resolution (audit ABE-005).
//!
//! Both events and evidence use `behavior_element_refs` to declare "which design element this observation asserts about".
//! Traceability holds only when every reference is **resolved to an element that actually exists**: a non-empty reference that points to a non-existent
//! target means "looks traceable but is actually unverifiable", and cannot be used to conclude conformance.
//!
//! There are exactly two resolution targets, and both are required:
//! - Contract (`RuntimeContract`): `state:<id>` / `action:<id>` / `transition:<from>-><to>`;
//! - This observation set: `event:<id>` / `evidence:<id>`;
//! - Event self-describing namespaces: `rejection:<reason>` / `rejection_detail:<text>`
//!   these hold only when the **event that carries them is actually a rejection event** (otherwise arbitrary text is being packaged as a reference).
//!
//! Unknown namespaces are always `UNRESOLVED` — fail-closed: a new namespace must have its semantics registered here first,
//! so that an "unseen prefix" cannot pass silently.

use abe_contract::RuntimeContract;
use abe_evidence::EvidenceEnvelope;

use crate::events::{RuntimeEvent, RuntimeEventKind};

/// Resolution result for a single reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefOutcome {
    /// Target exists (a contract element or an object in this observation set).
    Resolved,
    /// Target does not exist, or the namespace is not registered.
    Unresolved,
}

impl RefOutcome {
    /// Machine-readable name (shared by reports/diagnostics, to avoid duplicating strings).
    pub fn as_str(self) -> &'static str {
        match self {
            RefOutcome::Resolved => "RESOLVED",
            RefOutcome::Unresolved => "UNRESOLVED",
        }
    }
}

/// Resolution detail for one reference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefResolution {
    /// The original reference string.
    pub reference: String,
    /// The namespace (the part before `:`; empty string when there is no `:`).
    pub namespace: String,
    /// The resolution result.
    pub outcome: RefOutcome,
    /// The reason it was unresolved (`None` when `Resolved`).
    pub reason: Option<String>,
}

impl RefResolution {
    /// Whether resolution succeeded.
    pub fn is_resolved(&self) -> bool {
        self.outcome == RefOutcome::Resolved
    }
}

/// Element reference resolver: checks references against the contract and this observation set.
#[derive(Clone, Copy, Debug)]
pub struct ElementRefResolver<'a> {
    contract: &'a RuntimeContract,
    events: &'a [RuntimeEvent],
    evidence: &'a [EvidenceEnvelope],
}

impl<'a> ElementRefResolver<'a> {
    /// Construct a resolver.
    pub fn new(
        contract: &'a RuntimeContract,
        events: &'a [RuntimeEvent],
        evidence: &'a [EvidenceEnvelope],
    ) -> Self {
        Self {
            contract,
            events,
            evidence,
        }
    }

    /// Resolve a single reference.
    ///
    /// `owner` is the event that carries the reference (pass `None` for references on evidence): `rejection:*`
    /// these self-describing namespaces need it to decide "whether the event itself is a rejection event".
    pub fn resolve(&self, reference: &str, owner: Option<&RuntimeEvent>) -> RefResolution {
        let (namespace, value) = match reference.split_once(':') {
            Some((namespace, value)) => (namespace, value),
            None => ("", reference),
        };

        let unresolved = |reason: String| RefResolution {
            reference: reference.to_string(),
            namespace: namespace.to_string(),
            outcome: RefOutcome::Unresolved,
            reason: Some(reason),
        };
        let resolved = || RefResolution {
            reference: reference.to_string(),
            namespace: namespace.to_string(),
            outcome: RefOutcome::Resolved,
            reason: None,
        };

        if value.trim().is_empty() {
            return unresolved(format!(
                "reference `{reference}` carries no value after the `{namespace}:` prefix"
            ));
        }

        match namespace {
            "state" => {
                if self
                    .contract
                    .allowed_states
                    .iter()
                    .any(|state| state.state_id.as_str() == value)
                {
                    resolved()
                } else {
                    unresolved(format!(
                        "state `{value}` is not declared in the contract's allowed_states"
                    ))
                }
            }
            "action" => {
                if self
                    .contract
                    .allowed_actions
                    .iter()
                    .any(|action| action.action_id.as_str() == value)
                {
                    resolved()
                } else {
                    unresolved(format!(
                        "action `{value}` is not declared in the contract's allowed_actions"
                    ))
                }
            }
            "transition" => {
                // Producers have two spellings: transition **identifier** (`transition:TR-001`, the `transition_id` in the
                // contract) and the state pair (`transition:CREATED->READY`).
                // Both point to the same transition in the contract, and both must resolve.
                let matched = match value.split_once("->") {
                    Some((from, to)) => {
                        let (from, to) = (from.trim(), to.trim());
                        self.contract.allowed_transitions.iter().any(|t| {
                            t.source_state.as_str() == from && t.target_state.as_str() == to
                        })
                    }
                    None => self
                        .contract
                        .allowed_transitions
                        .iter()
                        .any(|t| t.transition_id.as_str() == value),
                };
                if matched {
                    resolved()
                } else {
                    unresolved(format!(
                        "transition `{value}` is neither a declared transition id nor a \
                         `<from>-><to>` pair present in the contract's allowed_transitions"
                    ))
                }
            }
            "event" => {
                if self
                    .events
                    .iter()
                    .any(|event| event.event_id.as_str() == value)
                {
                    resolved()
                } else {
                    unresolved(format!(
                        "event `{value}` is not part of the observed event stream"
                    ))
                }
            }
            "evidence" => {
                if self
                    .evidence
                    .iter()
                    .any(|envelope| envelope.evidence_id.as_str() == value)
                {
                    resolved()
                } else {
                    unresolved(format!(
                        "evidence `{value}` was not supplied to this conformance check"
                    ))
                }
            }
            "rejection" | "rejection_detail" => match owner {
                Some(event) if event.kind == RuntimeEventKind::ActionRejected => resolved(),
                Some(event) => unresolved(format!(
                    "`{namespace}:` reference is only meaningful on an action-rejected event, \
                     but event `{}` is `{}`",
                    event.event_id,
                    event.kind.as_str()
                )),
                None => unresolved(format!(
                    "`{namespace}:` reference has no owning event, so it cannot be resolved"
                )),
            },
            "" => unresolved(format!(
                "reference `{reference}` has no `<namespace>:` prefix"
            )),
            other => unresolved(format!(
                "namespace `{other}:` is not registered by the ABE element reference resolver \
                 (known: state, action, transition, event, evidence, rejection, rejection_detail)"
            )),
        }
    }

    /// Resolve all references (on events in order of appearance, followed by references on evidence).
    pub fn resolve_all(&self) -> Vec<RefResolution> {
        let mut out = Vec::new();
        for event in self.events {
            for reference in &event.behavior_element_refs {
                out.push(self.resolve(reference, Some(event)));
            }
        }
        for envelope in self.evidence {
            for reference in &envelope.behavior_element_refs {
                out.push(self.resolve(reference, None));
            }
        }
        out
    }

    /// Return only the unresolved references.
    pub fn unresolved(&self) -> Vec<RefResolution> {
        self.resolve_all()
            .into_iter()
            .filter(|resolution| !resolution.is_resolved())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::RuntimeEvent;

    /// Use the contract shipped with the repository, so tests don't fabricate a "looks-like" contract:
    /// resolution rules must hold for the real artifact.
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn contract() -> RuntimeContract {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("examples/tool-agent/generated/tool-agent.contract.json");
        let raw = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        serde_json::from_str(&raw).expect("the shipped contract parses")
    }

    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn event(id: &str, kind: RuntimeEventKind, refs: &[&str]) -> RuntimeEvent {
        RuntimeEvent {
            event_id: abe_core::StableId::new(id).expect("valid id"),
            seq: 0,
            kind,
            execution_id: abe_core::StableId::new("exec:1").expect("valid id"),
            attempt_id: None,
            tool_call_id: None,
            event_time: "2026-11-29T00:00:00Z".to_string(),
            observed_at: "2026-11-29T00:00:00Z".to_string(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: refs.iter().map(|r| (*r).to_string()).collect(),
            source_state: None,
            target_state: None,
            action_id: None,
            producer: None,
        }
    }

    #[test]
    fn contract_and_observation_namespaces_resolve() {
        let contract = contract();
        let events = vec![event(
            "ev-1",
            RuntimeEventKind::ActionDispatched,
            &["state:READY", "action:validate_request", "event:ev-1"],
        )];
        let resolver = ElementRefResolver::new(&contract, &events, &[]);
        assert!(resolver
            .resolve("state:READY", Some(&events[0]))
            .is_resolved());
        assert!(resolver
            .resolve("action:validate_request", Some(&events[0]))
            .is_resolved());
        assert!(resolver
            .resolve("transition:CREATED->READY", Some(&events[0]))
            .is_resolved());
        assert!(resolver
            .resolve("event:ev-1", Some(&events[0]))
            .is_resolved());
        assert!(resolver.unresolved().is_empty());
    }

    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn unknown_target_is_unresolved_with_reason() {
        let contract = contract();
        let events = vec![event("ev-1", RuntimeEventKind::ActionDispatched, &[])];
        let resolver = ElementRefResolver::new(&contract, &events, &[]);
        let state = resolver.resolve("state:RUNNING_AWAY", Some(&events[0]));
        assert_eq!(state.outcome, RefOutcome::Unresolved);
        assert!(state.reason.unwrap().contains("allowed_states"));

        let action = resolver.resolve("action:delete-repo", Some(&events[0]));
        assert_eq!(action.outcome, RefOutcome::Unresolved);
        assert!(action.reason.unwrap().contains("allowed_actions"));

        let transition = resolver.resolve("transition:READY->SUCCEEDED", Some(&events[0]));
        assert_eq!(transition.outcome, RefOutcome::Unresolved);
        assert!(transition.reason.unwrap().contains("allowed_transitions"));

        let event = resolver.resolve("event:ev-404", Some(&events[0]));
        assert_eq!(event.outcome, RefOutcome::Unresolved);
    }

    #[test]
    fn unregistered_namespace_and_missing_prefix_are_unresolved() {
        let contract = contract();
        let events = vec![event("ev-1", RuntimeEventKind::ActionDispatched, &[])];
        let resolver = ElementRefResolver::new(&contract, &events, &[]);
        for reference in ["requirement:REQ-1", "READY", "state:"] {
            let resolution = resolver.resolve(reference, Some(&events[0]));
            assert_eq!(
                resolution.outcome,
                RefOutcome::Unresolved,
                "`{reference}` must not resolve"
            );
        }
    }

    #[test]
    fn rejection_namespace_requires_a_rejection_event() {
        let contract = contract();
        let rejected = vec![event(
            "ev-2",
            RuntimeEventKind::ActionRejected,
            &["rejection:capability"],
        )];
        let resolver = ElementRefResolver::new(&contract, &rejected, &[]);
        assert!(resolver
            .resolve("rejection:capability", Some(&rejected[0]))
            .is_resolved());

        let dispatched = vec![event(
            "ev-3",
            RuntimeEventKind::ActionDispatched,
            &["rejection:capability"],
        )];
        let resolver = ElementRefResolver::new(&contract, &dispatched, &[]);
        assert_eq!(
            resolver
                .resolve("rejection:capability", Some(&dispatched[0]))
                .outcome,
            RefOutcome::Unresolved,
            "rejection refs on a non-rejection event must not resolve"
        );
    }
}
