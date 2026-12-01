//! Application configuration, loaded with figment from `REGISTRY_*` environment
//! variables (`__` separates nested sections) and an optional `registry.toml`.

use serde::Deserialize;

use crate::Error;

/// Vultr API base URL.
pub const DEFAULT_VULTR_API_BASE: &str = "https://api.vultr.com";

/// Root configuration.
#[derive(Debug, Clone, Deserialize)]
pub struct AppConfig {
    /// HTTP binding.
    #[serde(default)]
    pub server: ServerConfig,
    /// PostgreSQL connection.
    pub database: DatabaseConfig,
    /// JWT signing for UI sessions.
    pub jwt: JwtConfig,
    /// Base64 of a 32-byte key used to encrypt provider secrets at rest.
    pub secret_key: String,
    /// Vultr endpoints and OAuth2 redirect.
    #[serde(default)]
    pub vultr: VultrConfig,
    /// Docker Hub endpoint.
    #[serde(default)]
    pub dockerhub: DockerHubConfig,
    /// Directory of the built SPA. When set, the server also serves the UI.
    #[serde(default)]
    pub web_dir: Option<String>,
    /// How long the audit trail is kept.
    #[serde(default)]
    pub audit: AuditConfig,
}

/// Audit trail retention.
#[derive(Debug, Clone, Deserialize)]
pub struct AuditConfig {
    /// Entries older than this many days are deleted once a day. 0 keeps
    /// them forever.
    #[serde(default = "default_audit_retention_days")]
    pub retention_days: u32,
}

fn default_audit_retention_days() -> u32 {
    365
}

impl Default for AuditConfig {
    fn default() -> Self {
        Self {
            retention_days: default_audit_retention_days(),
        }
    }
}

/// Docker Hub API base; overridable for tests.
#[derive(Debug, Clone, Deserialize)]
pub struct DockerHubConfig {
    /// Hub API base URL.
    #[serde(default = "default_dockerhub_api_base")]
    pub api_base: String,
}

fn default_dockerhub_api_base() -> String {
    "https://hub.docker.com".to_owned()
}

impl Default for DockerHubConfig {
    fn default() -> Self {
        Self {
            api_base: default_dockerhub_api_base(),
        }
    }
}

/// HTTP binding.
#[derive(Debug, Clone, Deserialize)]
pub struct ServerConfig {
    /// Interface to bind.
    #[serde(default = "default_host")]
    pub host: String,
    /// TCP port.
    #[serde(default = "default_port")]
    pub port: u16,
    /// Reverse proxies whose `X-Real-IP` / `X-Forwarded-For` name the client
    /// on the audit trail: IP addresses or CIDRs, separated by commas. Loopback
    /// is always trusted. In Kubernetes this is the pod CIDR the ingress or
    /// gateway pods run in.
    #[serde(default)]
    pub trusted_proxies: String,
}

fn default_host() -> String {
    "0.0.0.0".to_owned()
}

fn default_port() -> u16 {
    7790
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: default_host(),
            port: default_port(),
            trusted_proxies: String::new(),
        }
    }
}

/// PostgreSQL connection.
#[derive(Debug, Clone, Deserialize)]
pub struct DatabaseConfig {
    /// `postgres://user:pass@host:port/db`.
    pub url: String,
    /// Pool size.
    #[serde(default = "default_max_connections")]
    pub max_connections: u32,
}

fn default_max_connections() -> u32 {
    10
}

/// JWT settings.
#[derive(Debug, Clone, Deserialize)]
pub struct JwtConfig {
    /// HMAC signing secret.
    pub secret: String,
    /// Access token lifetime in seconds.
    #[serde(default = "default_access_expiration")]
    pub access_expiration: i64,
}

fn default_access_expiration() -> i64 {
    7 * 24 * 3600
}

/// Vultr API base and the OAuth2 application. The authorize and token
/// endpoints are not configured: they come from the OIDC provider's discovery
/// document.
#[derive(Clone, Deserialize)]
pub struct VultrConfig {
    /// REST API base URL.
    #[serde(default = "default_vultr_api_base")]
    pub api_base: String,
    /// Client id of the Vultr OAuth application this server is registered as.
    /// Empty disables OAuth2 providers.
    #[serde(default)]
    pub oauth_client_id: String,
    /// Client secret of that application.
    #[serde(default)]
    pub oauth_client_secret: String,
    /// OIDC provider the application is linked to (`oidc_provider_id`).
    #[serde(default)]
    pub oauth_provider_id: String,
    /// Callback URLs registered on the Vultr OAuth application, separated by
    /// commas, one per domain the UI is served from. Each points at the SPA's
    /// `/oauth/callback` route; a login uses the one on the browser's domain.
    #[serde(default = "default_redirect_uri")]
    pub oauth_redirect_uri: String,
    /// Space-separated scopes; omitted from the request when empty.
    #[serde(default)]
    pub oauth_scope: String,
}

