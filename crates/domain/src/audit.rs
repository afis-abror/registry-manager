//! The audit trail: who did what, from where, and whether it worked.

use serde::Serialize;

/// How an audited request ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AuditOutcome {
    /// The server did it (2xx or 3xx).
    Success,
    /// It was tried and failed: bad input, a wrong password, a provider error.
    Failure,
    /// The user's grants did not allow it (403).
    Denied,
}

impl AuditOutcome {
    /// The value stored in `audit_log.outcome`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Failure => "failure",
            Self::Denied => "denied",
        }
    }

    /// Parse a stored or queried value.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "success" => Some(Self::Success),
            "failure" => Some(Self::Failure),
            "denied" => Some(Self::Denied),
            _ => None,
        }
    }

    /// The outcome of an HTTP status.
    #[must_use]
    pub fn of_status(status: u16) -> Self {
        match status {
            403 => Self::Denied,
            s if s < 400 => Self::Success,
            _ => Self::Failure,
        }
    }
}

/// One audited action. Names are copied in when it happens, so an entry
/// still reads the same after the user or provider is deleted.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AuditEntry {
    /// UUID.
    pub id: String,
    /// Epoch millis.
    pub at: i64,
    /// The signed-in user, or on a failed login the account the name
    /// matched, if any.
    pub user_id: Option<String>,
    /// The login name; on a failed login, the name that was typed.
    pub username: Option<String>,
    /// What was done, such as `repository.delete` or `login`.
    pub action: String,
    /// How it ended.
    pub outcome: AuditOutcome,
    /// HTTP status of the response.
    pub status: u16,
    /// HTTP method.
    pub method: String,
    /// Request path, without the query.
    pub path: String,
    /// Provider the action touched.
    pub provider_id: Option<String>,
    /// Its name at the time.
    pub provider_name: Option<String>,
    /// Registry the action touched.
    pub registry_id: Option<String>,
    /// The thing acted on inside it: an image, `image@digest`, a robot, a
    /// rule, or a user's name.
    pub target: Option<String>,
    /// Extra facts the handler adds, such as whether a retention run was dry.
    /// Never a secret.
    pub detail: Option<serde_json::Value>,
    /// The error message when it did not succeed.
    pub error: Option<String>,
    /// Client address, from the ingress's `X-Real-IP` or `X-Forwarded-For`
    /// when present.
    pub ip: Option<String>,
    /// The client's `User-Agent`.
    pub user_agent: Option<String>,
}

/// Which entries to list, newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditQuery {
    /// Only entries older than this `(at, id)` position.
    pub before: Option<(i64, String)>,
    /// Page size.
    pub limit: u64,
    /// Exact login name.
    pub username: Option<String>,
    /// An action, or a group such as `repository.` (prefix match).
    pub action: Option<String>,
    /// Only this outcome.
    pub outcome: Option<AuditOutcome>,
    /// Only this provider.
    pub provider_id: Option<String>,
    /// Case-insensitive text in the user, action, provider, target, or IP.
    pub text: Option<String>,
    /// Epoch millis, inclusive.
    pub from: Option<i64>,
    /// Epoch millis, exclusive.
    pub to: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_map_to_outcomes() {
        assert_eq!(AuditOutcome::of_status(204), AuditOutcome::Success);
        assert_eq!(AuditOutcome::of_status(403), AuditOutcome::Denied);
        assert_eq!(AuditOutcome::of_status(401), AuditOutcome::Failure);
        assert_eq!(AuditOutcome::of_status(502), AuditOutcome::Failure);
        assert_eq!(AuditOutcome::parse("denied"), Some(AuditOutcome::Denied));
        assert_eq!(AuditOutcome::parse("ok"), None);
    }
}
