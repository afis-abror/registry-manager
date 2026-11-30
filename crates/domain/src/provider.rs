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
    /// Any registry speaking the OCI Distribution API (CNCF Distribution,
    /// `registry:2`, Harbor, GitLab, ...), browsed through `/v2/`.
    Oci,
    /// zot: an OCI registry whose search extension lists repositories and
    /// images with times, sizes, and platforms in one query.
    Zot,
}

impl ProviderKind {
    /// Every kind this build supports, in the order the UI lists them.
    pub const ALL: &'static [Self] = &[Self::Vultr, Self::DockerHub, Self::Zot, Self::Oci];

    /// Product name, for lists and cards.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Vultr => "Vultr Container Registry",
            Self::DockerHub => "Docker Hub",
            Self::Oci => "OCI registry",
            Self::Zot => "zot",
        }
    }

    /// Short name, the default name of a new provider.
    #[must_use]
    pub fn short_name(self) -> &'static str {
        match self {
            Self::Vultr => "Vultr",
            Self::DockerHub => "Docker Hub",
            Self::Oci => "Registry",
            Self::Zot => "zot",
        }
    }

    /// Authentication methods the kind accepts.
    #[must_use]
    pub fn auth_methods(self) -> &'static [AuthMethod] {
        match self {
            Self::Vultr => &[AuthMethod::ApiKey, AuthMethod::Oauth2],
            Self::DockerHub => &[AuthMethod::ApiKey],
            Self::Oci | Self::Zot => &[AuthMethod::ApiKey, AuthMethod::Anonymous],
        }
    }

    /// What the UI calls `method` for this kind.
    #[must_use]
    pub fn method_label(self, method: AuthMethod) -> &'static str {
        match (self, method) {
            (Self::Oci | Self::Zot, AuthMethod::ApiKey) => "Username + password",
            (Self::DockerHub, AuthMethod::ApiKey) => "Access token",
            (_, AuthMethod::ApiKey) => "API key",
            (_, AuthMethod::Oauth2) => "OAuth2",
            (_, AuthMethod::Anonymous) => "Anonymous",
        }
    }

    /// What the UI calls the `api_key` secret.
    #[must_use]
    pub fn secret_label(self) -> &'static str {
        match self {
            Self::Vultr => "API key",
            Self::DockerHub => "Personal access token",
            Self::Oci | Self::Zot => "Password or token",
        }
    }

    /// The account name the secret belongs to, when the API needs one to
    /// log in (Docker Hub exchanges username + token for a session).
    #[must_use]
    pub fn account_label(self) -> Option<&'static str> {
        match self {
            Self::Vultr => None,
            Self::DockerHub => Some("Docker ID"),
            Self::Oci | Self::Zot => Some("Username"),
        }
    }

    /// Whether the user lists extra namespaces (organizations) to browse,
    /// because the API cannot list them.
    #[must_use]
    pub fn takes_namespaces(self) -> bool {
        matches!(self, Self::DockerHub)
    }

    /// Whether the user gives the registry's URL, because the service is not
    /// at one fixed address.
    #[must_use]
    pub fn takes_endpoint(self) -> bool {
        matches!(self, Self::Oci | Self::Zot)
    }

    /// The value stored in `providers.kind`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Vultr => "vultr",
            Self::DockerHub => "docker_hub",
            Self::Oci => "oci",
            Self::Zot => "zot",
        }
    }
}

impl std::str::FromStr for ProviderKind {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "vultr" => Ok(Self::Vultr),
            "docker_hub" => Ok(Self::DockerHub),
            "oci" => Ok(Self::Oci),
            "zot" => Ok(Self::Zot),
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
    /// No credentials: a registry that allows anonymous reads.
    Anonymous,
}

impl AuthMethod {
    /// The value stored in `providers.auth_method`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ApiKey => "api_key",
            Self::Oauth2 => "oauth2",
            Self::Anonymous => "anonymous",
        }
    }
}

impl std::str::FromStr for AuthMethod {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "api_key" => Ok(Self::ApiKey),
            "oauth2" => Ok(Self::Oauth2),
            "anonymous" => Ok(Self::Anonymous),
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
    /// Registry URL, for kinds that take one (`https://registry.example.com`).
    pub endpoint: Option<String>,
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
        for m in [
            AuthMethod::ApiKey,
            AuthMethod::Oauth2,
            AuthMethod::Anonymous,
        ] {
            assert_eq!(m.as_str().parse::<AuthMethod>().ok(), Some(m));
        }
        assert!("ghcr".parse::<ProviderKind>().is_err());
        assert_eq!("zot".parse::<ProviderKind>().ok(), Some(ProviderKind::Zot));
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
