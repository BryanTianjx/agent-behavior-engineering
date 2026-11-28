//! 跨模型一致性验证（CV 规则引擎）。
//!
//! 依据 ABE-ARCH-001 §9 的跨模型检查表：
//! - CV-002 BPMN ↔ SDL：流程节点触发的状态转换合法，异常分支与终态一致
//! - CV-003 BPMN ↔ MSC：需要外部交互的流程活动具有对应交互场景
//! - CV-004 MSC ↔ SDL：消息接收/发送与当前状态及转换守卫一致
//! - CV-005 SDL ↔ Petri Net：并发状态、同步条件和资源约束不冲突（见 abe-analysis-petri）
//! - CV-009 IR ↔ Runtime：Runtime Contract 覆盖必需行为与禁止行为
//! - CV-010 Runtime ↔ Evidence：事件关联完整，证据满足来源、完整性和可信级别要求
//!
//! **关键设计**：Canonical IR 是**连接键**（join key）。
//! 各模型视图都是 IR 的派生投影，跨模型检查回答的是
//! 「这个派生视图是否忠实反映了 IR，以及视图之间是否自洽」。
//! IR 永远是判据，视图是被告。
//!
//! 约束（ABE-ENG-001 §5）：本 crate **不**直接调用外部形式化工具。

use abe_contract::RuntimeContract;
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_domain::Message;
use abe_evidence::EvidenceEnvelope;
use abe_ir::{BehaviorTransition, CanonicalIrPackage, TransitionTrigger};
use abe_model::ModelAst;

/// 运行事件的最小投影。
///
/// 定义在本 crate 内是为了避免 `abe-validator`（L3）反向依赖
/// `abe-conformance`（L5）；由上层适配。
#[derive(Clone, Debug)]
pub struct EventRef<'a> {
    /// 事件标识。
    pub event_id: &'a str,
    /// 所属执行。
    pub execution_id: &'a str,
    /// 关联的 IR 元素引用。
    pub behavior_element_refs: &'a [String],
}

/// 跨模型检查输入。
#[derive(Clone, Copy, Debug)]
pub struct CrossModelInput<'a> {
    /// Canonical IR（判据来源）。
    pub ir: &'a CanonicalIrPackage,
    /// MSC 视图。
    pub msc: Option<&'a ModelAst>,
    /// SDL 视图。
    pub sdl: Option<&'a ModelAst>,
    /// BPMN 视图。
    pub bpmn: Option<&'a ModelAst>,
    /// Runtime Contract。
    pub contract: Option<&'a RuntimeContract>,
    /// 证据。
    pub evidence: &'a [EvidenceEnvelope],
    /// 运行事件。
    pub events: &'a [EventRef<'a>],
}

impl<'a> CrossModelInput<'a> {
    /// 构造只含 IR 的输入。
    pub fn new(ir: &'a CanonicalIrPackage) -> Self {
        Self {
            ir,
            msc: None,
            sdl: None,
            bpmn: None,
            contract: None,
            evidence: &[],
            events: &[],
        }
    }
}

/// 跨模型规则。
///
/// 规则可以分布在不同层级的 crate 中（只要不违反依赖方向），
/// 由调用方组合成规则集。
pub trait CrossModelRule: Send + Sync {
    /// 规则编号，例如 `CV-002`。
    fn rule_id(&self) -> &'static str;
    /// 规则描述。
    fn description(&self) -> &'static str;
    /// 执行检查。
    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic>;
}

/// 跨模型检查报告。
#[derive(Clone, Debug, Default)]
pub struct CrossModelReport {
    /// 诊断。
    pub diagnostics: Vec<Diagnostic>,
    /// 已执行的规则。
    pub rules_evaluated: Vec<String>,
}

impl CrossModelReport {
    /// 是否通过（无 error 级诊断）。
    pub fn passed(&self) -> bool {
        !self.diagnostics.iter().any(|d| d.is_blocking())
    }

    /// 阻断性诊断数量。
    pub fn blocking_count(&self) -> usize {
        self.diagnostics.iter().filter(|d| d.is_blocking()).count()
    }
}

/// 跨模型验证器。
#[derive(Default)]
pub struct CrossModelValidator {
    rules: Vec<Box<dyn CrossModelRule>>,
}

impl CrossModelValidator {
    /// 构造验证器。
    pub fn new() -> Self {
        Self::default()
    }

