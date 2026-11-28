//! 参考 Runtime（Reference Runtime）。
//!
//! 参考 Runtime 消费 Runtime Contract 并**强制执行**其中的约束，
//! 产生 Runtime Event 与 Evidence Envelope，供 Conformance Engine 检查。
//!
//! 依据 ABE-ENG-001 §12.3 步骤 14 与 §12.4：
//! - POC-006：Runtime 缺少 Capability → 拒绝派发
//! - POC-007：ToolCall 处于非法状态 → 拒绝派发
//!
//! **责任边界**（ABE-ENG-001 §5、§11）：
//! - 本模块**不**取代接入方的 Completion Authority —— 它只做强制执行与事件产出，
//!   不做业务「是否完成」的判定；
//! - 本模块**不**持有业务系统长期凭据 —— Capability 由外部提供，
//!   这里只校验「是否具备」；
//! - 本模块**不**执行真实外部副作用 —— 工具执行由注入的 `ToolExecutor` 负责。

use abe_contract::RuntimeContract;
use abe_core::{Digest, StableId};
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_evidence::{EvidenceEnvelope, EvidenceType, ProducerKind, TrustPolicy, VerificationStatus};

use crate::events::{RuntimeEvent, RuntimeEventKind};

/// 契约未声明 `runtime_observation` 要求时的证据自报名（参考 Runtime 的内部代号）。
const DEFAULT_RUNTIME_SOURCE: &str = "reference-runtime";

/// 契约未声明 `tool_result` 要求时的工具产物自报名（参考 Runtime 的内部代号）。
const DEFAULT_TOOL_SOURCE: &str = "reference-tool";

/// 拒绝原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RejectionReason {
    /// 当前状态不允许该动作。
    IllegalState,
    /// 缺少所需的 capability。
    MissingCapability,
    /// 动作不在契约允许列表中。
    ActionNotAllowed,
    /// 状态转换不在契约允许列表中。
    TransitionNotAllowed,
    /// 动作在当前状态下不允许。
    ActionNotAllowedInState,
}

impl RejectionReason {
    /// 机器可读名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            RejectionReason::IllegalState => "illegal_state",
            RejectionReason::MissingCapability => "missing_capability",
            RejectionReason::ActionNotAllowed => "action_not_allowed",
            RejectionReason::TransitionNotAllowed => "transition_not_allowed",
            RejectionReason::ActionNotAllowedInState => "action_not_allowed_in_state",
        }
    }
}

/// 派发决策。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DispatchDecision {
    /// 允许派发。
    Allow,
    /// 拒绝派发。
    Reject {
        /// 拒绝原因。
        reason: RejectionReason,
        /// 面向人的说明。
        message: String,
    },
}

impl DispatchDecision {
    /// 是否允许。
    pub fn is_allowed(&self) -> bool {
        matches!(self, DispatchDecision::Allow)
    }

    /// 拒绝时的诊断。
    pub fn diagnostic(&self) -> Option<Diagnostic> {
        match self {
            DispatchDecision::Allow => None,
            DispatchDecision::Reject { reason, message } => Some(
                Diagnostic::error(
                    DiagnosticCode::new(DiagnosticCategory::Conformance, 20),
                    message.clone(),
                )
                .remediation(rejection_remediation(*reason))
                .build(),
            ),
        }
    }
}

/// 拒绝后的修复建议。
fn rejection_remediation(reason: RejectionReason) -> &'static str {
    match reason {
        RejectionReason::IllegalState => "transition to a state that permits the action first",
        RejectionReason::MissingCapability => {
            "obtain a valid capability from the authorization engine before dispatching"
        }
        RejectionReason::ActionNotAllowed => "recompile the contract to include the action",
        RejectionReason::TransitionNotAllowed => {
            "use a transition that the Runtime Contract allows"
        }
        RejectionReason::ActionNotAllowedInState => {
            "dispatch the action only in the states listed by the contract"
        }
    }
}

/// 工具执行器：参考 Runtime 通过它执行外部动作。
///
/// 接口是**受控的**：实现方决定真实副作用如何发生，
/// 但 Runtime 本身在调用之前已经完成授权与状态检查。
pub trait ToolExecutor: Send + Sync {
    /// 执行一次只读工具调用。
    fn execute(&self, tool_call_id: &str, action_id: &str) -> Result<String, String>;
}

