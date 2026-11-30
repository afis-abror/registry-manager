//! Who may do what: per-user grants on providers and registries.

use serde::{Deserialize, Serialize};

/// What a request needs on a provider or registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    /// List and view.
    Read,
    /// Create and change: descriptions, robots, retention, docker logins.
    Write,
    /// Delete images, registries, robots, and rules.
    Delete,
}

/// One grant. `registry_id: None` covers every registry of the provider,
/// including ones created later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    /// Provider the grant is on.
    pub provider_id: String,
    /// A single registry, or `None` for all of the provider's registries.
    #[serde(default)]
    pub registry_id: Option<String>,
    /// List and view.
    #[serde(default)]
    pub read: bool,
    /// Create and change.
    #[serde(default)]
    pub write: bool,
    /// Delete.
    #[serde(default)]
    pub delete: bool,
}

impl Grant {
    /// Write and delete both need to see what they act on, so they imply read.
    #[must_use]
    pub fn normalized(mut self) -> Self {
        self.read = self.read || self.write || self.delete;
        self.registry_id = self
            .registry_id
            .map(|r| r.trim().to_owned())
            .filter(|r| !r.is_empty());
        self
    }

    fn has(&self, access: Access) -> bool {
        match access {
            Access::Read => self.read || self.write || self.delete,
            Access::Write => self.write,
            Access::Delete => self.delete,
        }
    }
}

/// The effective rights of one signed-in user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Permissions {
    /// Admins pass every check.
    pub admin: bool,
    /// Grants of a non-admin user.
    pub grants: Vec<Grant>,
}

impl Permissions {
    /// An administrator.
    #[must_use]
    pub fn admin() -> Self {
        Self {
            admin: true,
            grants: Vec::new(),
        }
    }

    /// Whether `access` is allowed on `registry` of `provider`. With
    /// `registry: None` only a provider-wide grant counts, which is what
    /// creating a registry needs.
    #[must_use]
    pub fn allows(&self, provider: &str, registry: Option<&str>, access: Access) -> bool {
        self.admin
            || self.grants.iter().any(|g| {
                g.provider_id == provider
                    && g.has(access)
                    && match (&g.registry_id, registry) {
                        (None, _) => true,
                        (Some(gr), Some(r)) => gr == r,
                        (Some(_), None) => false,
                    }
            })
    }

    /// Whether the provider shows up at all: any read on it or one of its
    /// registries.
    #[must_use]
    pub fn sees_provider(&self, provider: &str) -> bool {
        self.admin
            || self
                .grants
                .iter()
                .any(|g| g.provider_id == provider && g.has(Access::Read))
    }

    /// Registries of `provider` the user may list: `None` means all of them.
    #[must_use]
    pub fn visible_registries(&self, provider: &str) -> Option<Vec<String>> {
        if self.allows(provider, None, Access::Read) {
            return None;
        }
        Some(
            self.grants
                .iter()
                .filter(|g| g.provider_id == provider && g.has(Access::Read))
                .filter_map(|g| g.registry_id.clone())
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grant(registry: Option<&str>, read: bool, write: bool, delete: bool) -> Grant {
        Grant {
            provider_id: "p".into(),
            registry_id: registry.map(Into::into),
            read,
            write,
            delete,
        }
        .normalized()
    }

    #[test]
    fn provider_wide_grants_cover_every_registry() {
        let p = Permissions {
            admin: false,
            grants: vec![grant(None, true, true, false)],
        };
        assert!(p.allows("p", Some("any"), Access::Write));
        assert!(p.allows("p", None, Access::Write), "may create registries");
        assert!(!p.allows("p", Some("any"), Access::Delete));
        assert!(!p.allows("other", Some("any"), Access::Read));
        assert_eq!(p.visible_registries("p"), None);
    }

    #[test]
    fn registry_grants_stay_on_their_registry() {
        let p = Permissions {
            admin: false,
            grants: vec![grant(Some("r1"), false, false, true)],
        };
        assert!(
            p.allows("p", Some("r1"), Access::Read),
            "delete implies read"
        );
        assert!(p.allows("p", Some("r1"), Access::Delete));
        assert!(!p.allows("p", Some("r2"), Access::Read));
        assert!(!p.allows("p", None, Access::Read), "not provider-wide");
        assert!(p.sees_provider("p"));
        assert_eq!(p.visible_registries("p"), Some(vec!["r1".to_owned()]));
    }

    #[test]
    fn grants_add_up_and_admins_pass() {
        let p = Permissions {
            admin: false,
            grants: vec![
                grant(None, true, false, false),
                grant(Some("r1"), false, true, true),
            ],
        };
        assert!(p.allows("p", Some("r1"), Access::Delete));
        assert!(!p.allows("p", Some("r2"), Access::Write));
        assert!(Permissions::admin().allows("x", None, Access::Delete));
        let none = Permissions {
            admin: false,
            grants: vec![],
        };
        assert!(!none.sees_provider("p"));
    }
}