    /// 注册规则。
    pub fn register(&mut self, rule: Box<dyn CrossModelRule>) -> &mut Self {
        self.rules.push(rule);
        self
    }

    /// 规则数量。
    pub fn len(&self) -> usize {
        self.rules.len()
    }

    /// 是否没有规则。
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// 执行全部规则。
    pub fn validate(&self, input: &CrossModelInput<'_>) -> CrossModelReport {
        let mut report = CrossModelReport::default();
        for rule in &self.rules {
            report.rules_evaluated.push(rule.rule_id().to_string());
            report.diagnostics.extend(rule.check(input));
        }
        report
    }
}

// ------------------------------------------------------------------
// CV-002 / CV-003 / CV-004 / CV-009 的内建规则
// ------------------------------------------------------------------

/// CV-002 —— BPMN ↔ SDL 一致性。
///
/// 断言：
/// 1. SDL 视图中的每条转换都必须能在 IR 中找到对应；
///    SDL 不得允许 IR 未授权的路径。
/// 2. BPMN 视图中的每个活动都必须映射到 IR 的某个 Action。
pub struct Cv002Rule;

impl CrossModelRule for Cv002Rule {
    fn rule_id(&self) -> &'static str {
        "CV-002"
    }

    fn description(&self) -> &'static str {
        "BPMN / SDL views must be consistent with the Canonical IR"
    }

    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic> {
        let mut out = Vec::new();

        if let Some(sdl) = input.sdl {
            for transition in &sdl.transitions {
                let authorized = input.ir.transitions.iter().any(|t| {
                    t.source_state == transition.source_state
                        && t.target_state == transition.target_state
                });
                if !authorized {
                    out.push(
                        Diagnostic::error(
                            DiagnosticCode::new(DiagnosticCategory::CrossModel, 2),
                            format!(
                                "SDL permits the transition `{}` -> `{}` that the Canonical IR does not authorize",
                                transition.source_state, transition.target_state
                            ),
                        )
                        .element_ref(format!("state:{}", transition.source_state))
                        .element_ref(format!("state:{}", transition.target_state))
                        .remediation(
                            "add the transition to the Canonical IR or correct the SDL model",
                        )
                        .build(),
                    );
                }
            }
        }

        if let Some(bpmn) = input.bpmn {
            for activity in &bpmn.messages {
                let mapped = activity
                    .node
                    .ir_element_ref
                    .as_ref()
                    .and_then(|r| input.ir.action(r.as_str()));
                if mapped.is_none() {
                    out.push(
                        Diagnostic::error(
                            DiagnosticCode::new(DiagnosticCategory::CrossModel, 2),
                            format!(
                                "BPMN activity `{}` is not mapped to any Canonical IR action",
                                activity.node.name
                            ),
                        )
                        .element_ref(format!("bpmn:{}", activity.node.node_id))
                        .remediation(
                            "map the BPMN activity to an IR action through the abe:irElementRef extension",
                        )
                        .build(),
                    );
                }
            }
        }

        out
    }
}

/// CV-003 —— BPMN ↔ MSC 交互完整性。
///
/// 断言：
/// 1. 交互场景声明的每条消息都必须出现在 MSC 视图中；
/// 2. 需要外部交互（声明了 capability 要求）的动作，
///    必须有由其执行者发出的消息被某个交互场景覆盖。
pub struct Cv003Rule;

impl CrossModelRule for Cv003Rule {
    fn rule_id(&self) -> &'static str {
        "CV-003"
    }

    fn description(&self) -> &'static str {
        "process activities that need external interaction must have a matching interaction scenario"
    }

    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic> {
        let mut out = Vec::new();

        if let Some(msc) = input.msc {
            for interaction in &input.ir.interactions {
                for message_ref in &interaction.message_refs {
                    let message = input
                        .ir
                        .messages
                        .iter()
                        .find(|m| &m.message_id == message_ref);
                    let message = match message {
                        Some(m) => m,
                        None => continue, // 引用完整性由 ABE-SEM-001 负责
                    };
                    let present = msc.messages.iter().any(|n| n.node.name == message.name);
                    if !present {
                        out.push(
                            Diagnostic::error(
                                DiagnosticCode::new(DiagnosticCategory::CrossModel, 3),
                                format!(
                                    "the interaction scenario `{}` requires the message `{}` but the MSC view does not contain it",
                                    interaction.name, message.name
                                ),
                            )
                            .element_ref(format!("interaction:{}", interaction.interaction_id))
                            .element_ref(format!("message:{}", message.message_id))
                            .remediation(
                                "regenerate the MSC view or remove the message from the interaction scenario",
                            )
                            .build(),
                        );
                    }
                }
            }
        }

        // 需要外部交互的动作必须有被交互场景覆盖的消息
        let covered_actors = covered_message_actors(input);
        for action in &input.ir.actions {
            if action.capability_requirements.is_empty() {
                continue;
            }
            if !covered_actors
                .iter()
                .any(|a| a == action.actor_ref.as_str())
            {
                out.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::CrossModel, 3),
                        format!(
                            "action `{}` requires an external interaction but no interaction scenario covers a message sent by `{}`",
                            action.action_id, action.actor_ref
                        ),
                    )
                    .element_ref(format!("action:{}", action.action_id))
                    .element_ref(format!("actor:{}", action.actor_ref))
                    .remediation("declare an interaction scenario covering the external call")
                    .build(),
                );
            }
        }

        out
    }
}

