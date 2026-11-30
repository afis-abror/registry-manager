//! Turn a stored provider into a live [`RegistryProvider`] client.

use domain::{AuthMethod, ProviderKind};
use registry::{RegistryError, RegistryProvider};
use storage::ProviderCredentials;
use vultr::oauth::{self, OAuthClient};
use vultr::VultrClient;

use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

/// Refresh an access token this many seconds before it expires.
const REFRESH_MARGIN_SECS: i64 = 60;

/// A provider client plus what is needed to refresh it.
pub(crate) struct Connection {
    provider_id: String,
    creds: ProviderCredentials,
    client: Box<dyn RegistryProvider>,
}

impl Connection {
    /// Load credentials, refresh an expiring OAuth2 token, and build the client.
    pub(crate) async fn open(state: &AppState, provider_id: &str) -> ApiResult<Self> {
        let mut creds = state.store.credentials(provider_id).await?;
        let expiring = creds
            .token_expires_at
            .is_some_and(|t| t - chrono::Utc::now().timestamp() < REFRESH_MARGIN_SECS);
        if creds.auth_method == AuthMethod::Oauth2 && expiring && creds.refresh_token.is_some() {
            creds = refresh(state, provider_id, &creds).await?;
        }
        Self::build(state, provider_id, creds)
    }

    /// Build a client from credentials that are already current.
    pub(crate) fn build(
        state: &AppState,
        provider_id: &str,
        creds: ProviderCredentials,
    ) -> ApiResult<Self> {
        if creds.kind.takes_endpoint() {
            let client = oci_client(state, &creds, creds.bearer.clone())?;
            return Ok(Self {
                provider_id: provider_id.to_owned(),
                creds,
                client: Box::new(client),
            });
        }
        let bearer = creds.bearer.clone().ok_or_else(|| {
            ApiError::Conflict(match creds.auth_method {
                AuthMethod::ApiKey | AuthMethod::Anonymous => "provider has no API key".into(),
                AuthMethod::Oauth2 => "provider is not connected; finish the OAuth2 login".into(),
            })
        })?;
        let client: Box<dyn RegistryProvider> = match creds.kind {
            ProviderKind::Vultr => Box::new(VultrClient::new(
                state.http.clone(),
                &state.vultr.api_base,
                bearer,
                state.vultr_limiter.clone(),
            )?),
            ProviderKind::DockerHub => Box::new(dockerhub::DockerHubClient::new(
                state.http.clone(),
                &state.dockerhub_base,
                creds.account.as_deref().unwrap_or_default(),
                bearer,
                &creds.namespaces,
                state.dockerhub_tokens.clone(),
            )?),
            #[allow(unreachable_patterns, reason = "ProviderKind is non_exhaustive")]
            _ => return Err(ApiError::BadRequest("unsupported provider kind".into())),
        };
        Ok(Self {
            provider_id: provider_id.to_owned(),
            creds,
            client,
        })
    }

    pub(crate) fn provider(&self) -> &dyn RegistryProvider {
        self.client.as_ref()
    }

    /// Whether a 401 from the provider is worth one refresh and retry.
    pub(crate) fn can_refresh(&self) -> bool {
        self.creds.auth_method == AuthMethod::Oauth2 && self.creds.refresh_token.is_some()
    }

    /// Refresh the token and rebuild the client.
    pub(crate) async fn refreshed(self, state: &AppState) -> ApiResult<Self> {
        let creds = refresh(state, &self.provider_id, &self.creds).await?;
        Self::build(state, &self.provider_id, creds)
    }
}

/// A client for a self-hosted registry. Anonymous providers send no
/// credentials; the others log in as `account` with the stored secret.
pub(crate) fn oci_client(
    state: &AppState,
    creds: &ProviderCredentials,
    secret: Option<String>,
) -> ApiResult<oci::OciClient> {
    let endpoint = creds
        .endpoint
        .as_deref()
        .ok_or_else(|| ApiError::Conflict("provider has no endpoint".into()))?;
    let flavor = if creds.kind == ProviderKind::Zot {
        oci::Flavor::Zot
    } else {
        oci::Flavor::Generic
    };
    let (username, password) = match creds.auth_method {
        AuthMethod::Anonymous => (None, None),
        _ => (creds.account.as_deref(), secret),
    };
    Ok(oci::OciClient::new(
        state.http.clone(),
        endpoint,
        username,
        password,
        flavor,
        state.oci_cache.clone(),
    )?)
}

/// Run `$body` with `$p: &dyn RegistryProvider`; on a provider 401 with a
/// refreshable OAuth2 token, refresh once and run it again.
macro_rules! with_provider {
    ($state:expr, $provider_id:expr, |$p:ident| $body:expr) => {{
        let conn = $crate::connect::Connection::open(&$state, &$provider_id).await?;
        let first = {
            let $p = conn.provider();
            $body.await
        };
        match first {
            Err(::registry::RegistryError::Unauthorized(_)) if conn.can_refresh() => {
                let conn = conn.refreshed(&$state).await?;
                let $p = conn.provider();
                $body.await.map_err($crate::error::ApiError::from)
            }
            other => other.map_err($crate::error::ApiError::from),
        }
    }};
}
pub(crate) use with_provider;

/// Exchange the refresh token. If another request refreshed while we waited
/// for the lock, use its token instead of spending ours.
async fn refresh(
    state: &AppState,
    provider_id: &str,
    stale: &ProviderCredentials,
) -> ApiResult<ProviderCredentials> {
    let _guard = state.refresh_lock.lock().await;
    let current = state.store.credentials(provider_id).await?;
    if current.bearer != stale.bearer && current.bearer.is_some() {
        return Ok(current);
    }
    let (Some(app), Some(refresh_token)) =
        (state.vultr.oauth_app(), current.refresh_token.as_deref())
    else {
        return Err(ApiError::ProviderAuth(
            "OAuth2 session cannot be refreshed; connect the provider again".into(),
        ));
    };
    let client = OAuthClient {
        id: app.client_id,
        secret: app.client_secret,
    };
    let endpoints = state.oauth_endpoints(app.provider_id).await?;
    match oauth::refresh(
        &state.http,
        &endpoints.token_endpoint,
        client,
        refresh_token,
    )
    .await
    {
        Ok(tokens) => {
            let expires_at = tokens
                .expires_in
                .map(|s| chrono::Utc::now().timestamp() + s);
            state
                .store
                .save_tokens(
                    provider_id,
                    &tokens.access_token,
                    tokens.refresh_token.as_deref(),
                    expires_at,
                )
                .await?;
            Ok(state.store.credentials(provider_id).await?)
        }
        Err(RegistryError::Unauthorized(msg)) => {
            tracing::warn!(%provider_id, "oauth refresh rejected, clearing tokens");
            state.store.clear_tokens(provider_id).await?;
            Err(ApiError::ProviderAuth(format!(
                "OAuth2 session expired ({msg}); connect the provider again"
            )))
        }
        Err(e) => Err(e.into()),
    }
}
