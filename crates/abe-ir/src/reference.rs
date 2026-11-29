//! IR element references and traceability links.

use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// Kind of the referenced element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ElementRefKind {
    /// Agent definition.
    Agent,
    /// Requirements.
    Requirement,
    /// Actors.
    Actor,
    /// Goal.
    Goal,
    /// Task.
    Task,
    /// Behavior actions.
    Action,
    /// Behavior state.
    State,
    /// State transitions.
    Transition,
    /// Interaction scenario.
    Interaction,
    /// Workflow.
    Workflow,
    /// Constraints.
    Constraint,
    /// Evidence requirements.
    EvidenceRequirement,
    /// Message (the smallest locatable unit in MSC / sequence views).
    Message,
    /// Resources.
    Resource,
}

impl ElementRefKind {
    /// Reference prefix.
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

/// IR element reference: `kind:identifier`.
///
/// All cross-model references are based on such references, never on display names (ABE-ARCH-001 §5.1).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ElementRef {
    raw: String,
}

impl ElementRef {
    /// Construct an element reference and validate the prefix.
    pub fn new(kind: ElementRefKind, id: &StableId) -> Self {
        Self {
            raw: format!("{}:{}", kind.prefix(), id.as_str()),
        }
    }

    /// Construct from a raw string.
    pub fn parse(raw: impl Into<String>) -> Self {
        Self { raw: raw.into() }
    }

    /// Raw text.
    pub fn as_str(&self) -> &str {
        &self.raw
    }

    /// Referenced element kind (returns `None` when there is no valid prefix).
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

    /// Referenced element identifier.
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

/// Traceability link: connect an IR element to a requirement or external source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceLink {
    /// Source element reference.
    pub source: ElementRef,
    /// Target element reference.
    pub target: ElementRef,
    /// Link type, e.g. `satisfies` / `derived_from` / `verifies`.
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
        // Messages and resources are first-class IR elements (`messages` / `resources`);
        // views must be able to locate graphical nodes to them.
        let message = ElementRef::parse("message:MSG-001");
        assert_eq!(message.kind(), Some(ElementRefKind::Message));
        assert_eq!(message.id(), "MSG-001");

        let resource =
            ElementRef::new(ElementRefKind::Resource, &StableId::new("RES-001").unwrap());
        assert_eq!(resource.as_str(), "resource:RES-001");
        assert_eq!(resource.kind(), Some(ElementRefKind::Resource));
    }
}
