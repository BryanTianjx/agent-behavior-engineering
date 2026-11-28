//! 跨模型一致性验证（CV 规则引擎）。
//!
//! 依据 ABE-ARCH-001 §9 的跨模型检查表：
//! - CV-001 HTN ↔ BPMN：任务分解覆盖流程活动，未映射任务必须显式声明
//! - CV-002 BPMN ↔ SDL：流程节点触发的状态转换合法，异常分支与终态一致
//! - CV-003 BPMN ↔ MSC：需要外部交互的流程活动具有对应交互场景
//! - CV-004 MSC ↔ SDL：消息接收/发送与当前状态及转换守卫一致
//! - CV-005 SDL ↔ Petri Net：并发状态、同步条件和资源约束不冲突
//! - CV-006 IR ↔ DMN/Policy：决策结果不违反行为约束和授权需求
//! - CV-007 IR ↔ TLA+：状态变量、动作和不变量具有可追溯映射
//! - CV-008 IR ↔ UPPAAL：时间约束映射完整，时钟假设明确
//! - CV-009 IR ↔ Runtime：Runtime Contract 覆盖必需行为与禁止行为
//! - CV-010 Runtime ↔ Evidence：事件关联完整，证据满足来源、完整性和可信级别要求
//!
//! **关键设计**：Canonical IR 是**连接键**（join key）。
//! 各模型视图都是 IR 的派生投影，跨模型检查回答的是
//! 「这个派生视图是否忠实反映了 IR，以及视图之间是否自洽」。
//! IR 永远是判据，视图是被告。
//!
//! **本模块的规则只判定映射与覆盖，不判定形式化性质是否成立**。
//! 例如 CV-007 检查「TLA+ 模块是否可追溯到 IR 的状态 / 动作 / 不变量」，
//! 不检查 TLC 是否验证通过；外部工具不可用时结论由 Verifier 层给出
//! `UNKNOWN`，不得映射为通过。
//!
//! 约束（ABE-ENG-001 §5）：本 crate **不**直接调用外部形式化工具。

use abe_contract::RuntimeContract;
use abe_diagnostics::{Diagnostic, DiagnosticBuilder, DiagnosticCategory, DiagnosticCode};
use abe_domain::Message;
use abe_evidence::{
    EvidenceEnvelope, EvidenceType, ProducerKind, TrustLevel, TrustPolicy, VerificationStatus,
};
use abe_ir::{BehaviorTransition, CanonicalIrPackage, TransitionTrigger};
use abe_model::ModelAst;
use serde::{Deserialize, Serialize};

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
///
/// 视图字段为 `None` 表示该视图未被投影；对应规则**不产生诊断**
/// （而不是默认通过 —— 缺视图时该规则的结论是「未评估」）。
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
    /// Petri 网视图（CV-005）。
    pub petri: Option<&'a PetriView>,
    /// DMN / Policy 决策视图（CV-006）。
    pub decision: Option<&'a DecisionView>,
    /// TLA+ 投影视图（CV-007）。
    pub tla: Option<&'a TlaView>,
    /// UPPAAL 时间自动机视图（CV-008）。
    pub uppaal: Option<&'a UppaalView>,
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
            petri: None,
            decision: None,
            tla: None,
            uppaal: None,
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
// 派生视图投影（L3 局部镜像）
// ------------------------------------------------------------------
//
// `abe-validator` 位于 L3，按 `docs/architecture/dependency-direction.md`
// **不得**依赖 L4 的投影 crate（`abe-analysis-petri` / `abe-formal-tla` 等）。
// 因此这里定义这些投影产物的最小结构化镜像，由上层在完成投影后填充 ——
// 与 [`EventRef`] 采用同一策略。镜像只承载「映射与覆盖」信息，
// 不承载任何「形式化性质已验证」的结论。

/// Petri 网位置（`abe-analysis-petri` 的 `PetriPlace` 镜像）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PetriPlaceView {
    /// 位置标识。
    pub place_id: String,
    /// 位置名称。
    pub name: String,
    /// 初始标记数量。
    pub initial_tokens: usize,
    /// 映射回 IR 的元素引用，例如 `state:WAITING_TOOL`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir_element_ref: Option<String>,
}

/// Petri 网迁移（`abe-analysis-petri` 的 `PetriTransition` 镜像）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PetriTransitionView {
    /// 迁移标识。
    pub transition_id: String,
    /// 迁移名称。
    pub name: String,
    /// 消耗弧（输入位置）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub consumes: Vec<String>,
    /// 产生弧（输出位置）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub produces: Vec<String>,
    /// 映射回 IR 的元素引用，例如 `transition:TR-004`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir_element_ref: Option<String>,
}

/// Petri 网视图。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PetriView {
    /// 位置。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<PetriPlaceView>,
    /// 迁移。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<PetriTransitionView>,
}

