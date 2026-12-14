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

/// Validates explicit traceability links against the set of known IR element IDs.
///
/// This never infers links (no label similarity, array position or temporal
/// proximity): it only rejects links that are unidentifiable, dangling, or
/// duplicated, so a missing link stays visibly unlinked instead of being guessed.
pub fn validate_trace_links(
    links: &[TraceLink],
    known_ids: &std::collections::HashSet<String>,
) -> Result<(), String> {
    let mut seen: std::collections::HashSet<(String, String, String)> =
        std::collections::HashSet::new();
    for (index, link) in links.iter().enumerate() {
        let source = link.source.as_str();
        let target = link.target.as_str();
        if link.source.kind().is_none() || link.target.kind().is_none() {
            return Err(format!(
                "trace link index {index} has an unidentifiable element reference `{source}` -> `{target}`"
            ));
        }
        if !known_ids.contains(source) {
            return Err(format!(
                "trace link index {index} references unknown source `{source}`"
            ));
        }
        if !known_ids.contains(target) {
            return Err(format!(
                "trace link index {index} references unknown target `{target}`"
            ));
        }
        let key = (
            source.to_string(),
            target.to_string(),
            link.link_type.clone(),
        );
        if !seen.insert(key) {
            return Err(format!(
                "duplicate trace link index {index}: `{source}` --[{}]--> `{target}`",
                link.link_type
            ));
        }
    }
    Ok(())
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

    #[test]
    fn validates_explicit_links_and_rejects_dangling_duplicate_or_unidentifiable() {
        let known: std::collections::HashSet<String> = ["state:S1", "state:S2", "requirement:R1"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let link = TraceLink {
            source: ElementRef::parse("state:S1"),
            target: ElementRef::parse("requirement:R1"),
            link_type: "satisfies".to_string(),
        };
        assert!(validate_trace_links(std::slice::from_ref(&link), &known).is_ok());

        assert!(validate_trace_links(&[link.clone(), link], &known).is_err());

        let dangling = TraceLink {
            source: ElementRef::parse("state:S1"),
            target: ElementRef::parse("requirement:R9"),
            link_type: "satisfies".to_string(),
        };
        assert!(validate_trace_links(std::slice::from_ref(&dangling), &known).is_err());

        let unidentifiable = TraceLink {
            source: ElementRef::parse("mystery:thing"),
            target: ElementRef::parse("requirement:R1"),
            link_type: "satisfies".to_string(),
        };
        assert!(validate_trace_links(std::slice::from_ref(&unidentifiable), &known).is_err());
    }

    #[test]
    fn does_not_infer_links_from_similar_ids() {
        let known: std::collections::HashSet<String> = ["state:S1", "state:S2"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert!(validate_trace_links(&[], &known).is_ok());
    }
}
