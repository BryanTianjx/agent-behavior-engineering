//! IR 元素引用与追溯链接。

use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// 引用目标的元素种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ElementRefKind {
    /// Agent 定义。
    Agent,
    /// 需求。
    Requirement,
    /// 参与者。
    Actor,
    /// 目标。
    Goal,
    /// 任务。
    Task,
    /// 行为动作。
    Action,
    /// 行为状态。
    State,
    /// 状态转换。
    Transition,
    /// 交互场景。
    Interaction,
    /// 工作流。
    Workflow,
    /// 约束。
    Constraint,
    /// 证据要求。
    EvidenceRequirement,
    /// 消息（MSC / 时序视图的最小可定位单元）。
    Message,
    /// 资源。
    Resource,
}

impl ElementRefKind {
    /// 引用前缀。
    pub fn prefix(&self) -> &'static str {
        match self {
            ElementRefKind::Agent => "agent",
            ElementRefKind::Requirement => "requirement",
            ElementRefKind::Actor => "actor",
            ElementRefKind::Goal => "goal",
            ElementRefKind::Task => "task",
            ElementRefKind::Action => "action",
            ElementRefKind::State => "state",
            ElementRefKind::Transition => "transition",
            ElementRefKind::Interaction => "interaction",
            ElementRefKind::Workflow => "workflow",
            ElementRefKind::Constraint => "constraint",
            ElementRefKind::EvidenceRequirement => "evidence",
            ElementRefKind::Message => "message",
            ElementRefKind::Resource => "resource",
        }
    }
}

/// IR 元素引用：`kind:identifier`。
///
/// 跨模型引用一律基于此类引用，不依赖显示名称（ABE-ARCH-001 §5.1）。
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ElementRef {
    raw: String,
}

impl ElementRef {
    /// 构造元素引用并校验前缀合法性。
    pub fn new(kind: ElementRefKind, id: &StableId) -> Self {
        Self {
            raw: format!("{}:{}", kind.prefix(), id.as_str()),
        }
    }

    /// 由原始字符串构造。
    pub fn parse(raw: impl Into<String>) -> Self {
        Self { raw: raw.into() }
    }

    /// 原始文本。
    pub fn as_str(&self) -> &str {
        &self.raw
    }

    /// 引用的元素种类（无合法前缀时返回 `None`）。
    pub fn kind(&self) -> Option<ElementRefKind> {
        let (prefix, _) = self.raw.split_once(':')?;
        match prefix {
            "agent" => Some(ElementRefKind::Agent),
            "requirement" => Some(ElementRefKind::Requirement),
            "actor" => Some(ElementRefKind::Actor),
            "goal" => Some(ElementRefKind::Goal),
            "task" => Some(ElementRefKind::Task),
            "action" => Some(ElementRefKind::Action),
            "state" => Some(ElementRefKind::State),
            "transition" => Some(ElementRefKind::Transition),
            "interaction" => Some(ElementRefKind::Interaction),
            "workflow" => Some(ElementRefKind::Workflow),
            "constraint" => Some(ElementRefKind::Constraint),
            "evidence" => Some(ElementRefKind::EvidenceRequirement),
            "message" => Some(ElementRefKind::Message),
            "resource" => Some(ElementRefKind::Resource),
            _ => None,
        }
    }

    /// 引用的元素标识。
    pub fn id(&self) -> &str {
        match self.raw.split_once(':') {
            Some((_, local)) => local,
            None => &self.raw,
        }
    }
}

impl std::fmt::Display for ElementRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.raw)
    }
}

/// 追溯链接：把 IR 元素连到需求或外部来源。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceLink {
    /// 源元素引用。
    pub source: ElementRef,
    /// 目标元素引用。
    pub target: ElementRef,
    /// 链接类型，例如 `satisfies` / `derived_from` / `verifies`。
    pub link_type: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kind_and_id() {
        let r = ElementRef::new(
            ElementRefKind::State,
            &StableId::new("WAITING_TOOL").unwrap(),
        );
        assert_eq!(r.as_str(), "state:WAITING_TOOL");
        assert_eq!(r.kind(), Some(ElementRefKind::State));
        assert_eq!(r.id(), "WAITING_TOOL");
    }

    #[test]
    fn unknown_prefix_has_no_kind() {
        let r = ElementRef::parse("mystery:thing");
        assert_eq!(r.kind(), None);
    }

    #[test]
    fn message_and_resource_references_are_addressable() {
        // 消息与资源是 IR 的一等元素（`messages` / `resources`），
        // 视图需要能把图形节点定位到它们。
        let message = ElementRef::parse("message:MSG-001");
        assert_eq!(message.kind(), Some(ElementRefKind::Message));
        assert_eq!(message.id(), "MSG-001");

        let resource =
            ElementRef::new(ElementRefKind::Resource, &StableId::new("RES-001").unwrap());
        assert_eq!(resource.as_str(), "resource:RES-001");
        assert_eq!(resource.kind(), Some(ElementRefKind::Resource));
    }
}