/// DMN / Policy 决策规则（决策表中的一行）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionRuleView {
    /// 规则标识。
    pub rule_id: String,
    /// 决策结果：`allow` 或 `deny`。
    pub outcome: String,
    /// 该规则作用的行为动作（IR `action_id`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_ref: Option<String>,
    /// 规则声明的 capability；授权判定必须与 IR 的 capability 需求一致。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability: Option<String>,
    /// 规则显式承认的 IR 约束。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraint_refs: Vec<String>,
}

/// DMN / Policy 决策视图。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionView {
    /// 决策标识。
    pub decision_id: String,
    /// 决策规则。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<DecisionRuleView>,
}

/// TLA+ 投影视图。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TlaView {
    /// 投影标识。
    pub projection_id: String,
    /// TLA+ 模块内容。
    pub module: String,
}

/// UPPAAL 时间自动机视图中的一个时钟。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimedClockView {
    /// 时钟标识。
    pub clock_id: String,
    /// 映射回 IR 的元素引用，例如 `action:dispatch_read_tool`。
    pub ir_element_ref: String,
    /// 时间上界（毫秒）。
    pub bound_ms: u64,
    /// 时钟假设（单调性、粒度、无漂移等）；**不得为空**。
    pub assumption: String,
}

/// UPPAAL 时间自动机视图。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UppaalView {
    /// 模型标识。
    pub model_id: String,
    /// 时钟与时间约束。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clocks: Vec<TimedClockView>,
}

/// 构造指定编号的跨模型诊断构造器。
fn cross_model(rule_number: u16, message: impl Into<String>) -> DiagnosticBuilder {
    Diagnostic::error(
        DiagnosticCode::new(DiagnosticCategory::CrossModel, rule_number),
        message,
    )
}

/// 判断 `kind:id` 形式的元素引用是否存在于 IR 中。
///
/// 只判定前缀合法性与标识存在性；种类与标识错配属于引用完整性
/// （ABE-SEM-001）的职责范围。
fn ir_element_exists(ir: &CanonicalIrPackage, raw: &str) -> bool {
    let Some((prefix, id)) = raw.split_once(':') else {
        return false;
    };
    let known_prefix = matches!(
        prefix,
        "agent"
            | "requirement"
            | "actor"
            | "goal"
            | "task"
            | "action"
            | "state"
            | "transition"
            | "interaction"
            | "workflow"
            | "constraint"
            | "evidence"
            | "resource"
            | "message"
    );
    known_prefix && ir.known_element_ids().iter().any(|known| known == id)
}

/// 解析 TLA+ 模块中形如 `Name == {"a", "b"}` 的字符串集合。
fn tla_set_members(module: &str, name: &str) -> Vec<String> {
    let marker = format!("{name} ==");
    let Some(start) = module.find(&marker) else {
        return Vec::new();
    };
    let rest = &module[start + marker.len()..];
    let Some(open) = rest.find('{') else {
        return Vec::new();
    };
    let rest = &rest[open + 1..];
    let Some(close) = rest.find('}') else {
        return Vec::new();
    };
    rest[..close]
        .split('"')
        .skip(1)
        .step_by(2)
        .map(|token| token.to_string())
        .collect()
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

// ------------------------------------------------------------------
// CV-001 / CV-005 / CV-006 / CV-007 / CV-008 / CV-010 的内建规则
// ------------------------------------------------------------------

/// IR 扩展键：显式声明未映射的 BPMN 活动。
///
/// 值必须是字符串数组，元素可以是 BPMN 节点标识或节点名称。
/// 该扩展只承载「声明」，不改变 Canonical IR 的语义（ABE-ADR-001）。
pub const UNMAPPED_BPMN_ACTIVITIES_EXTENSION: &str = "abe:unmappedBpmnActivities";

/// CV-001 —— HTN ↔ BPMN 任务分解覆盖。
///
/// 断言：
/// 1. BPMN 活动的 `abe:irElementRef` 必须解析到 Canonical IR；
/// 2. 映射到 Action / Transition / Workflow 的活动必须被任务分解覆盖：
///    存在 `link_type = decomposes_to`、源元素为 `task:*` 的追溯链接指向它；
/// 3. 未映射（无 `irElementRef`）的活动必须在 IR 扩展
///    [`UNMAPPED_BPMN_ACTIVITIES_EXTENSION`] 中显式声明，不得隐式忽略。
pub struct Cv001Rule;

impl CrossModelRule for Cv001Rule {
    fn rule_id(&self) -> &'static str {
        "CV-001"
    }

    fn description(&self) -> &'static str {
        "HTN task decomposition must cover every BPMN activity, and unmapped activities must be declared explicitly"
    }

    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic> {
        let bpmn = match input.bpmn {
            Some(bpmn) => bpmn,
            None => return Vec::new(),
        };

        let covered = decomposition_covered_elements(input.ir);
        let declared = declared_unmapped_activities(input.ir);
        let mut out = Vec::new();

        for activity in &bpmn.messages {
            let node_ref = format!("bpmn:{}", activity.node.node_id);
            match &activity.node.ir_element_ref {
                Some(reference) => {
                    let raw = reference.as_str();
                    let normalized = match normalize_element_ref(input.ir, raw) {
                        Some(normalized) => normalized,
                        None => {
                            out.push(
                                cross_model(
                                    1,
                                    format!(
                                        "the BPMN activity `{}` maps to `{raw}`, which does not exist in the Canonical IR",
                                        activity.node.name
                                    ),
                                )
                                .element_ref(node_ref)
                                .element_ref(raw.to_string())
                                .remediation(
                                    "correct the abe:irElementRef extension or add the element to the Canonical IR",
                                )
                                .build(),
                            );
                            continue;
                        }
                    };
                    if !decomposition_covers(&covered, &normalized) {
                        out.push(
                            cross_model(
                                1,
                                format!(
                                    "the BPMN activity `{}` is mapped to `{normalized}` but no HTN task decomposition covers it",
                                    activity.node.name
                                ),
                            )
                            .element_ref(node_ref)
                            .element_ref(normalized)
                            .remediation(
                                "declare a `decomposes_to` trace link from the owning task, or mark the activity as unmapped",
                            )
                            .build(),
                        );
                    }
                }
                None => {
                    let node_id = activity.node.node_id.as_str();
                    if !declared
                        .iter()
                        .any(|entry| entry == node_id || entry == &activity.node.name)
                    {
                        out.push(
                            cross_model(
                                1,
                                format!(
                                    "the BPMN activity `{}` is neither mapped to the IR nor declared unmapped",
                                    activity.node.name
                                ),
                            )
                            .element_ref(node_ref)
                            .remediation(format!(
                                "map it through abe:irElementRef, or list it in the IR extension `{UNMAPPED_BPMN_ACTIVITIES_EXTENSION}`"
                            ))
                            .build(),
                        );
                    }
                }
            }
        }

        out
    }
}

