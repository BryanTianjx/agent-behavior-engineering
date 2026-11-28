//! Canonical IR Package。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use abe_core::{Digest, StableId, Version};
use abe_diagnostics::Diagnostic;
use abe_domain::{
    AcceptanceCriterion, Actor, AgentDefinition, BehaviorAction, BehaviorState, Goal, Message,
    Resource,
};

use crate::reference::{ElementRef, ElementRefKind, TraceLink};
use crate::transition::BehaviorTransition;

/// 需求条目。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Requirement {
    /// 需求标识。
    pub requirement_id: StableId,
    /// 需求描述。
    pub description: String,
    /// 风险等级。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk_class: Option<String>,
    /// 验收条件。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acceptance_criteria: Vec<AcceptanceCriterion>,
}

/// 任务。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    /// 任务标识。
    pub task_id: StableId,
    /// 任务描述。
    pub description: String,
    /// 所属目标。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal_ref: Option<StableId>,
    /// 子任务。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subtask_refs: Vec<StableId>,
}

/// 交互场景。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractionScenario {
    /// 场景标识。
    pub interaction_id: StableId,
    /// 场景名称。
    pub name: String,
    /// 构成场景的消息序列。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub message_refs: Vec<StableId>,
    /// 关联的状态。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_ref: Option<StableId>,
}

/// 工作流。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workflow {
    /// 工作流标识。
    pub workflow_id: StableId,
    /// 工作流名称。
    pub name: String,
    /// 包含的动作。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub action_refs: Vec<StableId>,
    /// 包含的转换。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transition_refs: Vec<StableId>,
}

/// 行为约束。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorConstraint {
    /// 约束标识。
    pub constraint_id: StableId,
    /// 约束描述。
    pub description: String,
    /// 约束类型，例如 `invariant` / `policy`。
    pub constraint_type: String,
    /// 约束表达式（受控子集文本）。
    pub expression: String,
    /// 关联的证据要求。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence_requirement_refs: Vec<StableId>,
}

/// 证据要求。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceRequirement {
    /// 证据要求标识。
    pub evidence_requirement_id: StableId,
    /// 证据类型。
    pub evidence_type: String,
    /// 证据来源。
    pub source: String,
    /// 期望的生产者类别（机器可读名，与 `abe_evidence::ProducerKind` 一致）。
    ///
    /// 符合性判定用它堵住「别的生产者冒名满足本要求」的面：缺失时该要求
    /// **不可满足**（无从判断单据是否来自期望的生产者）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub producer_kind: Option<String>,
    /// 关联键。
    pub correlation_key: String,
    /// 完整性要求。
    pub integrity_requirement: String,
    /// 要求的信任等级。
    pub trust_level: String,
    /// 是否为完成所必需。
    pub required_for_completion: bool,
}

/// Canonical IR Package。
///
/// 结构对应 ABE-ENG-001 §7.1。核心语义字段强类型化；`extensions` 仅用于
/// 命名空间隔离的非核心扩展，**不得**用于绕过必需字段或验证规则。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CanonicalIrPackage {
    /// 包标识。
    pub package_id: StableId,
    /// IR Schema 版本。
    pub schema_version: Version,
    /// 行为语义版本。
    pub behavior_version: Version,
    /// 所属项目标识。
    pub project_id: StableId,
    /// Agent 定义。
    pub agent_definition: AgentDefinition,
    /// 需求。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requirements: Vec<Requirement>,
    /// 参与者。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actors: Vec<Actor>,
    /// 目标。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub goals: Vec<Goal>,
    /// 任务。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tasks: Vec<Task>,
    /// 行为动作。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<BehaviorAction>,
    /// 行为状态。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<BehaviorState>,
    /// 状态转换。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<BehaviorTransition>,
    /// 交互场景。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interactions: Vec<InteractionScenario>,
    /// 工作流。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workflows: Vec<Workflow>,
    /// 约束。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<BehaviorConstraint>,
    /// 证据要求。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence_requirements: Vec<EvidenceRequirement>,
    /// 资源。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resources: Vec<Resource>,
    /// 消息。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub messages: Vec<Message>,
    /// 追溯链接。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trace_links: Vec<TraceLink>,
    /// 命名空间隔离的非核心扩展。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: BTreeMap<String, Value>,
}