fn default_vultr_api_base() -> String {
    DEFAULT_VULTR_API_BASE.to_owned()
}

fn default_redirect_uri() -> String {
    "http://localhost:8080/oauth/callback".to_owned()
}

impl Default for VultrConfig {
    fn default() -> Self {
        Self {
            api_base: default_vultr_api_base(),
            oauth_client_id: String::new(),
            oauth_client_secret: String::new(),
            oauth_provider_id: String::new(),
            oauth_redirect_uri: default_redirect_uri(),
            oauth_scope: String::new(),
        }
    }
}

/// The Vultr OAuth application, when fully configured.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct OAuthApp<'a> {
    /// Client id.
    pub client_id: &'a str,
    /// Client secret.
    pub client_secret: &'a str,
    /// OIDC provider id.
    pub provider_id: &'a str,
}

impl std::fmt::Debug for OAuthApp<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OAuthApp")
            .field("client_id", &self.client_id)
            .field("provider_id", &self.provider_id)
            .finish_non_exhaustive()
    }
}

impl VultrConfig {
    /// The OAuth application, or `None` when any of its three values is unset.
    pub fn oauth_app(&self) -> Option<OAuthApp<'_>> {
        let client_id = self.oauth_client_id.trim();
        let client_secret = self.oauth_client_secret.trim();
        let provider_id = self.oauth_provider_id.trim();
        (!client_id.is_empty() && !client_secret.is_empty() && !provider_id.is_empty()).then_some(
            OAuthApp {
                client_id,
                client_secret,
                provider_id,
            },
        )
    }
}

impl VultrConfig {
    /// Every configured callback URL, in order.
    pub fn redirect_uris(&self) -> impl Iterator<Item = &str> {
        self.oauth_redirect_uri
            .split([',', ' ', '\n', '\t'])
            .map(str::trim)
            .filter(|u| !u.is_empty())
    }

    /// The callback URL for a browser on `origin` (`scheme://host[:port]`, as
    /// in the `Origin` header). Without an origin, the only configured URL
    /// when there is exactly one. `None` when no configured URL matches, so a
    /// login never sends the user to a domain they did not start from.
    pub fn redirect_uri_for(&self, origin: Option<&str>) -> Option<&str> {
        match origin.map(|o| o.trim().trim_end_matches('/')) {
            Some(origin) if !origin.is_empty() => self.redirect_uris().find(|uri| {
                uri.get(..origin.len())
                    .is_some_and(|head| head.eq_ignore_ascii_case(origin))
                    && uri[origin.len()..].starts_with('/')
            }),
            _ => {
                let mut all = self.redirect_uris();
                let first = all.next();
                all.next().is_none().then_some(first).flatten()
            }
        }
    }
}

impl std::fmt::Debug for VultrConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VultrConfig")
            .field("api_base", &self.api_base)
            .field("oauth_client_id", &self.oauth_client_id)
            .field(
                "oauth_client_secret_set",
                &!self.oauth_client_secret.is_empty(),
            )
            .field("oauth_provider_id", &self.oauth_provider_id)
            .field("oauth_redirect_uri", &self.oauth_redirect_uri)
            .field("oauth_scope", &self.oauth_scope)
            .finish()
    }
}