/// 把 BPMN 活动的映射引用规范化为 `kind:id` 形式。
///
/// BPMN backend 的 `abe:irElementRef` 只写裸标识（`id` 属性），
/// 因此裸标识按 IR 中的 Action / Task 解析；带前缀的引用按原样校验。
fn normalize_element_ref(ir: &CanonicalIrPackage, raw: &str) -> Option<String> {
    if raw.contains(':') {
        return ir_element_exists(ir, raw).then(|| raw.to_string());
    }
    if ir.action(raw).is_some() {
        return Some(format!("action:{raw}"));
    }
    if ir.tasks.iter().any(|task| task.task_id.as_str() == raw) {
        return Some(format!("task:{raw}"));
    }
    None
}

/// 全部被任务分解覆盖的元素引用（`decomposes_to` 追溯链接的目标）。
fn decomposition_covered_elements(ir: &CanonicalIrPackage) -> Vec<String> {
    let mut covered = Vec::new();
    for link in &ir.trace_links {
        if link.link_type != "decomposes_to" {
            continue;
        }
        if link.source.kind() != Some(abe_ir::ElementRefKind::Task) {
            continue;
        }
        if !ir
            .tasks
            .iter()
            .any(|task| task.task_id.as_str() == link.source.id())
        {
            continue;
        }
        covered.push(link.target.as_str().to_string());
    }
    covered.sort();
    covered.dedup();
    covered
}

/// 活动是否被任务分解覆盖（任务自身即覆盖自身）。
fn decomposition_covers(covered: &[String], element_ref: &str) -> bool {
    if element_ref.starts_with("task:") {
        return true;
    }
    covered.iter().any(|entry| entry == element_ref)
}