impl CanonicalIrPackage {
    /// 计算 IR 内容摘要（用于 Contract 溯源与执行期固定）。
    pub fn digest(&self) -> Digest {
        match serde_json::to_vec(self) {
            Ok(bytes) => Digest::of_bytes(&bytes),
            Err(_) => Digest::of_str(&format!("{}:{}", self.package_id, self.behavior_version)),
        }
    }

    /// 查找状态。
    pub fn state(&self, state_id: &str) -> Option<&BehaviorState> {
        self.states.iter().find(|s| s.state_id.as_str() == state_id)
    }

    /// 查找动作。
    pub fn action(&self, action_id: &str) -> Option<&BehaviorAction> {
        self.actions
            .iter()
            .find(|a| a.action_id.as_str() == action_id)
    }

    /// 查找参与者。
    pub fn actor(&self, actor_id: &str) -> Option<&Actor> {
        self.actors.iter().find(|a| a.actor_id.as_str() == actor_id)
    }

    /// 查找证据要求。
    pub fn evidence_requirement(&self, id: &str) -> Option<&EvidenceRequirement> {
        self.evidence_requirements
            .iter()
            .find(|e| e.evidence_requirement_id.as_str() == id)
    }

    /// 判定元素引用是否指向本包内的元素（`kind:id` 精确匹配）。
    ///
    /// 这是「图形节点可定位到 Canonical IR 元素」的判据入口：IR 是判据，视图是被告。
    /// 未知前缀（`ElementRef::kind()` 为 `None`）一律返回 `false`，不做宽松匹配。
    pub fn contains_element(&self, element: &ElementRef) -> bool {
        let Some(kind) = element.kind() else {
            return false;
        };
        let id = element.id();
        match kind {
            ElementRefKind::Agent => self.agent_definition.agent_id.as_str() == id,
            ElementRefKind::Requirement => self
                .requirements
                .iter()
                .any(|e| e.requirement_id.as_str() == id),
            ElementRefKind::Actor => self.actors.iter().any(|e| e.actor_id.as_str() == id),
            ElementRefKind::Goal => self.goals.iter().any(|e| e.goal_id.as_str() == id),
            ElementRefKind::Task => self.tasks.iter().any(|e| e.task_id.as_str() == id),
            ElementRefKind::Action => self.actions.iter().any(|e| e.action_id.as_str() == id),
            ElementRefKind::State => self.states.iter().any(|e| e.state_id.as_str() == id),
            ElementRefKind::Transition => self
                .transitions
                .iter()
                .any(|e| e.transition_id.as_str() == id),
            ElementRefKind::Interaction => self
                .interactions
                .iter()
                .any(|e| e.interaction_id.as_str() == id),
            ElementRefKind::Workflow => self.workflows.iter().any(|e| e.workflow_id.as_str() == id),
            ElementRefKind::Constraint => self
                .constraints
                .iter()
                .any(|e| e.constraint_id.as_str() == id),
            ElementRefKind::EvidenceRequirement => self
                .evidence_requirements
                .iter()
                .any(|e| e.evidence_requirement_id.as_str() == id),
            ElementRefKind::Message => self.messages.iter().any(|e| e.message_id.as_str() == id),
            ElementRefKind::Resource => self.resources.iter().any(|e| e.resource_id.as_str() == id),
        }
    }

