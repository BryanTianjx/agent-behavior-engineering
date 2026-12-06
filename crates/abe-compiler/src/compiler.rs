//! Behavior compiler.

use abe_contract::{
    ActionConstraint, CapabilityRequirement, ContractAction, ContractState, ContractTransition,
    EvidenceBinding, ProhibitedBehavior, RetryTimeoutPolicy, RuntimeCompatibility, RuntimeContract,
};
use abe_core::{StableId, Version};
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_ir::CanonicalIrPackage;
use abe_transform::{MappingManifest, MappingRecord, MappingType};

use crate::gate::{CompilationGate, GateDecision};

/// Compilation result.
#[derive(Clone, Debug)]
pub struct CompilationResult {
    /// The generated contract (`Some` when the gate passes).
    pub contract: Option<RuntimeContract>,
    /// Mapping manifest.
    pub manifest: MappingManifest,
    /// Compilation diagnostics.
    pub diagnostics: Vec<Diagnostic>,
    /// Gate decision.
    pub gate_decision: GateDecision,
    /// Gate reasons.
    pub gate_reasons: Vec<String>,
}

impl CompilationResult {
    /// Whether a releasable contract was successfully produced.
    pub fn released(&self) -> bool {
        self.gate_decision == GateDecision::Allow && self.contract.is_some()
    }
}

/// Behavior compiler.
#[derive(Clone, Debug)]
pub struct Compiler {
    gate: CompilationGate,
    rule_set_version: String,
    contract_version: Version,
    runtime_compatibility: RuntimeCompatibility,
}

impl Compiler {
    /// Construct a compiler.
    pub fn new(
        gate: CompilationGate,
        rule_set_version: impl Into<String>,
        contract_version: Version,
        runtime_compatibility: RuntimeCompatibility,
    ) -> Self {
        Self {
            gate,
            rule_set_version: rule_set_version.into(),
            contract_version,
            runtime_compatibility,
        }
    }