/// 读取 IR 扩展中显式声明的未映射活动。
fn declared_unmapped_activities(ir: &CanonicalIrPackage) -> Vec<String> {
    ir.extensions
        .get(UNMAPPED_BPMN_ACTIVITIES_EXTENSION)
        .and_then(|value| value.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// CV-005 —— SDL ↔ Petri Net 并发、同步与资源一致性。
///
/// 断言：
/// 1. **并发状态**：每个 IR 状态必须有对应位置（`ir_element_ref = state:<id>`）；
/// 2. **同步条件**：迁移的每条弧必须指向存在的位所；迁移若声明
///    `ir_element_ref = transition:<id>`，则必须消耗该 IR 转换源状态的位置、
///    产出其目标状态的位置；声明了多个输入位置的同步迁移必须携带 IR 映射；
/// 3. **资源约束**：非只读资源必须有容量为 1 的互斥位置，否则并发写入冲突。
pub struct Cv005Rule;

impl CrossModelRule for Cv005Rule {
    fn rule_id(&self) -> &'static str {
        "CV-005"
    }

    fn description(&self) -> &'static str {
        "concurrent states, synchronisation conditions and resource constraints must agree between the SDL view and the Petri net"
    }

    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic> {
        let net = match input.petri {
            Some(net) => net,
            None => return Vec::new(),
        };

        let mut out = Vec::new();

        // 1. 并发状态覆盖
        for state in &input.ir.states {
            let expected = format!("state:{}", state.state_id);
            if !net
                .places
                .iter()
                .any(|place| place.ir_element_ref.as_deref() == Some(expected.as_str()))
            {
                out.push(
                    cross_model(
                        5,
                        format!(
                            "the Petri net has no place for the concurrent state `{}`",
                            state.state_id
                        ),
                    )
                    .element_ref(expected)
                    .remediation("regenerate the Petri projection from the validated IR")
                    .build(),
                );
                continue;
            }

            // 初始标记必须与状态种类一致：只有初始状态可以持有初始令牌
            let place = match net
                .places
                .iter()
                .find(|place| place.ir_element_ref.as_deref() == Some(expected.as_str()))
            {
                Some(place) => place,
                None => continue,
            };
            let should_hold_token = matches!(state.kind, abe_domain::StateKind::Initial);
            if should_hold_token && place.initial_tokens == 0 {
                out.push(
                    cross_model(
                        5,
                        format!(
                            "the place `{}` of the initial state `{}` carries no initial token",
                            place.place_id, state.state_id
                        ),
                    )
                    .element_ref(expected)
                    .element_ref(format!("place:{}", place.place_id))
                    .remediation("mark the initial state's place with one token")
                    .build(),
                );
            } else if !should_hold_token && place.initial_tokens > 0 {
                out.push(
                    cross_model(
                        5,
                        format!(
                            "the place `{}` of the non-initial state `{}` carries {} initial tokens, which injects unsynchronised concurrency",
                            place.place_id, state.state_id, place.initial_tokens
                        ),
                    )
                    .element_ref(expected)
                    .element_ref(format!("place:{}", place.place_id))
                    .remediation("remove the spurious initial marking")
                    .build(),
                );
            }
        }

        // 2. 同步条件与弧完整性
        for transition in &net.transitions {
            let transition_ref = format!("transition:{}", transition.transition_id);
            for place_id in transition.consumes.iter().chain(transition.produces.iter()) {
                if !net.places.iter().any(|place| &place.place_id == place_id) {
                    out.push(
                        cross_model(
                            5,
                            format!(
                                "the Petri transition `{}` references the unknown place `{place_id}`",
                                transition.transition_id
                            ),
                        )
                        .element_ref(transition_ref.clone())
                        .element_ref(format!("place:{place_id}"))
                        .remediation("drop the dangling arc or regenerate the projection")
                        .build(),
                    );
                }
            }

            match &transition.ir_element_ref {
                Some(raw) => {
                    let ir_transition = input
                        .ir
                        .transitions
                        .iter()
                        .find(|candidate| raw == &format!("transition:{}", candidate.transition_id));
                    match ir_transition {
                        None => out.push(
                            cross_model(
                                5,
                                format!(
                                    "the Petri transition `{}` maps to `{raw}`, which is not a Canonical IR transition",
                                    transition.transition_id
                                ),
                            )
                            .element_ref(transition_ref.clone())
                            .element_ref(raw.clone())
                            .remediation("map the transition back to the IR transition it projects")
                            .build(),
                        ),
                        Some(ir_transition) => {
                            let source_place = place_id_for_element(
                                net,
                                &format!("state:{}", ir_transition.source_state),
                            );
                            let target_place = place_id_for_element(
                                net,
                                &format!("state:{}", ir_transition.target_state),
                            );
                            let consumes_source = source_place
                                .as_deref()
                                .is_some_and(|place| transition.consumes.iter().any(|c| c == place));
                            let produces_target = target_place
                                .as_deref()
                                .is_some_and(|place| transition.produces.iter().any(|p| p == place));
                            if !consumes_source || !produces_target {
                                out.push(
                                    cross_model(
                                        5,
                                        format!(
                                            "the Petri transition `{}` does not consume the place of `{}` or produce the place of `{}`",
                                            transition.transition_id,
                                            ir_transition.source_state,
                                            ir_transition.target_state
                                        ),
                                    )
                                    .element_ref(transition_ref.clone())
                                    .element_ref(format!("state:{}", ir_transition.source_state))
                                    .element_ref(format!("state:{}", ir_transition.target_state))
                                    .remediation(
                                        "align the arcs with the IR transition source and target states",
                                    )
                                    .build(),
                                );
                            }
                        }
                    }
                }
                None if transition.consumes.len() > 1 => out.push(
                    cross_model(
                        5,
                        format!(
                            "the synchronising Petri transition `{}` has no IR mapping, so its join condition is undefined",
                            transition.transition_id
                        ),
                    )
                    .element_ref(transition_ref)
                    .remediation("map the synchronising transition or declare its condition in the IR")
                    .build(),
                ),
                None => {}
            }
        }

        // 3. 资源约束：非只读资源必须有容量为 1 的互斥位置
        for resource in input.ir.resources.iter().filter(|r| !r.read_only) {
            let expected = format!("resource:{}", resource.resource_id);
            match net
                .places
                .iter()
                .find(|place| place.ir_element_ref.as_deref() == Some(expected.as_str()))
            {
                None => out.push(
                    cross_model(
                        5,
                        format!(
                            "the mutable resource `{}` has no mutual-exclusion place in the Petri net",
                            resource.resource_id
                        ),
                    )
                    .element_ref(expected)
                    .remediation("add a capacity-one place for the mutable resource")
                    .build(),
                ),
                Some(place) if place.initial_tokens > 1 => out.push(
                    cross_model(
                        5,
                        format!(
                            "the place `{}` of the mutable resource `{}` allows {} concurrent holders",
                            place.place_id, resource.resource_id, place.initial_tokens
                        ),
                    )
                    .element_ref(expected)
                    .element_ref(format!("place:{}", place.place_id))
                    .remediation("reduce the initial marking to a single token")
                    .build(),
                ),
                Some(_) => {}
            }
        }

        out
    }
}