impl AppConfig {
    /// Load from `registry.toml` (optional) overlaid with `REGISTRY_*` env vars.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Config`] when a required value is missing or malformed.
    pub fn load() -> Result<Self, Error> {
        use figment::providers::{Env, Format, Toml};
        use figment::Figment;

        // Short names kept in the git-ignored `.env`; the prefixed variables
        // win over them.
        let secret_file = Env::raw()
            .only(&[
                "VULTR_CLIENT_ID",
                "VULTR_CLIENT_SECRET",
                "VULTR_OIDC_PROVIDER",
            ])
            .map(|key| {
                if key == "VULTR_CLIENT_ID" {
                    "vultr.oauth_client_id".into()
                } else if key == "VULTR_CLIENT_SECRET" {
                    "vultr.oauth_client_secret".into()
                } else {
                    "vultr.oauth_provider_id".into()
                }
            });
        Figment::new()
            .merge(Toml::file("registry.toml"))
            .merge(secret_file)
            .merge(Env::prefixed("REGISTRY_").split("__"))
            .extract()
            .map_err(|e| Error::Config(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(
        clippy::result_large_err,
        reason = "figment::Jail fixes the closure's error type"
    )]
    fn secret_file_names_fill_the_oauth_client() {
        figment::Jail::expect_with(|jail| {
            jail.set_env("REGISTRY_DATABASE__URL", "postgres://x");
            jail.set_env("REGISTRY_SECRET_KEY", "k");
            jail.set_env("REGISTRY_JWT__SECRET", "j");
            jail.set_env("VULTR_CLIENT_ID", "from-secret-file");
            jail.set_env("VULTR_CLIENT_SECRET", "s3");
            jail.set_env("VULTR_OIDC_PROVIDER", "oidc-1");
            let config = AppConfig::load().map_err(|e| e.to_string())?;
            let app = config.vultr.oauth_app().ok_or("app not configured")?;
            assert_eq!(
                (app.client_id, app.client_secret, app.provider_id),
                ("from-secret-file", "s3", "oidc-1")
            );
            assert!(!format!("{:?}", config.vultr).contains("s3"));
            assert!(!format!("{app:?}").contains("s3"));

            jail.set_env("REGISTRY_VULTR__OAUTH_CLIENT_ID", "prefixed");
            let config = AppConfig::load().map_err(|e| e.to_string())?;
            let app = config.vultr.oauth_app().ok_or("app not configured")?;
            assert_eq!(app.client_id, "prefixed");
            Ok(())
        });
    }

    #[test]
    #[allow(
        clippy::result_large_err,
        reason = "figment::Jail fixes the closure's error type"
    )]
    fn trusted_proxies_read_from_the_environment_as_text() {
        figment::Jail::expect_with(|jail| {
            jail.set_env("REGISTRY_DATABASE__URL", "postgres://x");
            jail.set_env("REGISTRY_SECRET_KEY", "k");
            jail.set_env("REGISTRY_JWT__SECRET", "j");
            let config = AppConfig::load().map_err(|e| e.to_string())?;
            assert_eq!(config.server.trusted_proxies, "");
            for value in ["10.0.3.11", "192.168.0.0/16, 10.96.0.0/12"] {
                jail.set_env("REGISTRY_SERVER__TRUSTED_PROXIES", value);
                let config = AppConfig::load().map_err(|e| e.to_string())?;
                assert_eq!(config.server.trusted_proxies, value);
            }
            Ok(())
        });
    }

    #[test]
    fn the_callback_follows_the_browser_domain() {
        let vultr = VultrConfig {
            oauth_redirect_uri:
                "https://a.example.com/oauth/callback, https://b.example.org:8443/oauth/callback"
                    .into(),
            ..VultrConfig::default()
        };
        assert_eq!(
            vultr.redirect_uri_for(Some("https://b.example.org:8443")),
            Some("https://b.example.org:8443/oauth/callback")
        );
        assert_eq!(
            vultr.redirect_uri_for(Some("HTTPS://A.example.com/")),
            Some("https://a.example.com/oauth/callback")
        );
        // A prefix of the host is not the same origin.
        assert_eq!(vultr.redirect_uri_for(Some("https://a.example.co")), None);
        assert_eq!(vultr.redirect_uri_for(Some("https://evil.example")), None);
        // Two choices and no origin: refuse to guess.
        assert_eq!(vultr.redirect_uri_for(None), None);

        let single = VultrConfig::default();
        assert_eq!(
            single.redirect_uri_for(None),
            Some("http://localhost:8080/oauth/callback")
        );
    }

    #[test]
    fn oauth_is_off_until_all_three_values_are_set() {
        let mut vultr = VultrConfig::default();
        assert_eq!(vultr.oauth_app(), None);
        vultr.oauth_client_id = "id".into();
        vultr.oauth_client_secret = "secret".into();
        assert_eq!(vultr.oauth_app(), None);
        vultr.oauth_provider_id = "oidc".into();
        assert!(vultr.oauth_app().is_some());
    }
}
