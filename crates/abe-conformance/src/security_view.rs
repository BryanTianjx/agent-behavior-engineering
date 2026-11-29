//! Security 视图：授权决策与执行事件的关联，以及安全违规分析
//! （ABE-VIS-001 §3.4、§9 Phase 4）。
//!
//! 核心要求（ABE-VIS-001 §3.4「强制要求」）：**每次授权决策必须与实际执行事件关联**，
//! 静态权限配置图**不是**授权证据。因此本视图的每条决策都带
//! `decision_event_id`：允许的决策由实际派发的工具调用事件作证，
//! 拒绝的决策由拒绝事件本身作证（拒绝后没有任何执行，故 `executed_event_id` 为空）。
//!
//! 责任边界（ABE-ENG-001 §2、§11）：Runtime Contract 只声明**需要什么** capability；
//! 签发、校验、撤销由 S4 Security & Governance 负责。本视图不得被读作
//! 「ABE 授予了权限」—— 这一点写进 [`AuthorizationBasis::declaration_note`]。
//!
//! 拒绝**不等于**违规：拒绝是强制执行生效的可观测事实。只有真正执行的越权转换 /
//! 派发，以及证据伪造，才进 [`SecurityView::violations`]。

use serde::{Deserialize, Serialize};

use abe_contract::RuntimeContract;

use crate::events::RuntimeEventKind;
use crate::report::{Violation, ViolationKind};
use crate::trace::{ExecutionTimeline, TimelineEntry};

/// Security 视图规则集版本。
pub const SECURITY_VIEW_RULE_SET_VERSION: &str = "0.1.0";

/// 契约声明边界（写入每条决策的 `basis.declaration_note`）。
const DECLARATION_NOTE: &str = "the runtime contract declares which capabilities and states are \
required; ABE does not issue, grant, verify or revoke capabilities (ABE-VIS-001 §3.4)";

/// 授权结论。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthorizationVerdict {
    /// 允许（随后发生了执行事件）。
    Allowed,
    /// 拒绝（未发生执行）。
    Denied,
}

impl AuthorizationVerdict {
    /// 机器可读名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            AuthorizationVerdict::Allowed => "allowed",
            AuthorizationVerdict::Denied => "denied",
        }
    }
}

/// 决策的静态依据。
///
/// 这是**声明**而不是证据：它说明契约要求什么，不证明授权发生过。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizationBasis {
    /// 契约声明的必需 capability（`capability_requirements`）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required_capabilities: Vec<String>,
    /// 契约允许该动作的状态集合（`action_constraints.allowed_in_states`）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_in_states: Vec<String>,
    /// 契约是否对状态做了限制（`false` 表示任意契约状态皆可）。
    pub state_restricted: bool,
    /// 声明边界说明（恒为同一句话，防止视图被读作「ABE 授予了权限」）。
    pub declaration_note: String,
}

/// 一条授权决策。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizationDecision {
    /// 决策主体：`action:<id>` 或 `transition:<source>-><target>`。
    pub subject_ref: String,
    /// 动作标识（状态转换拒绝时为空）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_id: Option<String>,
    /// 结论。
    pub verdict: AuthorizationVerdict,
    /// 作证该决策的执行事件（允许：工具调用事件；拒绝：拒绝事件）。
    pub decision_event_id: String,
    /// 实际执行事件（允许时等于工具调用事件；拒绝时为 `None`，因为没有执行）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executed_event_id: Option<String>,
    /// 事件发生时间（RFC 3339，取自事件本身）。
    pub occurred_at: String,
    /// 工具调用标识（允许时通常存在）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    /// 静态依据（声明，不是证据）。
    pub basis: AuthorizationBasis,
    /// 拒绝原因（人可读，来自拒绝事件）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl AuthorizationDecision {
    /// 是否允许。
    pub fn is_allowed(&self) -> bool {
        self.verdict == AuthorizationVerdict::Allowed
    }

    /// 决策是否关联到实际执行事件。
    pub fn has_execution_link(&self) -> bool {
        self.verdict == AuthorizationVerdict::Allowed && self.executed_event_id.is_some()
    }
}

/// 一条安全违规。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecurityViolation {
    /// 违规类别（复用符合性判定的结构化分类）。
    pub kind: ViolationKind,
    /// 违规主体（元素引用或事件标识）。
    pub subject_ref: String,
    /// 关联事件。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_id: Option<String>,
    /// 说明。
    pub detail: String,
}

/// 安全视图。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecurityView {
    /// 执行标识。
    pub execution_id: String,
    /// 规则集版本。
    pub rule_set_version: String,
    /// 授权决策（按事件发生顺序）。
    pub decisions: Vec<AuthorizationDecision>,
    /// 安全违规（只含真正越权 / 伪造，不含被正常拒绝的尝试）。
    pub violations: Vec<SecurityViolation>,
    /// 策略来源说明。
    pub policy_source: String,
    /// 无法表达的语义（必填且非空）。
    pub known_semantic_losses: Vec<String>,
}

impl SecurityView {
    /// 允许的决策数。
    pub fn allowed_count(&self) -> usize {
        self.decisions.iter().filter(|d| d.is_allowed()).count()
    }

    /// 拒绝的决策数。
    pub fn denied_count(&self) -> usize {
        self.decisions.len() - self.allowed_count()
    }

    /// 某个动作的决策（按发生顺序）。
    pub fn decisions_for(&self, action_id: &str) -> Vec<&AuthorizationDecision> {
        self.decisions
            .iter()
            .filter(|decision| decision.action_id.as_deref() == Some(action_id))
            .collect()
    }

    /// 每条允许的决策是否都关联到执行事件。
    pub fn every_allowed_decision_has_an_execution_event(&self) -> bool {
        self.decisions
            .iter()
            .filter(|decision| decision.is_allowed())
            .all(AuthorizationDecision::has_execution_link)
    }
}

/// 构造安全视图。
///
/// 决策**只**来自实际事件：契约里的 capability 要求本身不产生任何决策
/// （没有事件就没有决策，见 [`security_view`] 的空事件行为）。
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
            Some(scope) if !scope.trim().is_empty() => {
                format!("{} (scope: {})", requirement.capability, scope.trim())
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
    // `malformed_transition_event` 是可观测性缺陷，不是安全违规：它留在行为分析里。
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
