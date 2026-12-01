//! State shared by every handler.

use std::sync::Arc;

use domain::VultrConfig;
use storage::Store;
use vultr::oauth::{self, Discovery};
use vultr::RateLimiter;

/// Cheap to clone; everything inside is reference-counted.
#[derive(Debug, Clone)]
pub struct AppState {
    /// Persistence.
    pub store: Store,
    /// JWT HMAC secret.
    pub jwt_secret: Arc<str>,
    /// JWT lifetime in seconds.
    pub access_expiration: i64,
    /// Vultr endpoints and OAuth2 redirect.
    pub vultr: Arc<VultrConfig>,
    /// Outbound HTTP client, shared for connection reuse.
    pub http: reqwest::Client,
    /// Spaces all Vultr calls from this process.
    pub vultr_limiter: Arc<RateLimiter>,
    /// Built SPA directory, when the server also serves the UI.
    pub web_dir: Option<String>,
    /// Serialises OAuth2 token refreshes so a rotated refresh token is used once.
    pub refresh_lock: Arc<tokio::sync::Mutex<()>>,
    /// The OIDC provider's endpoints, fetched on first use.
    oauth_endpoints: Arc<tokio::sync::OnceCell<Discovery>>,
    /// Docker Hub API base.
    pub dockerhub_base: Arc<str>,
    /// Docker Hub session tokens, reused across requests.
    pub dockerhub_tokens: Arc<dockerhub::TokenCache>,
    /// Failed-login throttling, per username.
    pub login_throttle: Arc<crate::auth::LoginThrottle>,
    /// Tokens and manifest details for self-hosted (OCI, zot) registries.
    pub oci_cache: Arc<oci::OciCache>,
    /// Proxies whose headers name the client on the audit trail.
    pub trusted_proxies: Arc<crate::TrustedProxies>,
}

impl AppState {
    /// Build the state. The HTTP client has a 30 second timeout.
    ///
    /// # Errors
    ///
    /// Returns an error if the TLS backend cannot be initialised.
    pub fn new(
        store: Store,
        jwt_secret: &str,
        access_expiration: i64,
        vultr: VultrConfig,
        web_dir: Option<String>,
    ) -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .user_agent(concat!("registry-manager/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self {
            store,
            jwt_secret: Arc::from(jwt_secret),
            access_expiration,
            vultr: Arc::new(vultr),
            http,
            vultr_limiter: Arc::new(RateLimiter::default()),
            web_dir,
            refresh_lock: Arc::new(tokio::sync::Mutex::new(())),
            oauth_endpoints: Arc::default(),
            dockerhub_base: Arc::from(dockerhub::DEFAULT_API_BASE),
            dockerhub_tokens: Arc::default(),
            login_throttle: Arc::default(),
            oci_cache: Arc::default(),
            trusted_proxies: Arc::default(),
        })
    }

    /// Believe the client address headers set by these proxies.
    #[must_use]
    pub fn with_trusted_proxies(mut self, proxies: crate::TrustedProxies) -> Self {
        self.trusted_proxies = Arc::new(proxies);
        self
    }

    /// Point Docker Hub calls at another base (configuration or a test mock).
    #[must_use]
    pub fn with_dockerhub_base(mut self, base: &str) -> Self {
        self.dockerhub_base = Arc::from(base);
        self
    }

    /// The consent and token endpoints of the configured OIDC provider. A
    /// failed lookup is not cached, so the next login tries again.
    ///
    /// # Errors
    ///
    /// Returns the discovery error, for example `NotFound` for a wrong
    /// provider id.
    pub async fn oauth_endpoints(&self, provider_id: &str) -> registry::RegistryResult<&Discovery> {
        self.oauth_endpoints
            .get_or_try_init(|| oauth::discover(&self.http, &self.vultr.api_base, provider_id))
            .await
    }
}