/// 不执行任何副作用的执行器（默认）。
///
/// 用于测试与「只验证强制执行逻辑、不触达外部系统」的场景。
#[derive(Clone, Debug, Default)]
pub struct NoopToolExecutor;

impl ToolExecutor for NoopToolExecutor {
    fn execute(&self, _tool_call_id: &str, action_id: &str) -> Result<String, String> {
        Ok(format!(
            "{{\"action\":\"{action_id}\",\"result\":\"noop\"}}"
        ))
    }
}

/// 参考 Runtime 的状态。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeState {
    /// 当前状态标识。
    pub current_state: StableId,
    /// 是否已终止。
    pub terminated: bool,
}

/// 参考 Runtime。
///
/// 消费 Runtime Contract，在每次派发前重新检查
/// **状态**、**动作授权**与 **Capability**。
pub struct ReferenceRuntime {
    contract: RuntimeContract,
    state: RuntimeState,
    /// 已授予的 capability 集合（名称 -> 作用域描述）。
    granted_capabilities: Vec<(String, Option<String>)>,
    /// 产生的事件。
    events: Vec<RuntimeEvent>,
    /// 产生的证据。
    evidence: Vec<EvidenceEnvelope>,
    /// 执行标识。
    execution_id: StableId,
    /// 事件序号（保证事件顺序稳定且可去重）。
    event_seq: u64,
    /// 时间戳提供者（便于确定性测试）。
    clock: Box<dyn Fn() -> String + Send + Sync>,
}

impl std::fmt::Debug for ReferenceRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReferenceRuntime")
            .field("execution_id", &self.execution_id)
            .field("state", &self.state)
            .field("events", &self.events.len())
            .field("evidence", &self.evidence.len())
            .finish()
    }
}

impl ReferenceRuntime {
    /// 构造参考 Runtime。
    ///
    /// 初始状态取契约中标记为 `initial` 的状态；
    /// 若契约没有初始状态，则拒绝构造（fail-closed）。
    pub fn new(contract: RuntimeContract, execution_id: StableId) -> Result<Self, String> {
        let initial_state_id = contract
            .allowed_states
            .iter()
            .find(|s| s.initial)
            .map(|s| s.state_id.clone())
            .ok_or_else(|| {
                "the Runtime Contract declares no initial state; refusing to start".to_string()
            })?;
        Ok(Self {
            contract,
            state: RuntimeState {
                current_state: initial_state_id,
                terminated: false,
            },
            granted_capabilities: Vec::new(),
            events: Vec::new(),
            evidence: Vec::new(),
            execution_id,
            event_seq: 0,
            clock: Box::new(|| "1970-01-01T00:00:00Z".to_string()),
        })
    }

    /// 使用自定义时钟（便于确定性测试）。
    pub fn with_clock(mut self, clock: Box<dyn Fn() -> String + Send + Sync>) -> Self {
        self.clock = clock;
        self
    }

    /// 授予 capability。
    pub fn grant_capability(&mut self, capability: impl Into<String>, scope: Option<String>) {
        self.granted_capabilities.push((capability.into(), scope));
    }

    /// 撤销 capability。
    pub fn revoke_capability(&mut self, capability: &str) {
        self.granted_capabilities.retain(|(c, _)| c != capability);
    }

    /// 当前状态。
    pub fn current_state(&self) -> &StableId {
        &self.state.current_state
    }

    /// 已产生的事件。
    pub fn events(&self) -> &[RuntimeEvent] {
        &self.events
    }

    /// 已产生的证据。
    pub fn evidence(&self) -> &[EvidenceEnvelope] {
        &self.evidence
    }

    /// 契约引用。
    pub fn contract(&self) -> &RuntimeContract {
        &self.contract
    }

    /// 契约对该证据类型声明的来源（`evidence_requirements[].source`）。
    ///
    /// 参考 Runtime 用它作为证据的 `producer` 自报名：证据要求绑定来源之后，
    /// Runtime 若继续用内部代号（`reference-tool`）自称，就满足不了自己消费的契约，
    /// 也掩盖了「这条单据到底代表哪个来源」的事实。
    fn declared_source(&self, evidence_type: EvidenceType) -> Option<&str> {
        self.contract
            .evidence_requirements
            .iter()
            .find(|requirement| {
                abe_evidence::EvidenceType::parse(&requirement.evidence_type) == Some(evidence_type)
                    && !requirement.source.trim().is_empty()
            })
            .map(|requirement| requirement.source.as_str())
    }