    /// 全部 IR 元素引用（用于引用完整性校验）。
    pub fn known_element_ids(&self) -> Vec<String> {
        let mut ids = Vec::new();
        ids.push(self.agent_definition.agent_id.as_str().to_string());
        for r in &self.requirements {
            ids.push(r.requirement_id.as_str().to_string());
        }
        for a in &self.actors {
            ids.push(a.actor_id.as_str().to_string());
        }
        for g in &self.goals {
            ids.push(g.goal_id.as_str().to_string());
        }
        for t in &self.tasks {
            ids.push(t.task_id.as_str().to_string());
        }
        for a in &self.actions {
            ids.push(a.action_id.as_str().to_string());
        }
        for s in &self.states {
            ids.push(s.state_id.as_str().to_string());
        }
        for t in &self.transitions {
            ids.push(t.transition_id.as_str().to_string());
        }
        for i in &self.interactions {
            ids.push(i.interaction_id.as_str().to_string());
        }
        for w in &self.workflows {
            ids.push(w.workflow_id.as_str().to_string());
        }
        for c in &self.constraints {
            ids.push(c.constraint_id.as_str().to_string());
        }
        for e in &self.evidence_requirements {
            ids.push(e.evidence_requirement_id.as_str().to_string());
        }
        for r in &self.resources {
            ids.push(r.resource_id.as_str().to_string());
        }
        for m in &self.messages {
            ids.push(m.message_id.as_str().to_string());
        }
        ids
    }

    /// 序列化规范化内容（确定性：字段顺序固定，扩展按键排序）。
    pub fn to_canonical_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// 从 JSON 解析。
    pub fn from_json(raw: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(raw)
    }
}

/// 规范化结果。
pub type NormalizationReport = Vec<Diagnostic>;

#[cfg(test)]
mod tests {
    use super::*;
    use abe_domain::{AgentKind, StateKind};

    fn sample_package() -> CanonicalIrPackage {
        CanonicalIrPackage {
            package_id: StableId::new("pkg:tool-agent").unwrap(),
            schema_version: Version::new(0, 1, 0),
            behavior_version: Version::new(0, 1, 0),
            project_id: StableId::new("project:tool-agent").unwrap(),
            agent_definition: AgentDefinition::new(
                StableId::new("agent:tool-agent").unwrap(),
                "Tool Agent",
                AgentKind::SimpleTool,
                "0.1.0",
            ),
            requirements: Vec::new(),
            actors: Vec::new(),
            goals: Vec::new(),
            tasks: Vec::new(),
            actions: Vec::new(),
            states: vec![BehaviorState {
                state_id: StableId::new("WAITING_TOOL").unwrap(),
                name: "WAITING_TOOL".to_string(),
                kind: StateKind::Waiting,
                requirement_refs: Vec::new(),
            }],
            transitions: Vec::new(),
            interactions: Vec::new(),
            workflows: Vec::new(),
            constraints: Vec::new(),
            evidence_requirements: Vec::new(),
            resources: Vec::new(),
            messages: Vec::new(),
            trace_links: Vec::new(),
            extensions: BTreeMap::new(),
        }
    }

    #[test]
    fn digest_is_deterministic() {
        let p = sample_package();
        assert_eq!(p.digest(), p.digest());
    }

    #[test]
    fn round_trips_through_json() {
        let p = sample_package();
        let json = p.to_canonical_json().expect("serialize");
        let back = CanonicalIrPackage::from_json(&json).expect("deserialize");
        assert_eq!(p, back);
    }

    #[test]
    fn known_element_ids_include_states() {
        let p = sample_package();
        assert!(p.known_element_ids().iter().any(|id| id == "WAITING_TOOL"));
    }

    #[test]
    fn contains_element_matches_kind_and_id() {
        let p = sample_package();
        assert!(p.contains_element(&ElementRef::parse("state:WAITING_TOOL")));
        assert!(p.contains_element(&ElementRef::parse("agent:agent:tool-agent")));
        // 前缀合法但标识不存在
        assert!(!p.contains_element(&ElementRef::parse("state:NOPE")));
        // 前缀未知：不做宽松匹配
        assert!(!p.contains_element(&ElementRef::parse("mystery:WAITING_TOOL")));
        // 种类不匹配：状态 ID 不能当作动作引用
        assert!(!p.contains_element(&ElementRef::parse("action:WAITING_TOOL")));
    }
}