    /// Compile IR into a Runtime Contract.
    ///
    /// `validation_passed` being `None` means there is no verification report -- the gate will fail closed and reject release.
    pub fn compile(
        &self,
        ir: &CanonicalIrPackage,
        validation_passed: Option<bool>,
        validation_diagnostics: &[Diagnostic],
    ) -> CompilationResult {
        let mut diagnostics = Vec::new();

        let allowed_states: Vec<ContractState> = ir
            .states
            .iter()
            .map(|s| ContractState {
                state_id: s.state_id.clone(),
                initial: matches!(s.kind, abe_domain::StateKind::Initial),
                terminal: s.kind.is_terminal(),
                ir_element_ref: format!("state:{}", s.state_id),
            })
            .collect();

        let allowed_transitions: Vec<ContractTransition> = ir
            .transitions
            .iter()
            .map(|t| ContractTransition {
                transition_id: t.transition_id.clone(),
                source_state: t.source_state.clone(),
                target_state: t.target_state.clone(),
                trigger: t.trigger.name().to_string(),
                guard: t.guard.as_ref().map(|g| g.as_str().to_string()),
                ir_element_ref: format!("transition:{}", t.transition_id),
            })
            .collect();

        let allowed_actions: Vec<ContractAction> = ir
            .actions
            .iter()
            .map(|a| ContractAction {
                action_id: a.action_id.clone(),
                actor_ref: a.actor_ref.clone(),
                risk_class: a.risk_class.as_str().to_string(),
                ir_element_ref: format!("action:{}", a.action_id),
            })
            .collect();

        // Action constraint: an action may appear only in the states of the transition that
        // carries it.
        //
        // The Canonical IR models `action_refs` as "the action associated with this transition".
        // It does **not** fix whether the action executes *before* the transition (in
        // `source_state`) or *after* it (in `target_state`): both readings occur in the shipped
        // examples (`tool-agent` dispatches in the source state, `research-agent` /
        // `durable-toolcall` dispatch in the target state). Pinning the contract to a single end
        // would therefore assert semantics the IR never declared, and would reject legitimate
        // trajectories.
        //
        // The constraint is still meaningful: an action may only run in a state its own
        // transition touches. Dispatching it in an unrelated state remains a violation.
        let mut action_constraints = Vec::new();
        for action in &ir.actions {
            let mut allowed_in_states: Vec<StableId> = Vec::new();
            for transition in &ir.transitions {
                if !transition
                    .action_refs
                    .iter()
                    .any(|r| r.id() == action.action_id.as_str())
                {
                    continue;
                }
                for state in [&transition.source_state, &transition.target_state] {
                    if !allowed_in_states.iter().any(|s| s == state) {
                        allowed_in_states.push(state.clone());
                    }
                }
            }
            let requires_capability = !action.capability_requirements.is_empty();
            action_constraints.push(ActionConstraint {
                action_id: action.action_id.clone(),
                allowed_in_states,
                requires_capability,
                ir_element_ref: format!("action:{}", action.action_id),
            });
        }

        let capability_requirements: Vec<CapabilityRequirement> = ir
            .actions
            .iter()
            .flat_map(|a| {
                a.capability_requirements
                    .iter()
                    .map(move |cap| CapabilityRequirement {
                        action_id: a.action_id.clone(),
                        capability: cap.clone(),
                        scope: None,
                    })
            })
            .collect();

        let retry_and_timeout_policies: Vec<RetryTimeoutPolicy> = ir
            .actions
            .iter()
            .map(|a| RetryTimeoutPolicy {
                action_id: a.action_id.clone(),
                retry_class: a.retry_class.as_str().to_string(),
                timeout_ms: a.timeout_policy.as_ref().map(|t| t.timeout_ms),
            })
            .collect();

        let evidence_requirements: Vec<EvidenceBinding> = ir
            .evidence_requirements
            .iter()
            .map(|e| EvidenceBinding {
                evidence_requirement_id: e.evidence_requirement_id.clone(),
                evidence_type: e.evidence_type.clone(),
                source: e.source.clone(),
                producer_kind: e.producer_kind.clone(),
                trust_level: e.trust_level.clone(),
                required_for_completion: e.required_for_completion,
            })
            .collect();

        // Forbidden behavior: derived from entries marked with a prohibition type in constraints
        let prohibited_behaviors: Vec<ProhibitedBehavior> = ir
            .constraints
            .iter()
            .filter(|c| c.constraint_type == "prohibition")
            .map(|c| ProhibitedBehavior {
                prohibition_id: c.constraint_id.clone(),
                description: c.description.clone(),
                ir_element_ref: Some(format!("constraint:{}", c.constraint_id)),
            })
            .collect();

        // Traceability check: every Action / Transition must be traceable to an IR element_id
        for state in &allowed_states {
            if ir.state(state.state_id.as_str()).is_none() {
                diagnostics.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::Compile, 1),
                        format!(
                            "contract state `{}` cannot be traced back to the IR",
                            state.state_id
                        ),
                    )
                    .element_ref(state.ir_element_ref.clone())
                    .remediation("only compile states that exist in the IR package")
                    .build(),
                );
            }
        }
        for transition in &allowed_transitions {
            if ir
                .transitions
                .iter()
                .all(|t| t.transition_id != transition.transition_id)
            {
                diagnostics.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::Compile, 2),
                        format!(
                            "contract transition `{}` cannot be traced back to the IR",
                            transition.transition_id
                        ),
                    )
                    .element_ref(transition.ir_element_ref.clone())
                    .remediation("only compile transitions that exist in the IR package")
                    .build(),
                );
            }
        }

        // ABE-ADR-011: visualization artifacts are always derived views and **must not** become a source of the Contract
        let contract = RuntimeContract {
            contract_id: StableId::new(format!("contract:{}", ir.project_id.as_str()))
                .unwrap_or_else(|_| ir.project_id.clone()),
            contract_version: self.contract_version.clone(),
            source_ir_id: ir.package_id.clone(),
            source_ir_digest: ir.digest(),
            behavior_profile_id: ir
                .agent_definition
                .behavior_profile_id
                .clone()
                .unwrap_or_else(|| "BP-01".to_string()),
            profile_version: Version::new(0, 1, 0),
            runtime_compatibility: self.runtime_compatibility.clone(),
            allowed_states,
            allowed_transitions,
            allowed_actions,
            action_constraints,
            capability_requirements,
            retry_and_timeout_policies,
            evidence_requirements,
            prohibited_behaviors,
            mapping_manifest_ref: format!("generated/manifests/{}.json", ir.project_id),
            validation_report_refs: Vec::new(),
        };

        let mut manifest = MappingManifest::new(
            StableId::new(format!("manifest:{}", ir.project_id.as_str()))
                .unwrap_or_else(|_| ir.project_id.clone()),
            ir.digest(),
        );
        manifest.push(MappingRecord {
            transformation_id: StableId::new("transform:ir-to-contract").unwrap(),
            source_model_id: ir.package_id.as_str().to_string(),
            source_version: ir.behavior_version.to_string(),
            target_model_id: contract.contract_id.as_str().to_string(),
            target_version: contract.contract_version.to_string(),
            rule_set_version: self.rule_set_version.clone(),
            mapping_type: MappingType::Projection,
            assumptions: vec![
                "runtime enforces the contract; ABE does not execute tool calls".to_string(),
                "capability tokens are issued and validated by the runtime, not by ABE".to_string(),
            ],
            semantic_loss: vec![abe_transform::SemanticLoss {
                description:
                    "guards are carried as opaque expressions and are not evaluated by ABE"
                        .to_string(),
                affected_elements: ir
                    .transitions
                    .iter()
                    .filter(|t| t.guard.is_some())
                    .map(|t| format!("transition:{}", t.transition_id))
                    .collect(),
                risk: Some(
                    "runtime must evaluate guards itself or reject unguarded transitions"
                        .to_string(),
                ),
            }],
            verification_status: "compiled".to_string(),
            toolchain_version: format!("abe-compiler/{}", env!("CARGO_PKG_VERSION")),
        });

        // The gate considers both diagnostics produced by this compilation and diagnostics from the verification phase
        let mut gate_diagnostics = diagnostics.clone();
        gate_diagnostics.extend(validation_diagnostics.iter().cloned());
        let (gate_decision, gate_reasons) =
            self.gate.evaluate(validation_passed, &gate_diagnostics);

        let contract = if gate_decision == GateDecision::Allow {
            Some(contract)
        } else {
            None
        };

        CompilationResult {
            contract,
            manifest,
            diagnostics,
            gate_decision,
            gate_reasons,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abe_domain::StateKind;
    use abe_transform::MappingType;

    /// Baseline IR: covers all six `StateKind` variants, guarded / unguarded transitions, actions with capability and timeout,
    /// prohibition and invariant constraints, and evidence requirements with an unbound producer.
    const BASE_IR_JSON: &str = r#"{
        "package_id": "pkg-demo",
        "schema_version": "0.1.0",
        "behavior_version": "1.2.0",
        "project_id": "demo-project",
        "agent_definition": {
            "agent_id": "agent-demo",
            "display_name": "Demo Agent",
            "kind": "simple_tool",
            "behavior_version": "1.2.0"
        },
        "actors": [
            {"actor_id": "actor-agent", "display_name": "Agent", "kind": "agent"}
        ],
        "states": [
            {"state_id": "IDLE", "name": "Idle", "kind": "initial"},
            {"state_id": "WORKING", "name": "Working", "kind": "normal"},
            {"state_id": "WAITING", "name": "Waiting", "kind": "waiting"},
            {"state_id": "DONE", "name": "Done", "kind": "terminal_success"},
            {"state_id": "FAILED", "name": "Failed", "kind": "terminal_failure"},
            {"state_id": "CANCELLED", "name": "Cancelled", "kind": "terminal_cancelled"}
        ],
        "actions": [
            {
                "action_id": "read",
                "actor_ref": "actor-agent",
                "name": "Read tool",
                "risk_class": "low",
                "retry_class": "idempotent_only",
                "capability_requirements": ["tool.read"],
                "timeout_policy": {"timeout_ms": 5000}
            },
            {
                "action_id": "write",
                "actor_ref": "actor-agent",
                "name": "Write repository",
                "risk_class": "high",
                "retry_class": "never"
            }
        ],
        "transitions": [
            {
                "transition_id": "T1",
                "source_state": "IDLE",
                "target_state": "WORKING",
                "trigger": {"event": "START"},
                "action_refs": ["action:read"]
            },
            {
                "transition_id": "T2",
                "source_state": "WORKING",
                "target_state": "DONE",
                "trigger": "unconditional",
                "guard": "result.ok == true"
            },
            {
                "transition_id": "T3",
                "source_state": "WAITING",
                "target_state": "WORKING",
                "trigger": "timeout",
                "action_refs": ["action:read"]
            }
        ],
        "constraints": [
            {
                "constraint_id": "C1",
                "description": "Never write to the repository",
                "constraint_type": "prohibition",
                "expression": "not write"
            },
            {
                "constraint_id": "C2",
                "description": "Tool results must come with evidence",
                "constraint_type": "invariant",
                "expression": "evidence_present"
            }
        ],
        "evidence_requirements": [
            {
                "evidence_requirement_id": "E1",
                "evidence_type": "tool_result",
                "source": "tool://read-only",
                "producer_kind": "tool",
                "correlation_key": "call-1",
                "integrity_requirement": "sha256",
                "trust_level": "external_confirmed",
                "required_for_completion": true
            },
            {
                "evidence_requirement_id": "E2",
                "evidence_type": "runtime_observation",
                "source": "runtime://reference",
                "correlation_key": "run-1",
                "integrity_requirement": "sha256",
                "trust_level": "runtime_observed",
                "required_for_completion": false
            }
        ]
    }"#;

    fn base_ir() -> CanonicalIrPackage {
        CanonicalIrPackage::from_json(BASE_IR_JSON).expect("baseline IR fixture must parse")
    }

    fn reference_compatibility() -> RuntimeCompatibility {
        RuntimeCompatibility {
            runtime_id: "reference-runtime".to_string(),
            min_contract_version: Version::new(0, 1, 0),
            max_contract_version: Version::new(0, 1, 0),
            enforced_features: vec![
                "state_machine".to_string(),
                "action_authorization".to_string(),
                "capability_check".to_string(),
            ],
            declared_unenforced_features: Vec::new(),
        }
    }

    fn compiler() -> Compiler {
        Compiler::new(
            CompilationGate::default(),
            "0.1.0",
            Version::new(0, 1, 0),
            reference_compatibility(),
        )
    }

    fn approved_contract(ir: &CanonicalIrPackage) -> (RuntimeContract, CompilationResult) {
        let result = compiler().compile(ir, Some(true), &[]);
        assert_eq!(
            result.gate_decision,
            GateDecision::Allow,
            "baseline IR must pass the gate: {:?}",
            result.gate_reasons
        );
        let contract = result
            .contract
            .clone()
            .expect("an approved compilation must yield a contract");
        (contract, result)
    }

    #[test]
    fn contract_binds_source_ir_digest() {
        let ir = base_ir();
        let (contract, result) = approved_contract(&ir);

        assert_eq!(contract.source_ir_id, ir.package_id);
        assert_eq!(contract.source_ir_digest, ir.digest());
        assert_eq!(result.manifest.source_ir_digest, ir.digest());

        // Digest binding must be bound to **content**: changing only the behavior version must also change the digest.
        let mut changed = ir.clone();
        changed.behavior_version = Version::new(1, 3, 0);
        let (changed_contract, _) = approved_contract(&changed);
        assert_ne!(
            changed_contract.source_ir_digest, contract.source_ir_digest,
            "The Contract's source_ir_digest must change when the IR content changes"
        );
        assert_eq!(changed_contract.source_ir_digest, changed.digest());
    }

    #[test]
    fn contract_and_manifest_identity_derive_from_project() {
        let ir = base_ir();
        let (contract, result) = approved_contract(&ir);

        assert_eq!(contract.contract_id.as_str(), "contract:demo-project");
        assert_eq!(contract.contract_version, Version::new(0, 1, 0));
        assert_eq!(
            contract.mapping_manifest_ref,
            "generated/manifests/demo-project.json"
        );
        let manifest = &result.manifest;
        assert_eq!(manifest.manifest_id.as_str(), "manifest:demo-project");
        assert_eq!(manifest.records.len(), 1);
        let record = &manifest.records[0];
        assert_eq!(record.source_model_id, "pkg-demo");
        assert_eq!(record.source_version, "1.2.0");
        assert_eq!(record.target_model_id, "contract:demo-project");
        assert_eq!(record.rule_set_version, "0.1.0");
        assert!(record.toolchain_version.starts_with("abe-compiler/"));
        assert_eq!(record.verification_status, "compiled");
    }

    #[test]
    fn states_project_initial_and_terminal_flags() {
        let ir = base_ir();
        let (contract, _) = approved_contract(&ir);

        let projected: Vec<(&str, bool, bool)> = contract
            .allowed_states
            .iter()
            .map(|s| (s.state_id.as_str(), s.initial, s.terminal))
            .collect();
        assert_eq!(
            projected,
            vec![
                ("IDLE", true, false),
                ("WORKING", false, false),
                ("WAITING", false, false),
                ("DONE", false, true),
                ("FAILED", false, true),
                ("CANCELLED", false, true),
            ],
            "The projection of all six StateKind variants to (initial, terminal) must be consistent with abe-domain semantics"
        );
        // Every Contract state carries a locatable IR reference.
        assert_eq!(contract.allowed_states[0].ir_element_ref, "state:IDLE");
        assert_eq!(contract.allowed_states[5].ir_element_ref, "state:CANCELLED");
        // Consistency between the IR-side kind set and the projection result (so waiting is not treated as a terminal state).
        let terminal_kinds: Vec<StateKind> = ir
            .states
            .iter()
            .filter(|s| s.kind.is_terminal())
            .map(|s| s.kind)
            .collect();
        assert_eq!(terminal_kinds.len(), 3);
    }

    #[test]
    fn guarded_transition_records_semantic_loss_for_that_transition_only() {
        let ir = base_ir();
        let (contract, result) = approved_contract(&ir);
        let record = &result.manifest.records[0];

        assert_eq!(record.mapping_type, MappingType::Projection);
        assert!(
            record.mapping_type.may_lose_semantics(),
            "IR -> Contract is a projection and must declare possible semantic loss"
        );
        assert_eq!(record.semantic_loss.len(), 1);
        let loss = &record.semantic_loss[0];
        assert_eq!(
            loss.affected_elements,
            vec!["transition:T2".to_string()],
            "Only guarded transitions are affected"
        );
        assert!(
            loss.risk.is_some(),
            "Semantic loss must include a risk explanation"
        );
        assert!(result.manifest.has_semantic_loss());

        // Guards are passed through as opaque expressions; ABE does not interpret them.
        let guarded = contract
            .allowed_transitions
            .iter()
            .find(|t| t.transition_id.as_str() == "T2")
            .expect("T2 must be compiled");
        assert_eq!(guarded.guard.as_deref(), Some("result.ok == true"));
        let unguarded = contract
            .allowed_transitions
            .iter()
            .find(|t| t.transition_id.as_str() == "T1")
            .expect("T1 must be compiled");
        assert!(unguarded.guard.is_none());
        assert_eq!(unguarded.trigger, "START");
        assert_eq!(unguarded.ir_element_ref, "transition:T1");
    }

    #[test]
    fn unguarded_ir_declares_semantic_loss_without_affected_elements() {
        let mut ir = base_ir();
        for transition in &mut ir.transitions {
            transition.guard = None;
        }
        let (_, result) = approved_contract(&ir);
        let loss = &result.manifest.records[0].semantic_loss[0];

        assert!(
            loss.affected_elements.is_empty(),
            "With no guards the affected elements should be empty, but the semantic loss declaration must still exist"
        );
        assert!(loss.risk.is_some());
    }

    #[test]
    fn action_constraints_bind_actions_to_the_states_of_their_transition() {
        let ir = base_ir();
        let (contract, _) = approved_contract(&ir);

        let read = contract
            .action_constraints
            .iter()
            .find(|c| c.action_id.as_str() == "read")
            .expect("read action constraint");
        assert_eq!(
            read.allowed_in_states
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>(),
            vec!["IDLE", "WORKING", "WAITING"],
            "An action may only run in a state its own transition touches (source or target)"
        );
        assert!(read.requires_capability);
        assert_eq!(read.ir_element_ref, "action:read");

        let write = contract
            .action_constraints
            .iter()
            .find(|c| c.action_id.as_str() == "write")
            .expect("write action constraint");
        assert!(write.allowed_in_states.is_empty());
        assert!(
            !write.requires_capability,
            "An action with no declared capability must not be marked as requiring capability"
        );
    }

    #[test]
    fn capabilities_retry_and_timeout_project_from_actions() {
        let ir = base_ir();
        let (contract, _) = approved_contract(&ir);

        assert_eq!(contract.capability_requirements.len(), 1);
        let capability = &contract.capability_requirements[0];
        assert_eq!(capability.action_id.as_str(), "read");
        assert_eq!(capability.capability, "tool.read");
        assert!(
            capability.scope.is_none(),
            "Scope must not be fabricated when the IR does not declare one"
        );

        let read_policy = contract
            .retry_and_timeout_policies
            .iter()
            .find(|p| p.action_id.as_str() == "read")
            .expect("read retry policy");
        assert_eq!(read_policy.retry_class, "idempotent_only");
        assert_eq!(read_policy.timeout_ms, Some(5000));

        let write_policy = contract
            .retry_and_timeout_policies
            .iter()
            .find(|p| p.action_id.as_str() == "write")
            .expect("write retry policy");
        assert_eq!(write_policy.retry_class, "never");
        assert!(write_policy.timeout_ms.is_none());
    }

    #[test]
    fn prohibition_constraints_become_prohibited_behaviors() {
        let ir = base_ir();
        let (contract, _) = approved_contract(&ir);

        assert_eq!(
            contract.prohibited_behaviors.len(),
            1,
            "Only constraints with constraint_type = prohibition are forbidden behavior"
        );
        let prohibition = &contract.prohibited_behaviors[0];
        assert_eq!(prohibition.prohibition_id.as_str(), "C1");
        assert_eq!(
            prohibition.description,
            "Never write to the repository".to_string()
        );
        assert_eq!(
            prohibition.ir_element_ref.as_deref(),
            Some("constraint:C1"),
            "Forbidden behavior must be traceable to an IR constraint"
        );
    }

    #[test]
    fn evidence_bindings_preserve_missing_producer_kind() {
        let ir = base_ir();
        let (contract, _) = approved_contract(&ir);

        assert_eq!(contract.evidence_requirements.len(), 2);
        let bound = &contract.evidence_requirements[0];
        assert_eq!(bound.evidence_requirement_id.as_str(), "E1");
        assert_eq!(bound.producer_kind.as_deref(), Some("tool"));
        assert!(bound.required_for_completion);

        let unbound = &contract.evidence_requirements[1];
        assert!(
            unbound.producer_kind.is_none(),
            "When the IR has no bound producer, the Contract must not supply a default value (being unsatisfiable is what makes it fail-closed)"
        );
        assert!(!unbound.required_for_completion);
    }

    #[test]
    fn missing_behavior_profile_defaults_to_bp01() {
        let ir = base_ir();
        let (contract, _) = approved_contract(&ir);
        assert_eq!(contract.behavior_profile_id, "BP-01");

        let mut with_profile = ir;
        with_profile.agent_definition.behavior_profile_id = Some("BP-09".to_string());
        let (explicit, _) = approved_contract(&with_profile);
        assert_eq!(explicit.behavior_profile_id, "BP-09");
    }

    #[test]
    fn missing_validation_withholds_contract() {
        let ir = base_ir();
        let result = compiler().compile(&ir, None, &[]);

        assert_eq!(result.gate_decision, GateDecision::Deny);
        assert!(
            result.contract.is_none(),
            "No releasable Contract must be produced when the gate denies"
        );
        assert!(!result.released());
        assert!(
            result
                .gate_reasons
                .iter()
                .any(|r| r.contains("fail-closed")),
            "The denial reason for a missing verification report must be locatable: {:?}",
            result.gate_reasons
        );
    }

    #[test]
    fn blocking_validation_diagnostic_withholds_contract_even_when_passed() {
        let ir = base_ir();
        let validation = vec![Diagnostic::error(
            DiagnosticCode::new(DiagnosticCategory::Semantic, 1),
            "terminal state DONE has an outgoing transition",
        )
        .build()];

        let result = compiler().compile(&ir, Some(true), &validation);
        assert_eq!(
            result.gate_decision,
            GateDecision::Deny,
            "When there are error-level diagnostics from verification, release must be denied even if validation_passed = true"
        );
        assert!(result.contract.is_none());
        assert_eq!(
            result.gate_reasons,
            vec!["1 blocking diagnostic(s) present".to_string()]
        );
        assert!(
            result.diagnostics.is_empty(),
            "Compilation's own traceability diagnostics should be empty: the block comes from verification-phase diagnostics"
        );
        assert_eq!(
            result.manifest.records.len(),
            1,
            "Keep the mapping manifest even when denied"
        );
    }

    #[test]
    fn failed_validation_withholds_contract() {
        let ir = base_ir();
        let result = compiler().compile(&ir, Some(false), &[]);
        assert_eq!(result.gate_decision, GateDecision::Deny);
        assert!(result.contract.is_none());
        assert_eq!(
            result.gate_reasons,
            vec!["validation did not pass".to_string()]
        );
    }

    #[test]
    fn incomplete_ir_json_is_rejected() {
        let mut value: serde_json::Value =
            serde_json::from_str(BASE_IR_JSON).expect("fixture json");
        value
            .as_object_mut()
            .expect("fixture is an object")
            .remove("agent_definition");
        let raw = serde_json::to_string(&value).expect("re-serialize");
        let error = CanonicalIrPackage::from_json(&raw)
            .expect_err("IR missing agent_definition must fail to parse");
        assert!(
            error.to_string().contains("agent_definition"),
            "The parse error must name the missing field: {error}"
        );
    }
}