    /// 推进状态转换。
    ///
    /// 非法转换被拒绝并记录 `ActionRejected` 事件 —— 拒绝本身也是可观测事实。
    pub fn transition(&mut self, target_state: &StableId) -> DispatchDecision {
        let source = self.state.current_state.clone();
        let source_str = source.as_str().to_string();
        let target_str = target_state.as_str().to_string();

        if !self
            .contract
            .is_transition_allowed(&source_str, &target_str)
        {
            let message = format!(
                "transition `{source_str}` -> `{target_str}` is not allowed by the Runtime Contract"
            );
            self.record_rejection(RejectionReason::TransitionNotAllowed, &message, &[], None);
            return DispatchDecision::Reject {
                reason: RejectionReason::TransitionNotAllowed,
                message,
            };
        }

        self.state.current_state = target_state.clone();
        self.state.terminated = self
            .contract
            .state(&target_str)
            .map(|s| s.terminal)
            .unwrap_or(false);
        let event_id = self.next_event_id();
        let observed_at = (self.clock)();
        self.emit(RuntimeEvent {
            event_id,
            kind: RuntimeEventKind::StateTransition,
            execution_id: self.execution_id.clone(),
            attempt_id: None,
            tool_call_id: None,
            observed_at,
            behavior_element_refs: vec![
                format!("state:{source_str}"),
                format!("state:{target_str}"),
            ],
            source_state: Some(source),
            target_state: Some(target_state.clone()),
            action_id: None,
        });
        DispatchDecision::Allow
    }

    /// 尝试派发一次动作。
    ///
    /// 依次检查：
    /// 1. 动作是否在契约允许列表中（POC-007 的前提）；
    /// 2. 动作是否在**当前状态**下允许（I2 / POC-007）；
    /// 3. 是否具备所需 capability（I1 / POC-006）。
    pub fn dispatch(
        &mut self,
        action_id: &StableId,
        tool_call_id: Option<&str>,
        executor: &dyn ToolExecutor,
    ) -> DispatchDecision {
        let action_str = action_id.as_str().to_string();

        // 1. 动作必须在契约允许列表中
        let contract_action = self
            .contract
            .allowed_actions
            .iter()
            .find(|a| a.action_id == *action_id);
        if contract_action.is_none() {
            let message = format!(
                "action `{action_str}` is not present in the Runtime Contract's allowed actions"
            );
            self.record_rejection(
                RejectionReason::ActionNotAllowed,
                &message,
                &[],
                Some(action_id.clone()),
            );
            return DispatchDecision::Reject {
                reason: RejectionReason::ActionNotAllowed,
                message,
            };
        }

        // 2. 动作必须在当前状态下允许
        let constraint = self.contract.action_constraint(&action_str);
        let current = self.state.current_state.as_str().to_string();
        if let Some(constraint) = constraint {
            if !constraint.allowed_in_states.is_empty()
                && !constraint
                    .allowed_in_states
                    .iter()
                    .any(|s| s.as_str() == current)
            {
                let message = format!(
                    "action `{action_str}` is not allowed in the current state `{current}`"
                );
                self.record_rejection(
                    RejectionReason::ActionNotAllowedInState,
                    &message,
                    &[format!("state:{current}")],
                    Some(action_id.clone()),
                );
                return DispatchDecision::Reject {
                    reason: RejectionReason::ActionNotAllowedInState,
                    message,
                };
            }
        }

        // 3. 必须具备所需 capability
        let required = self
            .contract
            .capability_requirements
            .iter()
            .filter(|r| r.action_id == *action_id);
        for requirement in required {
            if !self.has_capability(&requirement.capability) {
                let message = format!(
                    "action `{action_str}` requires the capability `{}` which has not been granted",
                    requirement.capability
                );
                self.record_rejection(
                    RejectionReason::MissingCapability,
                    &message,
                    &[],
                    Some(action_id.clone()),
                );
                return DispatchDecision::Reject {
                    reason: RejectionReason::MissingCapability,
                    message,
                };
            }
        }

        // 通过全部检查：派发
        let call_id = tool_call_id
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("tc-{}", self.event_seq + 1));
        let event_id = self.next_event_id();
        let observed_at = (self.clock)();
        self.emit(RuntimeEvent {
            event_id,
            kind: RuntimeEventKind::ToolCall,
            execution_id: self.execution_id.clone(),
            attempt_id: None,
            tool_call_id: Some(
                StableId::new(call_id.clone())
                    .unwrap_or_else(|_| StableId::new("tc:invalid").expect("static id is valid")),
            ),
            observed_at,
            behavior_element_refs: vec![format!("action:{action_str}")],
            source_state: Some(self.state.current_state.clone()),
            target_state: Some(self.state.current_state.clone()),
            action_id: Some(action_id.clone()),
        });