/// 查找映射到指定 IR 元素引用的位置标识。
fn place_id_for_element(net: &PetriView, element_ref: &str) -> Option<String> {
    net.places
        .iter()
        .find(|place| place.ir_element_ref.as_deref() == Some(element_ref))
        .map(|place| place.place_id.clone())
}

/// CV-006 —— IR ↔ DMN / Policy 决策一致性。
///
/// 断言：
/// 1. 决策规则引用的动作必须存在于 IR，结果必须是 `allow` / `deny`；
/// 2. 允许（`allow`）某个动作时，规则必须声明该动作的全部 capability 需求，
///    否则授权范围被静默扩大；
/// 3. 允许某个动作时，规则必须显式承认约束该动作的 `prohibition`
///    （决策结果不得违反行为约束）。
pub struct Cv006Rule;

impl CrossModelRule for Cv006Rule {
    fn rule_id(&self) -> &'static str {
        "CV-006"
    }

    fn description(&self) -> &'static str {
        "decision results must not violate behaviour constraints or authorisation requirements"
    }

    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic> {
        let decision = match input.decision {
            Some(decision) => decision,
            None => return Vec::new(),
        };

        let mut out = Vec::new();

        for rule in &decision.rules {
            let decision_ref = format!("decision:{}", rule.rule_id);
            if !matches!(rule.outcome.as_str(), "allow" | "deny") {
                out.push(
                    cross_model(
                        6,
                        format!(
                            "the decision rule `{}` has the unrecognised outcome `{}`",
                            rule.rule_id, rule.outcome
                        ),
                    )
                    .element_ref(decision_ref.clone())
                    .remediation("use one of the outcomes `allow` / `deny`")
                    .build(),
                );
                continue;
            }

            let action_id = match &rule.action_ref {
                Some(action_id) => action_id,
                None => continue,
            };
            let action = match input.ir.action(action_id) {
                Some(action) => action,
                None => {
                    out.push(
                        cross_model(
                            6,
                            format!(
                                "the decision rule `{}` refers to the action `{action_id}`, which the IR does not define",
                                rule.rule_id
                            ),
                        )
                        .element_ref(decision_ref)
                        .element_ref(format!("action:{action_id}"))
                        .remediation("correct the decision table or add the action to the IR")
                        .build(),
                    );
                    continue;
                }
            };

            if rule.outcome != "allow" {
                continue;
            }

            for required in &action.capability_requirements {
                if rule.capability.as_deref() != Some(required.as_str()) {
                    out.push(
                        cross_model(
                            6,
                            format!(
                                "the decision rule `{}` allows `{action_id}` without the required capability `{required}`",
                                rule.rule_id
                            ),
                        )
                        .element_ref(format!("action:{action_id}"))
                        .element_ref(decision_ref.clone())
                        .remediation("declare the capability in the decision rule")
                        .build(),
                    );
                }
            }

            for constraint in input.ir.constraints.iter().filter(|constraint| {
                constraint.constraint_type == "prohibition"
                    && expression_mentions(&constraint.expression, action_id)
            }) {
                if !rule
                    .constraint_refs
                    .iter()
                    .any(|reference| reference == constraint.constraint_id.as_str())
                {
                    out.push(
                        cross_model(
                            6,
                            format!(
                                "the decision rule `{}` allows `{action_id}` but does not acknowledge the prohibition `{}`",
                                rule.rule_id, constraint.constraint_id
                            ),
                        )
                        .element_ref(format!("constraint:{}", constraint.constraint_id))
                        .element_ref(format!("action:{action_id}"))
                        .element_ref(decision_ref.clone())
                        .remediation(
                            "reference the prohibition in the decision rule, or revisit the decision",
                        )
                        .build(),
                    );
                }
            }
        }

        out
    }
}

/// 受控表达式文本是否提及指定标识（按标识边界匹配）。
fn expression_mentions(expression: &str, identifier: &str) -> bool {
    expression
        .split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '-'))
        .any(|token| token == identifier)
}

