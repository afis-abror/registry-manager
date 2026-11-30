//! Registry provider connections configured by the user.

use serde::{Deserialize, Serialize};

use crate::Error;

/// Which registry service a provider talks to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ProviderKind {
    /// Vultr Container Registry.
    Vultr,
    /// Docker Hub.
    DockerHub,
}

impl ProviderKind {
    /// Every kind this build supports, in the order the UI lists them.
    pub const ALL: &'static [Self] = &[Self::Vultr, Self::DockerHub];

    /// Product name, for lists and cards.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Vultr => "Vultr Container Registry",
            Self::DockerHub => "Docker Hub",
        }
    }

    /// Short name, the default name of a new provider.
    #[must_use]
    pub fn short_name(self) -> &'static str {
        match self {
            Self::Vultr => "Vultr",
            Self::DockerHub => "Docker Hub",
        }
    }

    /// Authentication methods the kind accepts.
    #[must_use]
    pub fn auth_methods(self) -> &'static [AuthMethod] {
        match self {
            Self::Vultr => &[AuthMethod::ApiKey, AuthMethod::Oauth2],
            Self::DockerHub => &[AuthMethod::ApiKey],
        }
    }

    /// What the UI calls the `api_key` secret.
    #[must_use]
    pub fn secret_label(self) -> &'static str {
        match self {
            Self::Vultr => "API key",
            Self::DockerHub => "Personal access token",
        }
    }

    /// The account name the secret belongs to, when the API needs one to
    /// log in (Docker Hub exchanges username + token for a session).
    #[must_use]
    pub fn account_label(self) -> Option<&'static str> {
        match self {
            Self::Vultr => None,
            Self::DockerHub => Some("Docker ID"),
        }
    }

    /// Whether the user lists extra namespaces (organizations) to browse,
    /// because the API cannot list them.
    #[must_use]
    pub fn takes_namespaces(self) -> bool {
        matches!(self, Self::DockerHub)
    }

    /// The value stored in `providers.kind`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Vultr => "vultr",
            Self::DockerHub => "docker_hub",
        }
    }
}

impl std::str::FromStr for ProviderKind {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "vultr" => Ok(Self::Vultr),
            "docker_hub" => Ok(Self::DockerHub),
            other => Err(Error::Validation(format!(
                "unknown provider kind `{other}`"
            ))),
        }
    }
}

/// How the server authenticates against the provider API.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMethod {
    /// A long-lived personal API key.
    ApiKey,
    /// An OAuth2 access token obtained through the authorization code flow.
    Oauth2,
}

impl AuthMethod {
    /// The value stored in `providers.auth_method`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ApiKey => "api_key",
            Self::Oauth2 => "oauth2",
        }
    }
}

impl std::str::FromStr for AuthMethod {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "api_key" => Ok(Self::ApiKey),
            "oauth2" => Ok(Self::Oauth2),
            other => Err(Error::Validation(format!("unknown auth method `{other}`"))),
        }
    }
}

/// A provider as the UI sees it. Secrets never leave the server; the view
/// only says whether one is stored and shows its last four characters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Provider {
    /// Primary key (UUID string).
    pub id: String,
    /// Display name.
    pub name: String,
    /// Registry service.
    pub kind: ProviderKind,
    /// Authentication method.
    pub auth_method: AuthMethod,
    /// Account the secret belongs to (Docker Hub username), when the kind
    /// needs one. Not secret.
    pub account: Option<String>,
    /// Extra namespaces (organizations) to browse besides the account's own.
    pub namespaces: Vec<String>,
    /// Whether an API key or access token is stored.
    pub connected: bool,
    /// Last four characters of the API key, for `api_key` providers.
    pub secret_hint: Option<String>,
    /// Access token expiry (epoch seconds), for `oauth2` providers.
    pub token_expires_at: Option<i64>,
    /// Creation time (epoch millis).
    pub created_at: i64,
    /// Last update (epoch millis).
    pub updated_at: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_and_method_round_trip_through_db_strings() {
        assert_eq!(
            "vultr".parse::<ProviderKind>().ok(),
            Some(ProviderKind::Vultr)
        );
        for m in [AuthMethod::ApiKey, AuthMethod::Oauth2] {
            assert_eq!(m.as_str().parse::<AuthMethod>().ok(), Some(m));
        }
        assert!("ghcr".parse::<ProviderKind>().is_err());
    }

    #[test]
    fn every_kind_round_trips_and_accepts_an_auth_method() {
        for kind in ProviderKind::ALL {
            assert_eq!(kind.as_str().parse::<ProviderKind>().ok(), Some(*kind));
            assert!(!kind.auth_methods().is_empty());
            assert!(!kind.label().is_empty());
        }
    }
}
