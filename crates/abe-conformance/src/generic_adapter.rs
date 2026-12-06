//! Generic Runtime Adapter — a concrete, configurable adapter implementing
//! the [`RuntimeAdapter`] protocol (Issue #11 / F07).
//!
//! This adapter demonstrates how a real Runtime (Hermes, Codex, Claude, etc.)
//! integrates with ABE's policy gate: every tool call is intercepted before
//! execution, and the adapter decides Allow or Deny. Fail-closed: an
//! unhealthy adapter rejects every call.
//!
//! The adapter reads a static policy from configuration: a set of actions
//! that are permitted. Actions not in the permit set are denied. This is a
//! minimal but complete implementation of the `RuntimeAdapter` trait that
//! can be used as a starting point for integrating any real Runtime.

use crate::runtime::{
    AdapterDecision, AdapterHealth, ExecutionOutcome, RuntimeAdapter, ADAPTER_PROTOCOL_VERSION,
};

/// Default policy version for the generic adapter.
pub const GENERIC_POLICY_VERSION: &str = "1.0.0";

/// A generic, configuration-driven Runtime Adapter.
///
/// Actions listed in `permitted_actions` are allowed; all others are denied.
/// The adapter can be marked healthy or unhealthy; when unhealthy, every
/// call is denied (fail-closed).
#[derive(Clone, Debug, Default)]
pub struct GenericAdapter {
    /// Actions that this adapter permits.
    permitted_actions: Vec<String>,
    /// Whether the adapter is healthy and able to intercept calls.
    healthy: bool,
    /// Human-readable health message.
    health_message: String,
}

impl GenericAdapter {
    /// Create a new generic adapter.
    ///
    /// `permitted_actions` is the set of action IDs the adapter allows.
    /// All other actions are denied.
    pub fn new(permitted_actions: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            permitted_actions: permitted_actions.into_iter().map(|s| s.into()).collect(),
            healthy: true,
            health_message: "ok".to_string(),
        }
    }

    /// Create a new generic adapter in an unhealthy state.
    pub fn new_unhealthy(health_message: impl Into<String>) -> Self {
        Self {
            permitted_actions: Vec::new(),
            healthy: false,
            health_message: health_message.into(),
        }
    }

    /// Mark the adapter healthy or unhealthy.
    pub fn set_healthy(&mut self, healthy: bool) {
        self.healthy = healthy;
        self.health_message = if healthy {
            "ok".to_string()
        } else {
            "adapter unavailable".to_string()
        };
    }

    /// Add an action to the permit set.
    pub fn permit_action(&mut self, action: impl Into<String>) {
        self.permitted_actions.push(action.into());
    }

    /// Whether the given action is in the permit set.
    pub fn is_permitted(&self, action_id: &str) -> bool {
        self.permitted_actions.iter().any(|a| a == action_id)
    }
}

impl RuntimeAdapter for GenericAdapter {
    fn protocol_version(&self) -> &str {
        ADAPTER_PROTOCOL_VERSION
    }

    fn policy_version(&self) -> &str {
        GENERIC_POLICY_VERSION
    }

    fn is_healthy(&self) -> bool {
        self.healthy
    }

    fn health(&self) -> AdapterHealth {
        AdapterHealth {
            healthy: self.healthy,
            last_check: "1970-01-01T00:00:00Z".to_string(),
            message: self.health_message.clone(),
        }
    }

    fn intercept_tool_call(&self, _tool_call_id: &str, action_id: &str) -> AdapterDecision {
        if !self.healthy {
            return AdapterDecision::Deny {
                reason: format!("runtime adapter unhealthy: {}", self.health_message),
            };
        }
        if self.is_permitted(action_id) {
            AdapterDecision::Allow
        } else {
            AdapterDecision::Deny {
                reason: format!("action `{action_id}` is not permitted by the adapter policy"),
            }
        }
    }

    fn record_execution(&self, _tool_call_id: &str, _outcome: &ExecutionOutcome) {
        // No-op: the generic adapter does not persist execution outcomes.
        // A production adapter would record these to an audit log.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permitted_action_is_allowed() {
        let adapter = GenericAdapter::new(["dispatch_read_tool"]);
        assert!(adapter.is_healthy());
        assert!(matches!(
            adapter.intercept_tool_call("tc-1", "dispatch_read_tool"),
            AdapterDecision::Allow
        ));
    }

    #[test]
    fn non_permitted_action_is_denied() {
        let adapter = GenericAdapter::new(["dispatch_read_tool"]);
        assert!(matches!(
            adapter.intercept_tool_call("tc-2", "dispatch_write_tool"),
            AdapterDecision::Deny { .. }
        ));
    }

    #[test]
    fn unhealthy_adapter_denies_all() {
        let mut adapter = GenericAdapter::new(["dispatch_read_tool"]);
        adapter.set_healthy(false);
        assert!(!adapter.is_healthy());
        assert!(matches!(
            adapter.intercept_tool_call("tc-1", "dispatch_read_tool"),
            AdapterDecision::Deny { .. }
        ));
    }

    #[test]
    fn protocol_and_policy_versions_are_non_empty() {
        let adapter = GenericAdapter::new(["a"]);
        assert!(!adapter.protocol_version().is_empty());
        assert!(!adapter.policy_version().is_empty());
    }

    #[test]
    fn health_reports_unhealthy() {
        let mut adapter = GenericAdapter::new(["a"]);
        adapter.set_healthy(false);
        let health = adapter.health();
        assert!(!health.healthy);
        assert!(!health.message.is_empty());
    }
}
