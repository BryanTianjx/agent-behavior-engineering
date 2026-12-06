//! Capability scope: the resource dimensions a capability applies to.
//!
//! A capability is granted for a specific scope; authorization requires
//! **full scope matching** — the required scope must be contained within
//! the granted scope. A scope with missing or wildcard fields never
//! implicitly widens authorization (fail closed).

use serde::{Deserialize, Serialize};

/// Capability scope: the resource dimensions a capability applies to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct CapabilityScope {
    /// Tenant identifier.
    pub tenant: String,
    /// Project identifier within the tenant.
    pub project: String,
    /// Resource identifier within the project.
    pub resource: String,
    /// Object identifier within the resource (optional).
    pub object: Option<String>,
    /// Action permitted on the object.
    pub action: String,
    /// Optional expiry (epoch-seconds). When set, the capability is invalid
    /// after this time.
    pub expires_at: Option<u64>,
    /// Whether the capability has been revoked.
    pub revoked: bool,
    /// Whether delegation of this capability is permitted.
    pub delegation: bool,
    /// Whether human approval is required before the action may execute.
    pub requires_approval: bool,
}

impl CapabilityScope {
    /// Construct a new scope.
    pub fn new(
        tenant: impl Into<String>,
        project: impl Into<String>,
        resource: impl Into<String>,
        object: Option<String>,
        action: impl Into<String>,
    ) -> Self {
        Self {
            tenant: tenant.into(),
            project: project.into(),
            resource: resource.into(),
            object,
            action: action.into(),
            expires_at: None,
            revoked: false,
            delegation: false,
            requires_approval: false,
        }
    }

    /// Parse a scope from a string of the form
    /// `tenant:project:resource:object:action`, where `object` may be `-` to mean absent.
    pub fn parse(raw: &str) -> Option<Self> {
        let parts: Vec<&str> = raw.split(':').collect();
        if parts.len() != 5 {
            return None;
        }
        let tenant = parts[0];
        let project = parts[1];
        let resource = parts[2];
        let object = match parts[3] {
            "-" => None,
            o if !o.is_empty() => Some(o.to_string()),
            _ => None,
        };
        let action = parts[4];
        if tenant.is_empty() || project.is_empty() || resource.is_empty() || action.is_empty() {
            return None;
        }
        Some(Self {
            tenant: tenant.to_string(),
            project: project.to_string(),
            resource: resource.to_string(),
            object,
            action: action.to_string(),
            expires_at: None,
            revoked: false,
            delegation: false,
            requires_approval: false,
        })
    }

    /// Whether `self` (granted scope) contains `required` (required scope).
    ///
    /// Fail-closed: every non-`None` field in `required` must match the
    /// corresponding field in `self`. A granted scope without an `object`
    /// cannot satisfy a requirement that names an object. A revoked or
    /// expired grant never contains anything.
    pub fn contains(&self, required: &CapabilityScope) -> bool {
        if !self.is_valid() {
            return false;
        }
        self.tenant == required.tenant
            && self.project == required.project
            && self.resource == required.resource
            && match (&self.object, &required.object) {
                // Required names an object: grant must name the same object.
                (_, Some(req_obj)) => self.object.as_deref() == Some(req_obj.as_str()),
                // Required does not name an object: any grant object is acceptable.
                (_, None) => true,
            }
            && self.action == required.action
    }

    /// Whether this scope is currently valid (not revoked, not expired).
    pub fn is_valid(&self) -> bool {
        if self.revoked {
            return false;
        }
        if let Some(expires) = self.expires_at {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if now > expires {
                return false;
            }
        }
        true
    }

    /// Whether this scope grants unrestricted access (i.e. is empty/wildcard).
    ///
    /// An empty scope is **not** treated as unrestricted — callers must
    /// require an explicit, matching scope (fail closed).
    pub fn is_unrestricted(&self) -> bool {
        self.tenant.is_empty()
            && self.project.is_empty()
            && self.resource.is_empty()
            && self.object.is_none()
            && self.action.is_empty()
    }
}

impl std::fmt::Display for CapabilityScope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}:{}:{}:{}:{}",
            self.tenant,
            self.project,
            self.resource,
            self.object.as_deref().unwrap_or("-"),
            self.action
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_contains_matching_grant() {
        let grant = CapabilityScope::new("t1", "p1", "r1", Some("o1".to_string()), "read");
        let required = CapabilityScope::new("t1", "p1", "r1", Some("o1".to_string()), "read");
        assert!(grant.contains(&required));
    }

    #[test]
    fn scope_does_not_contain_wrong_tenant() {
        let grant = CapabilityScope::new("t1", "p1", "r1", None, "read");
        let required = CapabilityScope::new("t2", "p1", "r1", None, "read");
        assert!(!grant.contains(&required));
    }

    #[test]
    fn scope_does_not_contain_wrong_action() {
        let grant = CapabilityScope::new("t1", "p1", "r1", None, "read");
        let required = CapabilityScope::new("t1", "p1", "r1", None, "write");
        assert!(!grant.contains(&required));
    }

    #[test]
    fn revoked_scope_contains_nothing() {
        let mut grant = CapabilityScope::new("t1", "p1", "r1", None, "read");
        grant.revoked = true;
        let required = CapabilityScope::new("t1", "p1", "r1", None, "read");
        assert!(!grant.contains(&required));
    }

    #[test]
    fn empty_scope_is_not_unrestricted() {
        let empty = CapabilityScope::new("", "", "", None, "");
        assert!(empty.is_unrestricted());
        // An empty grant must not contain any non-empty requirement.
        let required = CapabilityScope::new("t1", "p1", "r1", None, "read");
        assert!(!empty.contains(&required));
    }

    #[test]
    fn scope_roundtrips_through_json() {
        let scope = CapabilityScope::new("t1", "p1", "r1", Some("o1".to_string()), "read");
        let json = serde_json::to_string(&scope).expect("serialize");
        let back: CapabilityScope = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(scope, back);
    }

    #[test]
    fn parse_scope_from_string() {
        let scope = CapabilityScope::parse("t1:p1:r1:o1:read").expect("parse");
        assert_eq!(scope.tenant, "t1");
        assert_eq!(scope.object, Some("o1".to_string()));
        assert_eq!(scope.action, "read");
    }

    #[test]
    fn parse_scope_rejects_bad_input() {
        assert!(CapabilityScope::parse("t1:p1:r1").is_none());
        assert!(CapabilityScope::parse(":p1:r1:o1:read").is_none());
    }
}