/// 被交互场景覆盖的消息发送方。
fn covered_message_actors(input: &CrossModelInput<'_>) -> Vec<String> {
    let mut actors = Vec::new();
    for interaction in &input.ir.interactions {
        for message_ref in &interaction.message_refs {
            if let Some(message) = input
                .ir
                .messages
                .iter()
                .find(|m| &m.message_id == message_ref)
            {
                actors.push(message.sender_ref.as_str().to_string());
            }
        }
    }
    actors.sort();
    actors.dedup();
    actors
}

/// CV-004 —— MSC ↔ SDL 交互与状态一致性。
///
/// 断言：IR 中每条**接收方向**的消息（响应）所声明的状态，
/// 必须在 SDL 视图中存在一条从该状态出发、由该消息触发的转换。
///
/// 诊断消息与 ABE-ENG-001 附录 B 的示例一致：
/// `MSC response is not enabled by the current SDL state`。
pub struct Cv004Rule;

impl CrossModelRule for Cv004Rule {
    fn rule_id(&self) -> &'static str {
        "CV-004"
    }

    fn description(&self) -> &'static str {
        "messages must be enabled by the current state in the SDL view"
    }

    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic> {
        let mut out = Vec::new();

        let sdl = match input.sdl {
            Some(sdl) => sdl,
            None => return out,
        };

        for message in &input.ir.messages {
            if message.direction != abe_domain::MessageDirection::Receive {
                continue;
            }
            let state_ref = match &message.state_ref {
                Some(s) => s,
                None => continue,
            };

            let enabled = sdl
                .transitions
                .iter()
                .any(|t| t.source_state == *state_ref && sdl_trigger_matches(t, message));

            if !enabled {
                out.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::CrossModel, 4),
                        "MSC response is not enabled by the current SDL state",
                    )
                    .element_ref(format!("state:{}", state_ref))
                    .element_ref(format!("message:{}", message.message_id))
                    .remediation("Add a legal transition or correct the MSC interaction")
                    .build(),
                );
            }
        }

        out
    }
}

/// SDL 视图中的转换是否由该消息触发。
fn sdl_trigger_matches(transition: &abe_model::TransitionNode, message: &Message) -> bool {
    let trigger = transition.trigger.trim();
    trigger == message.name
        || trigger == message.message_id.as_str()
        || trigger.contains(message.name.as_str())
        || trigger.contains(message.message_id.as_str())
}

/// CV-009 —— IR ↔ Runtime 契约覆盖。
///
/// 断言：Runtime Contract 必须覆盖 IR 的全部状态与转换，
/// 并且 IR 中标记为 `prohibition` 的约束必须出现在契约的禁止行为中。
pub struct Cv009Rule;