/// CV-007 —— IR ↔ TLA+ 可追溯映射。
///
/// 断言：
/// 1. 模块必须记录来源 IR 摘要，且与当前 IR 一致（视图与判据同步）；
/// 2. 模块必须保留 `Init` / `Next` 骨架；
/// 3. 每个 IR 状态必须出现在 `States` 集合中，每个 IR 转换必须出现在
///    `Actions` 集合中，每条转换不变量必须能在模块中追溯。
///
/// 本规则**不**判定 TLC 验证结论；工具不可用时以 `UNKNOWN` 表现，
/// 不得由本规则映射为通过。
pub struct Cv007Rule;

impl CrossModelRule for Cv007Rule {
    fn rule_id(&self) -> &'static str {
        "CV-007"
    }

    fn description(&self) -> &'static str {
        "state variables, actions and invariants must be traceable between the IR and the TLA+ module"
    }

    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic> {
        let view = match input.tla {
            Some(view) => view,
            None => return Vec::new(),
        };

        let module = view.module.as_str();
        let package_ref = format!("package:{}", input.ir.package_id);
        let mut out = Vec::new();

        if !module.contains(input.ir.digest().as_str()) {
            out.push(
                cross_model(
                    7,
                    format!(
                        "the TLA+ module `{}` does not record the source IR digest, so it cannot be traced to the Canonical IR",
                        view.projection_id
                    ),
                )
                .element_ref(package_ref.clone())
                .remediation("regenerate the TLA+ projection from the current IR")
                .build(),
            );
        }

        if !module.contains("Init ==") || !module.contains("Next ==") {
            out.push(
                cross_model(
                    7,
                    format!(
                        "the TLA+ module `{}` is missing the Init / Next skeleton",
                        view.projection_id
                    ),
                )
                .element_ref(package_ref.clone())
                .remediation("regenerate the TLA+ projection")
                .build(),
            );
        }

        let states = tla_set_members(module, "States");
        for state in &input.ir.states {
            if !states
                .iter()
                .any(|member| member == state.state_id.as_str())
            {
                out.push(
                    cross_model(
                        7,
                        format!(
                            "the TLA+ module does not map the IR state `{}` to a state value",
                            state.state_id
                        ),
                    )
                    .element_ref(format!("state:{}", state.state_id))
                    .remediation("regenerate the TLA+ projection from the current IR")
                    .build(),
                );
            }
        }

        let actions = tla_set_members(module, "Actions");
        for transition in &input.ir.transitions {
            if !actions
                .iter()
                .any(|member| member == transition.transition_id.as_str())
            {
                out.push(
                    cross_model(
                        7,
                        format!(
                            "the TLA+ module does not map the IR transition `{}` to an action",
                            transition.transition_id
                        ),
                    )
                    .element_ref(format!("transition:{}", transition.transition_id))
                    .remediation("regenerate the TLA+ projection from the current IR")
                    .build(),
                );
            }
            for invariant in &transition.invariants {
                if !module.contains(invariant.as_str()) {
                    out.push(
                        cross_model(
                            7,
                            format!(
                                "the invariant `{invariant}` of the transition `{}` is not traceable in the TLA+ module",
                                transition.transition_id
                            ),
                        )
                        .element_ref(format!("transition:{}", transition.transition_id))
                        .remediation("project the invariant into the TLA+ module")
                        .build(),
                    );
                }
            }
        }

        out
    }
}

/// CV-008 —— IR ↔ UPPAAL 时间约束映射。
///
/// 断言：
/// 1. 每个声明了超时策略的动作必须有映射到该动作的时钟，且上界一致；
/// 2. 每个时间触发（`TransitionTrigger::Timeout`）的转换必须有映射到该转换的时钟；
/// 3. 时钟假设必须显式声明（解释时钟粒度、单调性与漂移）；
/// 4. 时钟引用的 IR 元素必须存在，同一元素不得重复映射。
pub struct Cv008Rule;