        // 执行工具（可能是失败）
        match executor.execute(&call_id, &action_str) {
            Ok(payload) => {
                self.record_tool_evidence(&call_id, action_id, &action_str, &payload);
                DispatchDecision::Allow
            }
            Err(error) => {
                let message = format!("the tool call `{call_id}` failed: {error}");
                self.record_rejection(
                    RejectionReason::IllegalState,
                    &message,
                    &[format!("action:{action_str}")],
                    Some(action_id.clone()),
                );
                DispatchDecision::Reject {
                    reason: RejectionReason::IllegalState,
                    message,
                }
            }
        }
    }

    /// 产生一条 Runtime 观测证据（用于满足契约的证据要求）。
    pub fn record_runtime_evidence(
        &mut self,
        evidence_type: EvidenceType,
        action_id: Option<&str>,
    ) {
        let evidence_id = StableId::new(format!("ev-{}", self.evidence.len() + 1))
            .unwrap_or_else(|_| StableId::new("ev:invalid").expect("static id is valid"));
        let digest = Digest::of_str(&format!("runtime-evidence-{evidence_id}"));
        let observed_at = (self.clock)();
        let producer = self
            .declared_source(evidence_type)
            .unwrap_or(DEFAULT_RUNTIME_SOURCE)
            .to_string();
        let mut envelope = EvidenceEnvelope::new(
            evidence_id,
            evidence_type,
            producer,
            ProducerKind::Runtime,
            self.execution_id.clone(),
            observed_at,
            self.execution_id.as_str().to_string(),
            format!("runtime://{}", self.execution_id.as_str()),
            digest,
        );
        envelope.trust_level = TrustPolicy::evaluate(
            ProducerKind::Runtime,
            evidence_type,
            VerificationStatus::Verified,
        );
        envelope.verification_status = VerificationStatus::Verified;
        envelope.payload_media_type = "application/json".to_string();
        envelope.payload_ref = format!("evidence/{}.json", envelope.evidence_id);
        if let Some(action) = action_id {
            envelope
                .behavior_element_refs
                .push(format!("action:{action}"));
        }
        self.evidence.push(envelope);
    }

    fn record_tool_evidence(
        &mut self,
        call_id: &str,
        action_id: &StableId,
        action_str: &str,
        payload: &str,
    ) {
        let evidence_id = StableId::new(format!("ev-{}", self.evidence.len() + 1))
            .unwrap_or_else(|_| StableId::new("ev:invalid").expect("static id is valid"));
        let observed_at = (self.clock)();
        // 工具产物的自报名必须与契约 `evidence_requirements[].source` 对齐：
        // 证据要求绑定来源后，一份自称 `reference-tool` 的单据无法满足
        // 声明来源为 `read-only-tool` 的要求（二者语义上也不是同一个来源）。
        let producer = self
            .declared_source(EvidenceType::ToolResult)
            .unwrap_or(DEFAULT_TOOL_SOURCE)
            .to_string();
        let mut envelope = EvidenceEnvelope::new(
            evidence_id,
            EvidenceType::ToolResult,
            producer,
            ProducerKind::Tool,
            self.execution_id.clone(),
            observed_at,
            call_id.to_string(),
            format!("tool://{call_id}"),
            Digest::of_str(payload),
        );
        envelope.tool_call_id = StableId::new(call_id).ok();
        envelope
            .behavior_element_refs
            .push(format!("action:{action_str}"));
        // 信任等级由策略决定，不硬编码（ABE-ENG-001 §11）：
        // `Tool` + `tool_result` 只是工具自己的说法 → `SelfReported`。
        // 工具若要代理外部确认，必须产出 `EvidenceType::ExternalConfirmation`。
        envelope.trust_level = TrustPolicy::evaluate(
            ProducerKind::Tool,
            EvidenceType::ToolResult,
            VerificationStatus::Verified,
        );
        envelope.verification_status = VerificationStatus::Verified;
        envelope.payload_media_type = "application/json".to_string();
        envelope.payload_ref = format!("evidence/{}.json", envelope.evidence_id);
        let _ = action_id;
        self.evidence.push(envelope);
    }

    fn record_rejection(
        &mut self,
        reason: RejectionReason,
        message: &str,
        element_refs: &[String],
        action_id: Option<StableId>,
    ) {
        let mut refs = vec![format!("rejection:{}", reason.as_str())];
        refs.extend(element_refs.iter().cloned());
        if let Some(action) = &action_id {
            refs.push(format!("action:{action}"));
        }
        // 拒绝原因文本也进入可观测事实，便于事后审计
        let rejection_detail = format!("rejection_detail:{message}");
        let event_id = self.next_event_id();
        let observed_at = (self.clock)();
        self.emit(RuntimeEvent {
            event_id,
            kind: RuntimeEventKind::ActionRejected,
            execution_id: self.execution_id.clone(),
            attempt_id: None,
            tool_call_id: None,
            observed_at,
            behavior_element_refs: {
                refs.push(rejection_detail);
                refs
            },
            source_state: Some(self.state.current_state.clone()),
            target_state: None,
            action_id,
        });
    }

    fn has_capability(&self, capability: &str) -> bool {
        self.granted_capabilities
            .iter()
            .any(|(name, _)| name == capability)
    }

    fn next_event_id(&mut self) -> StableId {
        self.event_seq += 1;
        StableId::new(format!("evt-{}", self.event_seq))
            .unwrap_or_else(|_| StableId::new("evt:invalid").expect("static id is valid"))
    }

    fn emit(&mut self, event: RuntimeEvent) {
        self.events.push(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contract() -> RuntimeContract {
        RuntimeContract {
            contract_id: StableId::new("contract:test").unwrap(),
            contract_version: abe_core::Version::new(0, 1, 0),
            source_ir_id: StableId::new("pkg:test").unwrap(),
            source_ir_digest: Digest::of_str("test"),
            behavior_profile_id: "BP-01".to_string(),
            profile_version: abe_core::Version::new(0, 1, 0),
            runtime_compatibility: abe_contract::RuntimeCompatibility {
                runtime_id: "reference".to_string(),
                min_contract_version: abe_core::Version::new(0, 1, 0),
                max_contract_version: abe_core::Version::new(0, 1, 0),
                enforced_features: vec![
                    "state_machine".to_string(),
                    "capability_check".to_string(),
                ],
                declared_unenforced_features: Vec::new(),
            },
            allowed_states: vec![
                abe_contract::ContractState {
                    state_id: StableId::new("CREATED").unwrap(),
                    initial: true,
                    terminal: false,
                    ir_element_ref: "state:CREATED".to_string(),
                },
                abe_contract::ContractState {
                    state_id: StableId::new("WAITING_TOOL").unwrap(),
                    initial: false,
                    terminal: false,
                    ir_element_ref: "state:WAITING_TOOL".to_string(),
                },
            ],
            allowed_transitions: vec![abe_contract::ContractTransition {
                transition_id: StableId::new("TR-1").unwrap(),
                source_state: StableId::new("CREATED").unwrap(),
                target_state: StableId::new("WAITING_TOOL").unwrap(),
                trigger: "prepare_dispatch".to_string(),
                guard: None,
                ir_element_ref: "transition:TR-1".to_string(),
            }],
            allowed_actions: vec![abe_contract::ContractAction {
                action_id: StableId::new("dispatch_read_tool").unwrap(),
                actor_ref: StableId::new("agent").unwrap(),
                risk_class: "medium".to_string(),
                ir_element_ref: "action:dispatch_read_tool".to_string(),
            }],
            action_constraints: vec![abe_contract::ActionConstraint {
                action_id: StableId::new("dispatch_read_tool").unwrap(),
                allowed_in_states: vec![StableId::new("WAITING_TOOL").unwrap()],
                requires_capability: true,
                ir_element_ref: "action:dispatch_read_tool".to_string(),
            }],
            capability_requirements: vec![abe_contract::CapabilityRequirement {
                action_id: StableId::new("dispatch_read_tool").unwrap(),
                capability: "tool.read".to_string(),
                scope: None,
            }],
            retry_and_timeout_policies: Vec::new(),
            evidence_requirements: Vec::new(),
            prohibited_behaviors: Vec::new(),
            mapping_manifest_ref: "generated/manifests/test.json".to_string(),
            validation_report_refs: Vec::new(),
        }
    }

    #[test]
    fn refuses_to_start_without_initial_state() {
        let mut c = contract();
        c.allowed_states[0].initial = false;
        assert!(ReferenceRuntime::new(c, StableId::new("exec:1").unwrap()).is_err());
    }

    #[test]
    fn poc_007_rejects_dispatch_in_illegal_state() {
        let mut runtime =
            ReferenceRuntime::new(contract(), StableId::new("exec:1").unwrap()).unwrap();
        let decision = runtime.dispatch(
            &StableId::new("dispatch_read_tool").unwrap(),
            Some("tc-1"),
            &NoopToolExecutor,
        );
        assert_eq!(
            decision,
            DispatchDecision::Reject {
                reason: RejectionReason::ActionNotAllowedInState,
                message:
                    "action `dispatch_read_tool` is not allowed in the current state `CREATED`"
                        .to_string(),
            }
        );
        // 拒绝必须被记录为可观测事件
        assert!(runtime
            .events()
            .iter()
            .any(|e| e.kind == RuntimeEventKind::ActionRejected));
    }

    #[test]
    fn poc_006_rejects_dispatch_without_capability() {
        let mut runtime =
            ReferenceRuntime::new(contract(), StableId::new("exec:1").unwrap()).unwrap();
        runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
        // 故意不授予 capability
        let decision = runtime.dispatch(
            &StableId::new("dispatch_read_tool").unwrap(),
            Some("tc-1"),
            &NoopToolExecutor,
        );
        assert!(matches!(
            decision,
            DispatchDecision::Reject {
                reason: RejectionReason::MissingCapability,
                ..
            }
        ));
    }

    #[test]
    fn allows_dispatch_with_capability_in_correct_state() {
        let mut runtime =
            ReferenceRuntime::new(contract(), StableId::new("exec:1").unwrap()).unwrap();
        runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
        runtime.grant_capability("tool.read", None);
        let decision = runtime.dispatch(
            &StableId::new("dispatch_read_tool").unwrap(),
            Some("tc-1"),
            &NoopToolExecutor,
        );
        assert!(decision.is_allowed());
        assert_eq!(runtime.evidence().len(), 1);
    }

    #[test]
    fn rejects_action_not_in_contract() {
        let mut runtime =
            ReferenceRuntime::new(contract(), StableId::new("exec:1").unwrap()).unwrap();
        runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
        let decision = runtime.dispatch(
            &StableId::new("unknown_action").unwrap(),
            Some("tc-1"),
            &NoopToolExecutor,
        );
        assert!(matches!(
            decision,
            DispatchDecision::Reject {
                reason: RejectionReason::ActionNotAllowed,
                ..
            }
        ));
    }

    #[test]
    fn rejects_unauthorized_transition() {
        let mut runtime =
            ReferenceRuntime::new(contract(), StableId::new("exec:1").unwrap()).unwrap();
        let decision = runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
        assert!(decision.is_allowed());
        // WAITING_TOOL -> CREATED 未被契约允许
        let decision = runtime.transition(&StableId::new("CREATED").unwrap());
        assert!(matches!(
            decision,
            DispatchDecision::Reject {
                reason: RejectionReason::TransitionNotAllowed,
                ..
            }
        ));
    }

    /// AC1：Runtime 产出的证据，其 `trust_level` 必须等于 `TrustPolicy::evaluate` 的值。
    ///
    /// | 证据 | producer_kind | evidence_type | evaluate(...) | envelope 实际值 |
    /// | --- | --- | --- | --- | --- |
    /// | Runtime 观测 | runtime | runtime_observation | runtime_observed | runtime_observed |
    /// | Tool 结果 | tool | tool_result | self_reported | self_reported |
    #[test]
    fn runtime_evidence_trust_levels_are_the_policy_values() {
        let mut runtime =
            ReferenceRuntime::new(contract(), StableId::new("exec:1").unwrap()).unwrap();
        runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
        runtime.grant_capability("tool.read", None);
        runtime.record_runtime_evidence(
            abe_evidence::EvidenceType::RuntimeObservation,
            Some("authorize_read_tool"),
        );
        assert!(runtime
            .dispatch(
                &StableId::new("dispatch_read_tool").unwrap(),
                Some("tc-1"),
                &NoopToolExecutor,
            )
            .is_allowed());

        assert_eq!(runtime.evidence().len(), 2);
        for envelope in runtime.evidence() {
            let policy_value = TrustPolicy::evaluate(
                envelope.producer_kind,
                envelope.evidence_type,
                envelope.verification_status,
            );
            assert_eq!(
                envelope.trust_level,
                policy_value,
                "证据 `{}`（{:?}/{:?}）声明 {}，策略值是 {}",
                envelope.evidence_id,
                envelope.producer_kind,
                envelope.evidence_type,
                envelope.trust_level.as_str(),
                policy_value.as_str()
            );
            assert!(
                !TrustPolicy::is_trust_escalation(envelope),
                "Runtime 自己的产出不得被判为越级：`{}`",
                envelope.evidence_id
            );
        }

        let tool_evidence = runtime
            .evidence()
            .iter()
            .find(|envelope| envelope.producer_kind == ProducerKind::Tool)
            .expect("派发成功必须产出工具证据");
        assert_eq!(tool_evidence.evidence_type, EvidenceType::ToolResult);
        assert_eq!(
            tool_evidence.trust_level,
            abe_evidence::TrustLevel::SelfReported,
            "tool_result 只能是工具自述，不得声明 externally_confirmed"
        );
    }

    /// 参考 Runtime 的证据自报名必须跟契约声明的来源一致。
    ///
    /// 证据要求绑定 `producer_kind` + `source` 之后，一份自称内部代号
    /// （`reference-tool`）的 `tool_result` 满足不了声明来源为 `read-only-tool`
    /// 的 `EV-TOOLRESULT` —— 参考 Runtime 会「自己产出的证据过不了自己消费的契约」。
    #[test]
    fn evidence_producer_follows_the_contract_declared_source() {
        let mut contract = contract();
        contract
            .evidence_requirements
            .push(abe_contract::EvidenceBinding {
                evidence_requirement_id: StableId::new("EV-TOOLRESULT").expect("valid id"),
                evidence_type: "tool_result".to_string(),
                source: "read-only-tool".to_string(),
                producer_kind: Some("tool".to_string()),
                trust_level: "self_reported".to_string(),
                required_for_completion: true,
            });

        let mut runtime =
            ReferenceRuntime::new(contract, StableId::new("exec:source").expect("valid id"))
                .expect("contract declares an initial state");
        runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
        runtime.grant_capability("tool.read", None);
        assert!(runtime
            .dispatch(
                &StableId::new("dispatch_read_tool").unwrap(),
                Some("tc-1"),
                &NoopToolExecutor,
            )
            .is_allowed());

        let envelope = runtime
            .evidence()
            .iter()
            .find(|envelope| envelope.evidence_type == EvidenceType::ToolResult)
            .expect("派发成功必须产出工具证据");
        assert_eq!(
            envelope.producer, "read-only-tool",
            "证据自报名必须取契约声明的来源，而不是 Runtime 的内部代号"
        );
        let binding = abe_evidence::EvidenceRequirementBinding {
            evidence_type: "tool_result",
            trust_level: "self_reported",
            producer_kind: Some("tool"),
            source: "read-only-tool",
        };
        assert!(
            binding.is_satisfied_by(envelope),
            "参考 Runtime 自己产出的证据必须满足它消费的契约要求"
        );
    }
}