impl CrossModelRule for Cv009Rule {
    fn rule_id(&self) -> &'static str {
        "CV-009"
    }

    fn description(&self) -> &'static str {
        "the Runtime Contract must cover the required and prohibited behaviour"
    }

    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic> {
        let mut out = Vec::new();

        let contract = match input.contract {
            Some(c) => c,
            None => return out,
        };

        for state in &input.ir.states {
            if contract.state(state.state_id.as_str()).is_none() {
                out.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::CrossModel, 9),
                        format!(
                            "the Runtime Contract does not cover the state `{}`",
                            state.state_id
                        ),
                    )
                    .element_ref(format!("state:{}", state.state_id))
                    .remediation("recompile the contract from the validated IR")
                    .build(),
                );
            }
        }

        for transition in &input.ir.transitions {
            let covered = contract.allowed_transitions.iter().any(|t| {
                t.source_state == transition.source_state
                    && t.target_state == transition.target_state
            });
            if !covered {
                out.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::CrossModel, 9),
                        format!(
                            "the Runtime Contract does not cover the transition `{}` -> `{}`",
                            transition.source_state, transition.target_state
                        ),
                    )
                    .element_ref(format!("transition:{}", transition.transition_id))
                    .remediation("recompile the contract from the validated IR")
                    .build(),
                );
            }
        }

        for constraint in &input.ir.constraints {
            if constraint.constraint_type != "prohibition" {
                continue;
            }
            let covered = contract
                .prohibited_behaviors
                .iter()
                .any(|p| p.prohibition_id == constraint.constraint_id);
            if !covered {
                out.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::CrossModel, 9),
                        format!(
                            "the prohibition `{}` is not present in the Runtime Contract's prohibited behaviours",
                            constraint.constraint_id
                        ),
                    )
                    .element_ref(format!("constraint:{}", constraint.constraint_id))
                    .remediation("recompile the contract from the validated IR")
                    .build(),
                );
            }
        }

        out
    }
}

/// 判断 IR 转换是否由指定消息触发。
pub fn ir_transition_triggers_message(transition: &BehaviorTransition, message: &Message) -> bool {
    match &transition.trigger {
        TransitionTrigger::Message(reference) => {
            reference.id() == message.message_id.as_str() || reference.id() == message.name
        }
        TransitionTrigger::Event(name) => name == &message.name,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abe_core::StableId;
    use abe_domain::{Actor, ActorKind, BehaviorState, MessageDirection, StateKind};
    use std::collections::BTreeMap;

    fn ir_with_message() -> CanonicalIrPackage {
        CanonicalIrPackage {
            package_id: StableId::new("pkg:x").unwrap(),
            schema_version: abe_core::Version::new(0, 1, 0),
            behavior_version: abe_core::Version::new(0, 1, 0),
            project_id: StableId::new("project:x").unwrap(),
            agent_definition: abe_domain::AgentDefinition::new(
                StableId::new("agent:x").unwrap(),
                "X",
                abe_domain::AgentKind::SimpleTool,
                "0.1.0",
            ),
            requirements: Vec::new(),
            actors: vec![
                Actor::new(StableId::new("agent").unwrap(), "Agent", ActorKind::Agent),
                Actor::new(StableId::new("tool").unwrap(), "Tool", ActorKind::Tool),
            ],
            goals: Vec::new(),
            tasks: Vec::new(),
            actions: Vec::new(),
            states: vec![BehaviorState {
                state_id: StableId::new("WAITING_TOOL").unwrap(),
                name: "WAITING_TOOL".into(),
                kind: StateKind::Waiting,
                requirement_refs: Vec::new(),
            }],
            transitions: Vec::new(),
            interactions: Vec::new(),
            workflows: Vec::new(),
            constraints: Vec::new(),
            evidence_requirements: Vec::new(),
            resources: Vec::new(),
            messages: vec![Message {
                message_id: StableId::new("TOOL_RESULT").unwrap(),
                sender_ref: StableId::new("tool").unwrap(),
                receiver_ref: StableId::new("agent").unwrap(),
                direction: MessageDirection::Receive,
                name: "TOOL_RESULT".into(),
                payload_ref: None,
                state_ref: Some(StableId::new("WAITING_TOOL").unwrap()),
            }],
            trace_links: Vec::new(),
            extensions: BTreeMap::new(),
        }
    }

    #[test]
    fn cv_004_reports_unenabled_response() {
        let ir = ir_with_message();
        let sdl = abe_model::ModelAst::default(); // 空 SDL：没有转换
        let input = CrossModelInput {
            ir: &ir,
            msc: None,
            sdl: Some(&sdl),
            bpmn: None,
            contract: None,
            evidence: &[],
            events: &[],
        };
        let diagnostics = Cv004Rule.check(&input);
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].code.to_string(), "ABE-CROSS-004");
        assert_eq!(
            diagnostics[0].message,
            "MSC response is not enabled by the current SDL state"
        );
        assert!(diagnostics[0]
            .element_refs
            .contains(&"state:WAITING_TOOL".to_string()));
        assert!(diagnostics[0]
            .element_refs
            .contains(&"message:TOOL_RESULT".to_string()));
    }
}
