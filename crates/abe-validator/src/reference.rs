//! Reference integrity validation.
//!
//! Corresponds to PoC acceptance item POC-002: an IR reference to a non-existent Actor / State must be rejected,
//! with an element location provided.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_ir::CanonicalIrPackage;

/// Reference index: all referenceable elements in the IR.
#[derive(Clone, Debug, Default)]
pub struct ReferenceIndex {
    known: BTreeMap<String, Vec<String>>,
}

impl ReferenceIndex {
    /// Build the index from the IR.
    pub fn from_ir(ir: &CanonicalIrPackage) -> Self {
        let mut known: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut push = |kind: &str, id: &str| {
            known
                .entry(kind.to_string())
                .or_default()
                .push(id.to_string());
        };
        push("agent", ir.agent_definition.agent_id.as_str());
        for r in &ir.requirements {
            push("requirement", r.requirement_id.as_str());
        }
        for a in &ir.actors {
            push("actor", a.actor_id.as_str());
        }
        for g in &ir.goals {
            push("goal", g.goal_id.as_str());
        }
        for t in &ir.tasks {
            push("task", t.task_id.as_str());
        }
        for a in &ir.actions {
            push("action", a.action_id.as_str());
        }
        for s in &ir.states {
            push("state", s.state_id.as_str());
        }
        for t in &ir.transitions {
            push("transition", t.transition_id.as_str());
        }
        for i in &ir.interactions {
            push("interaction", i.interaction_id.as_str());
        }
        for w in &ir.workflows {
            push("workflow", w.workflow_id.as_str());
        }
        for c in &ir.constraints {
            push("constraint", c.constraint_id.as_str());
        }
        for e in &ir.evidence_requirements {
            push("evidence", e.evidence_requirement_id.as_str());
        }
        for r in &ir.resources {
            push("resource", r.resource_id.as_str());
        }
        for m in &ir.messages {
            push("message", m.message_id.as_str());
        }
        Self { known }
    }

    /// Whether a reference target exists.
    pub fn exists(&self, kind: &str, id: &str) -> bool {
        self.known
            .get(kind)
            .map(|ids| ids.iter().any(|x| x == id))
            .unwrap_or(false)
    }

    /// Known element kinds.
    pub fn kinds(&self) -> Vec<&str> {
        self.known.keys().map(String::as_str).collect()
    }
}

/// Reference integrity report.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ReferenceIntegrityReport {
    /// Whether it passed.
    pub passed: bool,
    /// Diagnostics.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
}

impl ReferenceIntegrityReport {
    /// Whether it passed.
    pub fn passed(&self) -> bool {
        self.passed && !self.diagnostics.iter().any(|d| d.is_blocking())
    }
}

/// Validate that all references in the IR are resolvable.
pub fn check_reference_integrity(ir: &CanonicalIrPackage) -> ReferenceIntegrityReport {
    let index = ReferenceIndex::from_ir(ir);
    let mut diagnostics = Vec::new();

    let mut check = |kind: &str, id: &str, owner: &str| {
        if !index.exists(kind, id) {
            diagnostics.push(
                Diagnostic::error(
                    DiagnosticCode::new(DiagnosticCategory::Semantic, 1),
                    format!("reference to unknown {kind} `{id}`"),
                )
                .element_ref(format!("{kind}:{id}"))
                .element_ref(owner.to_string())
                .remediation(format!("declare the {kind} `{id}` or fix the reference"))
                .build(),
            );
        }
    };

    for actor in &ir.actors {
        if let Some(agent_ref) = &actor.agent_ref {
            check("agent", agent_ref.as_str(), actor.actor_id.as_str());
        }
    }
    for action in &ir.actions {
        check(
            "actor",
            action.actor_ref.as_str(),
            action.action_id.as_str(),
        );
        for req in &action.evidence_requirements {
            check("evidence", req.as_str(), action.action_id.as_str());
        }
        for req in &action.requirement_refs {
            check("requirement", req.as_str(), action.action_id.as_str());
        }
    }
    for transition in &ir.transitions {
        check(
            "state",
            transition.source_state.as_str(),
            transition.transition_id.as_str(),
        );
        check(
            "state",
            transition.target_state.as_str(),
            transition.transition_id.as_str(),
        );
        for action_ref in &transition.action_refs {
            check("action", action_ref.id(), transition.transition_id.as_str());
        }
        for req in &transition.requirement_refs {
            check(
                "requirement",
                req.as_str(),
                transition.transition_id.as_str(),
            );
        }
    }
    for task in &ir.tasks {
        if let Some(goal_ref) = &task.goal_ref {
            check("goal", goal_ref.as_str(), task.task_id.as_str());
        }
        for sub in &task.subtask_refs {
            check("task", sub.as_str(), task.task_id.as_str());
        }
    }
    for message in &ir.messages {
        check(
            "actor",
            message.sender_ref.as_str(),
            message.message_id.as_str(),
        );
        check(
            "actor",
            message.receiver_ref.as_str(),
            message.message_id.as_str(),
        );
        if let Some(state_ref) = &message.state_ref {
            check("state", state_ref.as_str(), message.message_id.as_str());
        }
    }
    for interaction in &ir.interactions {
        for msg in &interaction.message_refs {
            check("message", msg.as_str(), interaction.interaction_id.as_str());
        }
        if let Some(state_ref) = &interaction.state_ref {
            check(
                "state",
                state_ref.as_str(),
                interaction.interaction_id.as_str(),
            );
        }
    }
    for workflow in &ir.workflows {
        for action_ref in &workflow.action_refs {
            check("action", action_ref.as_str(), workflow.workflow_id.as_str());
        }
        for transition_ref in &workflow.transition_refs {
            check(
                "transition",
                transition_ref.as_str(),
                workflow.workflow_id.as_str(),
            );
        }
    }
    for constraint in &ir.constraints {
        for ev in &constraint.evidence_requirement_refs {
            check("evidence", ev.as_str(), constraint.constraint_id.as_str());
        }
    }
    for goal in &ir.goals {
        for criterion in &goal.acceptance_criteria {
            for req in &criterion.requirement_refs {
                check("requirement", req.as_str(), criterion.criterion_id.as_str());
            }
        }
        for req in &goal.requirement_refs {
            check("requirement", req.as_str(), goal.goal_id.as_str());
        }
    }

    let passed = !diagnostics.iter().any(|d| d.is_blocking());
    ReferenceIntegrityReport {
        passed,
        diagnostics,
    }
}