impl CrossModelRule for Cv008Rule {
    fn rule_id(&self) -> &'static str {
        "CV-008"
    }

    fn description(&self) -> &'static str {
        "timing constraints must be mapped completely and clock assumptions must be explicit"
    }

    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic> {
        let view = match input.uppaal {
            Some(view) => view,
            None => return Vec::new(),
        };

        let mut out = Vec::new();

        for clock in &view.clocks {
            let element_ref = clock.ir_element_ref.as_str();
            if !ir_element_exists(input.ir, element_ref) {
                out.push(
                    cross_model(
                        8,
                        format!(
                            "the clock `{}` refers to `{element_ref}`, which does not exist in the Canonical IR",
                            clock.clock_id
                        ),
                    )
                    .element_ref(element_ref.to_string())
                    .element_ref(format!("clock:{}", clock.clock_id))
                    .remediation("correct the clock mapping or regenerate the model")
                    .build(),
                );
            }
            if clock.assumption.trim().is_empty() {
                out.push(
                    cross_model(
                        8,
                        format!(
                            "the clock `{}` declares no clock assumption, so its semantics are undefined",
                            clock.clock_id
                        ),
                    )
                    .element_ref(element_ref.to_string())
                    .element_ref(format!("clock:{}", clock.clock_id))
                    .remediation(
                        "declare the clock granularity, monotonicity and drift assumption",
                    )
                    .build(),
                );
            }
            let duplicates = view
                .clocks
                .iter()
                .filter(|other| other.ir_element_ref == clock.ir_element_ref)
                .count();
            if duplicates > 1 {
                out.push(
                    cross_model(
                        8,
                        format!(
                            "the element `{element_ref}` is mapped to {duplicates} clocks, so its timing constraint is ambiguous"
                        ),
                    )
                    .element_ref(element_ref.to_string())
                    .element_ref(format!("clock:{}", clock.clock_id))
                    .remediation("keep exactly one clock binding per timed element")
                    .build(),
                );
            }
        }

        for action in &input.ir.actions {
            let Some(policy) = &action.timeout_policy else {
                continue;
            };
            let element_ref = format!("action:{}", action.action_id);
            match view
                .clocks
                .iter()
                .find(|clock| clock.ir_element_ref == element_ref)
            {
                None => out.push(
                    cross_model(
                        8,
                        format!(
                            "the timeout of the action `{}` has no clock in the UPPAAL model",
                            action.action_id
                        ),
                    )
                    .element_ref(element_ref)
                    .remediation("map the timeout to a clock with the same bound")
                    .build(),
                ),
                Some(clock) if clock.bound_ms != policy.timeout_ms => out.push(
                    cross_model(
                        8,
                        format!(
                            "the clock `{}` bounds `{}` at {} ms but the IR timeout is {} ms",
                            clock.clock_id, action.action_id, clock.bound_ms, policy.timeout_ms
                        ),
                    )
                    .element_ref(element_ref)
                    .element_ref(format!("clock:{}", clock.clock_id))
                    .remediation("align the clock bound with the IR timeout policy")
                    .build(),
                ),
                Some(_) => {}
            }
        }

        for transition in &input.ir.transitions {
            if transition.trigger != TransitionTrigger::Timeout {
                continue;
            }
            let element_ref = format!("transition:{}", transition.transition_id);
            if !view
                .clocks
                .iter()
                .any(|clock| clock.ir_element_ref == element_ref)
            {
                out.push(
                    cross_model(
                        8,
                        format!(
                            "the time-triggered transition `{}` has no clock in the UPPAAL model",
                            transition.transition_id
                        ),
                    )
                    .element_ref(element_ref)
                    .remediation("map the time-triggered transition to an explicit clock")
                    .build(),
                );
            }
        }

        out
    }
}

/// CV-010 —— Runtime ↔ Evidence 事件关联与证据质量。
///
/// 断言：
/// 1. 每个 `required_for_completion` 的证据要求都必须有**可接受**的证据封装：
///    类型匹配、来源可追溯、完整性满足、信任级别不低于要求、验证状态为
///    `Verified`，且与运行事件关联完整；
/// 2. 运行事件引用的 IR 元素必须存在（悬空关联即断链）。
///
/// 缺失证据 **不会**产生「通过」：必需证据不满足必然产生 error 级诊断。
pub struct Cv010Rule;

impl CrossModelRule for Cv010Rule {
    fn rule_id(&self) -> &'static str {
        "CV-010"
    }

    fn description(&self) -> &'static str {
        "runtime events and evidence must be correlated, and evidence must satisfy provenance, integrity and trust requirements"
    }

    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic> {
        let mut out = Vec::new();

        for event in input.events {
            for element_ref in event.behavior_element_refs {
                if !ir_element_exists(input.ir, element_ref) {
                    out.push(
                        cross_model(
                            10,
                            format!(
                                "the runtime event `{}` references `{element_ref}`, which does not exist in the Canonical IR",
                                event.event_id
                            ),
                        )
                        .element_ref(format!("event:{}", event.event_id))
                        .element_ref(element_ref.clone())
                        .remediation("correct the event correlation or drop the stale reference")
                        .build(),
                    );
                }
            }
        }

        for requirement in input
            .ir
            .evidence_requirements
            .iter()
            .filter(|requirement| requirement.required_for_completion)
        {
            let requirement_ref = format!("evidence:{}", requirement.evidence_requirement_id);
            let evidence_type = match EvidenceType::parse(&requirement.evidence_type) {
                Some(evidence_type) => evidence_type,
                None => {
                    out.push(
                        cross_model(
                            10,
                            format!(
                                "the evidence requirement `{}` declares the unknown evidence type `{}`",
                                requirement.evidence_requirement_id, requirement.evidence_type
                            ),
                        )
                        .element_ref(requirement_ref)
                        .remediation("declare a supported evidence type in the IR")
                        .build(),
                    );
                    continue;
                }
            };
            let required_trust = match TrustLevel::parse(&requirement.trust_level) {
                Some(level) => level,
                None => {
                    out.push(
                        cross_model(
                            10,
                            format!(
                                "the evidence requirement `{}` declares the unknown trust level `{}`",
                                requirement.evidence_requirement_id, requirement.trust_level
                            ),
                        )
                        .element_ref(requirement_ref)
                        .remediation("declare a supported trust level in the IR")
                        .build(),
                    );
                    continue;
                }
            };
            if !matches!(requirement.integrity_requirement.as_str(), "" | "sha256") {
                out.push(
                    cross_model(
                        10,
                        format!(
                            "the evidence requirement `{}` declares the unsupported integrity requirement `{}`",
                            requirement.evidence_requirement_id, requirement.integrity_requirement
                        ),
                    )
                    .element_ref(requirement_ref)
                    .remediation("declare a supported integrity requirement (sha256)")
                    .build(),
                );
                continue;
            }

            let mut rejection: Option<&'static str> = None;
            let mut satisfied = false;
            for envelope in input
                .evidence
                .iter()
                .filter(|envelope| envelope.evidence_type == evidence_type)
            {
                match evidence_rejection(
                    envelope,
                    required_trust,
                    &requirement.integrity_requirement,
                    input.events,
                ) {
                    None => {
                        satisfied = true;
                        break;
                    }
                    Some(reason) => rejection = rejection.or(Some(reason)),
                }
            }

            if !satisfied {
                let message = match rejection {
                    Some(reason) => format!(
                        "the required evidence `{}` has no acceptable envelope: {reason}",
                        requirement.evidence_requirement_id
                    ),
                    None => format!(
                        "the required evidence `{}` of type `{}` is missing",
                        requirement.evidence_requirement_id, requirement.evidence_type
                    ),
                };
                out.push(
                    cross_model(10, message)
                        .element_ref(requirement_ref)
                        .remediation(
                            "collect the missing evidence from a trusted source and correlate it with the execution",
                        )
                        .build(),
                );
            }
        }

        out
    }
}

