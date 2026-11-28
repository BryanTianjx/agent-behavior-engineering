//! 行为编译器。

use abe_contract::{
    ActionConstraint, CapabilityRequirement, ContractAction, ContractState, ContractTransition,
    EvidenceBinding, ProhibitedBehavior, RetryTimeoutPolicy, RuntimeCompatibility, RuntimeContract,
};
use abe_core::{StableId, Version};
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_ir::CanonicalIrPackage;
use abe_transform::{MappingManifest, MappingRecord, MappingType};

use crate::gate::{CompilationGate, GateDecision};

/// 编译结果。
#[derive(Clone, Debug)]
pub struct CompilationResult {
    /// 生成的契约（门禁通过时为 `Some`）。
    pub contract: Option<RuntimeContract>,
    /// 映射清单。
    pub manifest: MappingManifest,
    /// 编译诊断。
    pub diagnostics: Vec<Diagnostic>,
    /// 门禁判定。
    pub gate_decision: GateDecision,
    /// 门禁理由。
    pub gate_reasons: Vec<String>,
}

impl CompilationResult {
    /// 是否成功产出可发布契约。
    pub fn released(&self) -> bool {
        self.gate_decision == GateDecision::Allow && self.contract.is_some()
    }
}

/// 行为编译器。
#[derive(Clone, Debug)]
pub struct Compiler {
    gate: CompilationGate,
    rule_set_version: String,
    contract_version: Version,
    runtime_compatibility: RuntimeCompatibility,
}

impl Compiler {
    /// 构造编译器。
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

    /// 编译 IR 到 Runtime Contract。
    ///
    /// `validation_passed` 为 `None` 表示没有验证报告 —— 门禁会 fail-closed 拒绝发布。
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

        // 动作约束：动作只能在其 source state 出现
        let mut action_constraints = Vec::new();
        for action in &ir.actions {
            let allowed_in_states: Vec<StableId> = ir
                .transitions
                .iter()
                .filter(|t| {
                    t.action_refs
                        .iter()
                        .any(|r| r.id() == action.action_id.as_str())
                })
                .map(|t| t.source_state.clone())
                .collect();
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

        // 禁止行为：来自约束中标记为禁止类型的条目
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

        // 追溯性检查：每个 Action / Transition 必须能追溯到 IR element_id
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

        // ABE-ADR-011：可视化产物恒为派生视图，**不得**成为 Contract 的来源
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

        // 门禁同时考虑本次编译产生的诊断与验证阶段的诊断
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