/// 证据封装不可接受的原因；`None` 表示满足要求。
fn evidence_rejection(
    envelope: &EvidenceEnvelope,
    required_trust: TrustLevel,
    integrity_requirement: &str,
    events: &[EventRef<'_>],
) -> Option<&'static str> {
    if envelope.correlation_id.trim().is_empty()
        || !events.iter().any(|event| {
            event.event_id == envelope.correlation_id
                || event
                    .behavior_element_refs
                    .iter()
                    .any(|reference| envelope.behavior_element_refs.contains(reference))
        })
    {
        return Some("the envelope is not correlated with any runtime event");
    }
    if envelope.source_ref.trim().is_empty() {
        return Some("the envelope has no provenance reference");
    }
    if !producer_is_acceptable(envelope.evidence_type, envelope.producer_kind) {
        return Some("the producer kind is not acceptable for this evidence type");
    }
    if envelope.payload_ref.trim().is_empty() {
        return Some("the envelope has no payload reference");
    }
    if !integrity_satisfied(integrity_requirement, envelope.integrity_digest.as_str()) {
        return Some("the integrity digest does not satisfy the declared requirement");
    }
    if envelope.verification_status != VerificationStatus::Verified {
        return Some("the envelope is not verified");
    }
    // 信任等级由策略判定，不得由封装自行声明（ABE-ENG-001 §11）
    let effective_trust = TrustPolicy::evaluate(
        envelope.producer_kind,
        envelope.evidence_type,
        envelope.verification_status,
    );
    if envelope.trust_level > effective_trust {
        return Some("the declared trust level exceeds what the trust policy grants");
    }
    if effective_trust < required_trust {
        return Some("the trust level is below the declared requirement");
    }
    None
}

/// 生产者类别是否与证据类型相容（Agent 自述只能充当自述类证据）。
fn producer_is_acceptable(evidence_type: EvidenceType, producer: ProducerKind) -> bool {
    match evidence_type {
        EvidenceType::AgentSelfReport => true,
        EvidenceType::RuntimeObservation => matches!(
            producer,
            ProducerKind::Runtime
                | ProducerKind::ExternalSystem
                | ProducerKind::Human
                | ProducerKind::TestHarness
        ),
        EvidenceType::ToolResult => matches!(
            producer,
            ProducerKind::Tool | ProducerKind::ExternalSystem | ProducerKind::TestHarness
        ),
        EvidenceType::ExternalConfirmation => matches!(
            producer,
            ProducerKind::ExternalSystem | ProducerKind::Human | ProducerKind::TestHarness
        ),
        EvidenceType::HumanApproval => matches!(producer, ProducerKind::Human),
        EvidenceType::TestResult => matches!(producer, ProducerKind::TestHarness),
    }
}

/// 完整性摘要是否满足要求的完整性策略。
fn integrity_satisfied(integrity_requirement: &str, digest: &str) -> bool {
    match integrity_requirement {
        "sha256" => digest.len() == 64 && digest.chars().all(|ch| ch.is_ascii_hexdigit()),
        _ => !digest.trim().is_empty(),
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
            petri: None,
            decision: None,
            tla: None,
            uppaal: None,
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
