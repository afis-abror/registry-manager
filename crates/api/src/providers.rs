//! Provider CRUD, connection test, and the OAuth2 login flow.

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::Extension;
use axum::Json;
use domain::{AuthMethod, OAuthApp, Permissions, Provider, ProviderKind};
use registry::{Capabilities, RegistryProvider};
use serde::{Deserialize, Serialize};
use storage::{ProviderAuth, ProviderProfile};
use vultr::oauth::{self, AuthorizeRequest, OAuthClient, Pkce};
use vultr::VultrClient;

use crate::audit::AuditNote;
use crate::auth::AuthUser;
use crate::connect::with_provider;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

/// A pending OAuth2 login is valid for ten minutes.
const OAUTH_STATE_TTL_SECS: i64 = 600;

/// A provider plus what its kind supports.
#[derive(Debug, Serialize)]
pub struct ProviderView {
    /// Stored provider (no secrets).
    #[serde(flatten)]
    pub provider: Provider,
    /// Product name of the kind, for display.
    pub kind_label: &'static str,
    /// What the UI calls the provider's auth method for its kind.
    pub auth_label: &'static str,
    /// Supported optional operations.
    pub capabilities: Capabilities,
}

fn capabilities(kind: ProviderKind) -> Capabilities {
    match kind {
        ProviderKind::Vultr => vultr::CAPABILITIES,
        ProviderKind::DockerHub => dockerhub::CAPABILITIES,
        ProviderKind::Oci | ProviderKind::Zot => oci::CAPABILITIES,
        #[allow(unreachable_patterns, reason = "ProviderKind is non_exhaustive")]
        _ => Capabilities::default(),
    }
}

fn view(provider: Provider) -> ProviderView {
    ProviderView {
        capabilities: capabilities(provider.kind),
        kind_label: provider.kind.label(),
        auth_label: provider.kind.method_label(provider.auth_method),
        provider,
    }
}

/// One entry of `GET /api/provider-kinds`.
#[derive(Debug, Serialize)]
pub struct KindView {
    /// Value for `kind` when creating a provider.
    pub kind: ProviderKind,
    /// Product name.
    pub label: &'static str,
    /// Default name for a new provider.
    pub short_name: &'static str,
    /// What the API key is called for this kind.
    pub secret_label: &'static str,
    /// Label of the account field, when the kind needs one.
    pub account_label: Option<&'static str>,
    /// Whether extra namespaces (organizations) can be listed.
    pub takes_namespaces: bool,
    /// Whether the registry's URL is asked for (self-hosted kinds).
    pub takes_endpoint: bool,
    /// Methods the kind accepts, and whether this server can use each.
    pub auth_methods: Vec<AuthMethodView>,
}

/// An authentication method of a kind.
#[derive(Debug, Serialize)]
pub struct AuthMethodView {
    /// The method.
    pub method: AuthMethod,
    /// What the UI calls it for this kind.
    pub label: &'static str,
    /// False when the server lacks configuration for it.
    pub available: bool,
}

fn method_available(state: &AppState, kind: ProviderKind, method: AuthMethod) -> bool {
    match (kind, method) {
        (_, AuthMethod::ApiKey | AuthMethod::Anonymous) => true,
        (ProviderKind::Vultr, AuthMethod::Oauth2) => state.vultr.oauth_app().is_some(),
        #[allow(unreachable_patterns, reason = "ProviderKind is non_exhaustive")]
        _ => false,
    }
}

/// `GET /api/provider-kinds`: what can be added, for the add provider dialog.
pub async fn kinds(State(state): State<AppState>, _: AuthUser) -> Json<Vec<KindView>> {
    Json(
        ProviderKind::ALL
            .iter()
            .map(|&kind| KindView {
                kind,
                label: kind.label(),
                short_name: kind.short_name(),
                secret_label: kind.secret_label(),
                account_label: kind.account_label(),
                takes_namespaces: kind.takes_namespaces(),
                takes_endpoint: kind.takes_endpoint(),
                auth_methods: kind
                    .auth_methods()
                    .iter()
                    .map(|&method| AuthMethodView {
                        method,
                        label: kind.method_label(method),
                        available: method_available(&state, kind, method),
                    })
                    .collect(),
            })
            .collect(),
    )
}

/// Reject a method the kind does not take.
fn check_method(kind: ProviderKind, method: AuthMethod) -> ApiResult<()> {
    if kind.auth_methods().contains(&method) {
        Ok(())
    } else {
        Err(ApiError::BadRequest(format!(
            "{} does not support {}",
            kind.label(),
            method.as_str()
        )))
    }
}

/// Create or update body. Which secret fields are needed depends on
/// `auth_method`; omitted secrets on update keep the stored ones.
#[derive(Deserialize)]
pub struct ProviderInput {
    /// Display name.
    pub name: Option<String>,
    /// Registry service; required on create.
    pub kind: Option<ProviderKind>,
    /// Authentication method; required on create.
    pub auth_method: Option<AuthMethod>,
    /// API key, for `api_key`. `oauth2` takes nothing: the client is server
    /// configuration.
    pub api_key: Option<String>,
    /// Account the key belongs to, for kinds that need one (Docker Hub).
    pub account: Option<String>,
    /// Extra namespaces to browse, for kinds that take them.
    pub namespaces: Option<Vec<String>>,
    /// Registry URL, for self-hosted kinds.
    pub endpoint: Option<String>,
}

fn present(v: Option<&String>) -> Option<String> {
    v.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

impl ProviderInput {
    /// The credentials this body sets for a provider moving to `method`, if
    /// any.
    fn auth(&self, method: AuthMethod) -> Option<ProviderAuth> {
        match method {
            AuthMethod::ApiKey => {
                present(self.api_key.as_ref()).map(|api_key| ProviderAuth::ApiKey { api_key })
            }
            AuthMethod::Oauth2 => Some(ProviderAuth::Oauth2),
            AuthMethod::Anonymous => Some(ProviderAuth::Anonymous),
        }
    }
}

/// OAuth2 providers need the server's application; fail before storing one
/// that could never connect.
fn require_oauth_app(state: &AppState) -> ApiResult<OAuthApp<'_>> {
    state.vultr.oauth_app().ok_or_else(|| {
        ApiError::BadRequest(
            "OAuth2 is not configured on this server: set VULTR_CLIENT_ID, VULTR_CLIENT_SECRET, and VULTR_OIDC_PROVIDER".into(),
        )
    })
}

/// Check credentials against the provider before storing them: an API key
/// with the account it belongs to, or (`None`) anonymous access to a
/// self-hosted registry.
async fn verify_api_key(
    state: &AppState,
    kind: ProviderKind,
    api_key: Option<&str>,
    profile: &ProviderProfile,
) -> ApiResult<()> {
    if kind.takes_endpoint() {
        let creds = storage::ProviderCredentials {
            kind,
            auth_method: if api_key.is_some() {
                AuthMethod::ApiKey
            } else {
                AuthMethod::Anonymous
            },
            bearer: None,
            refresh_token: None,
            token_expires_at: None,
            account: profile.account.clone(),
            namespaces: Vec::new(),
            endpoint: profile.endpoint.clone(),
        };
        let client = crate::connect::oci_client(state, &creds, api_key.map(str::to_owned))?;
        return client.verify().await.map_err(|e| match e {
            registry::RegistryError::Unauthorized(_) => {
                ApiError::BadRequest(if api_key.is_some() {
                    "the registry rejected this username and password".into()
                } else {
                    "the registry needs a login; choose Username + password".into()
                })
            }
            registry::RegistryError::Transport(m) => {
                ApiError::BadRequest(format!("could not reach the registry: {m}"))
            }
            registry::RegistryError::NotFound(_) => ApiError::BadRequest(
                "no registry API at this address (GET /v2/ was not found)".into(),
            ),
            other => other.into(),
        });
    }
    let Some(api_key) = api_key else {
        return Ok(());
    };
    let client: Box<dyn RegistryProvider> = match kind {
        ProviderKind::Vultr => Box::new(VultrClient::new(
            state.http.clone(),
            &state.vultr.api_base,
            api_key,
            state.vultr_limiter.clone(),
        )?),
        ProviderKind::DockerHub => Box::new(dockerhub::DockerHubClient::new(
            state.http.clone(),
            &state.dockerhub_base,
            profile.account.as_deref().unwrap_or_default(),
            api_key,
            &profile.namespaces,
            state.dockerhub_tokens.clone(),
        )?),
        #[allow(unreachable_patterns, reason = "ProviderKind is non_exhaustive")]
        _ => return Ok(()),
    };
    client.verify().await.map_err(|e| match e {
        registry::RegistryError::Unauthorized(_) => ApiError::BadRequest(match kind {
            ProviderKind::Vultr => {
                "Vultr rejected this API key; check it and the API access IP allow-list".into()
            }
            _ => format!("{} rejected these credentials", kind.label()),
        }),
        other => other.into(),
    })
}

/// The account and namespaces a body sets, checked against what the kind
/// takes. `None` leaves the stored values alone on update.
fn profile_input(
    kind: ProviderKind,
    input: &ProviderInput,
    current: Option<&Provider>,
) -> ApiResult<Option<ProviderProfile>> {
    if input.account.is_none() && input.namespaces.is_none() && input.endpoint.is_none() {
        return Ok(None);
    }
    if !kind.takes_endpoint() && present(input.endpoint.as_ref()).is_some() {
        return Err(ApiError::BadRequest(format!(
            "{} takes no endpoint",
            kind.label()
        )));
    }
    if kind.account_label().is_none() && present(input.account.as_ref()).is_some() {
        return Err(ApiError::BadRequest(format!(
            "{} takes no account",
            kind.label()
        )));
    }
    if !kind.takes_namespaces() && input.namespaces.as_ref().is_some_and(|n| !n.is_empty()) {
        return Err(ApiError::BadRequest(format!(
            "{} takes no namespaces",
            kind.label()
        )));
    }
    let profile = ProviderProfile {
        account: input
            .account
            .clone()
            .or_else(|| current.and_then(|c| c.account.clone())),
        namespaces: input
            .namespaces
            .clone()
            .or_else(|| current.map(|c| c.namespaces.clone()))
            .unwrap_or_default(),
        endpoint: input
            .endpoint
            .clone()
            .or_else(|| current.and_then(|c| c.endpoint.clone())),
    }
    .normalized()?;
    Ok(Some(profile))
}

/// The account (for a key-based login) and endpoint a kind cannot work
/// without.
fn require_account(
    kind: ProviderKind,
    method: AuthMethod,
    profile: &ProviderProfile,
) -> ApiResult<()> {
    if kind.takes_endpoint() && profile.endpoint.is_none() {
        return Err(ApiError::BadRequest("endpoint is required".into()));
    }
    match kind.account_label() {
        Some(label) if method == AuthMethod::ApiKey && profile.account.is_none() => {
            Err(ApiError::BadRequest(format!("{label} is required")))
        }
        _ => Ok(()),
    }
}

/// `GET /api/providers`.
///
/// # Errors
///
/// Returns 500 on a storage failure.
pub async fn list(
    State(state): State<AppState>,
    Extension(perms): Extension<Permissions>,
) -> ApiResult<Json<Vec<ProviderView>>> {
    let providers = state.store.list_providers().await?;
    Ok(Json(
        providers
            .into_iter()
            .filter(|p| perms.sees_provider(&p.id))
            .map(view)
            .collect(),
    ))
}

/// `GET /api/providers/{id}`.
///
/// # Errors
///
/// Returns 404 for an unknown id.
pub async fn get(
    State(state): State<AppState>,
    _: AuthUser,
    Path(id): Path<String>,
) -> ApiResult<Json<ProviderView>> {
    Ok(Json(view(state.store.get_provider(&id).await?)))
}

/// `POST /api/providers`. An API key is verified with Vultr first.
///
/// # Errors
///
/// Returns 400 for missing fields or a rejected key.
pub async fn create(
    State(state): State<AppState>,
    _: AuthUser,
    Json(input): Json<ProviderInput>,
) -> ApiResult<(StatusCode, Extension<AuditNote>, Json<ProviderView>)> {
    let kind = input
        .kind
        .ok_or_else(|| ApiError::BadRequest("kind is required".into()))?;
    let method = input
        .auth_method
        .ok_or_else(|| ApiError::BadRequest("auth_method is required".into()))?;
    check_method(kind, method)?;
    let auth = input
        .auth(method)
        .ok_or_else(|| ApiError::BadRequest("api_key is required".into()))?;
    if method == AuthMethod::Oauth2 {
        require_oauth_app(&state)?;
    }
    let name = present(input.name.as_ref())
        .ok_or_else(|| ApiError::BadRequest("name is required".into()))?;
    let profile = profile_input(kind, &input, None)?.unwrap_or_default();
    require_account(kind, method, &profile)?;
    match &auth {
        ProviderAuth::ApiKey { api_key } => {
            verify_api_key(&state, kind, Some(api_key), &profile).await?;
        }
        ProviderAuth::Anonymous => verify_api_key(&state, kind, None, &profile).await?,
        ProviderAuth::Oauth2 => {}
    }
    let provider = state
        .store
        .create_provider(&name, kind, &profile, &auth)
        .await?;
    let note = AuditNote {
        provider_id: Some(provider.id.clone()),
        detail: Some(serde_json::json!({
            "kind": provider.kind,
            "auth_method": provider.auth_method,
        })),
        ..AuditNote::default()
    };
    Ok((StatusCode::CREATED, Extension(note), Json(view(provider))))
}

/// `PUT /api/providers/{id}`. Switching to `api_key` needs the key in the
/// same body; switching to `oauth2` drops the key and needs a new login.
///
/// # Errors
///
/// Returns 400 for inconsistent fields or a rejected key, 404 for an unknown id.
pub async fn update(
    State(state): State<AppState>,
    _: AuthUser,
    Path(id): Path<String>,
    Json(input): Json<ProviderInput>,
) -> ApiResult<(Extension<AuditNote>, Json<ProviderView>)> {
    let current = state.store.get_provider(&id).await?;
    let method = input.auth_method.unwrap_or(current.auth_method);
    check_method(current.kind, method)?;
    // An oauth2 provider staying oauth2 keeps its tokens.
    let auth = if method == AuthMethod::Oauth2 && current.auth_method == AuthMethod::Oauth2 {
        None
    } else {
        input.auth(method)
    };
    if method == AuthMethod::Oauth2 && auth.is_some() {
        require_oauth_app(&state)?;
    }
    if method != current.auth_method && auth.is_none() {
        return Err(ApiError::BadRequest(
            "switching auth method needs the new credentials".into(),
        ));
    }
    let profile = profile_input(current.kind, &input, Some(&current))?;
    if let Some(p) = &profile {
        require_account(current.kind, method, p)?;
    }
    // New credentials, or a new account or endpoint for the stored ones, are
    // checked first.
    let target_changed = profile
        .as_ref()
        .is_some_and(|p| p.account != current.account || p.endpoint != current.endpoint);
    let check = profile.clone().unwrap_or_else(|| ProviderProfile {
        account: current.account.clone(),
        namespaces: current.namespaces.clone(),
        endpoint: current.endpoint.clone(),
    });
    match &auth {
        Some(ProviderAuth::ApiKey { api_key }) => {
            verify_api_key(&state, current.kind, Some(api_key), &check).await?;
        }
        Some(ProviderAuth::Anonymous) => {
            verify_api_key(&state, current.kind, None, &check).await?;
        }
        _ if target_changed && current.auth_method == AuthMethod::ApiKey => {
            let key = state.store.credentials(&id).await?.bearer;
            verify_api_key(&state, current.kind, key.as_deref(), &check).await?;
        }
        _ if target_changed && current.auth_method == AuthMethod::Anonymous => {
            verify_api_key(&state, current.kind, None, &check).await?;
        }
        _ => {}
    }
    let provider = state
        .store
        .update_provider(&id, input.name.as_deref(), profile.as_ref(), auth.as_ref())
        .await?;
    // Says that credentials changed, never what they are.
    let note = AuditNote::detail(serde_json::json!({
        "renamed_to": (provider.name != current.name).then_some(&provider.name),
        "auth_method": provider.auth_method,
        "credentials_changed": auth.is_some(),
        "endpoint": provider.endpoint,
    }));
    Ok((Extension(note), Json(view(provider))))
}

/// `DELETE /api/providers/{id}`. Only the stored connection is removed;
/// nothing at the provider changes.
///
/// # Errors
///
/// Returns 404 for an unknown id.
pub async fn delete(
    State(state): State<AppState>,
    _: AuthUser,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    state.store.delete_provider(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/providers/{id}/test`.
///
/// # Errors
///
/// Returns 502 when the provider rejects the stored credentials.
pub async fn test(
    State(state): State<AppState>,
    _: AuthUser,
    Path(id): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    with_provider!(state, id, |p| p.verify())?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

/// `GET /api/oauth/config` query.
#[derive(Debug, Deserialize)]
pub struct OAuthConfigQuery {
    /// The browser's `location.origin`; a same-origin `GET` carries no
    /// `Origin` header.
    pub origin: Option<String>,
}

/// `GET /api/oauth/config`: whether OAuth2 is configured, the callback URL a
/// login from `origin` would use (`null` when that domain is not listed),
/// and every callback URL the Vultr application must list. Never includes
/// the client secret.
pub async fn oauth_config(
    State(state): State<AppState>,
    _: AuthUser,
    Query(q): Query<OAuthConfigQuery>,
) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "enabled": state.vultr.oauth_app().is_some(),
        "redirect_uri": state.vultr.redirect_uri_for(q.origin.as_deref()),
        "redirect_uris": state.vultr.redirect_uris().collect::<Vec<_>>(),
    }))
}

/// The callback URL on the domain the browser is using, from the `Origin`
/// header browsers attach to every `POST`.
fn redirect_uri_for_request<'a>(state: &'a AppState, headers: &HeaderMap) -> ApiResult<&'a str> {
    let origin = headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .filter(|o| *o != "null");
    state.vultr.redirect_uri_for(origin).ok_or_else(|| {
        ApiError::BadRequest(format!(
            "{} is not a callback domain on this server; add {}/oauth/callback to REGISTRY_VULTR__OAUTH_REDIRECT_URI and to the Vultr application",
            origin.unwrap_or("this domain"),
            origin.unwrap_or("https://<domain>"),
        ))
    })
}

/// `POST /api/providers/{id}/oauth/start` response.
#[derive(Debug, Serialize)]
pub struct OAuthStart {
    /// Where to send the browser.
    pub authorize_url: String,
}

/// `POST /api/providers/{id}/oauth/start`: create state + PKCE and return the
/// authorize URL. The verifier stays on the server.
///
/// # Errors
///
/// Returns 400 when the provider does not use OAuth2.
pub async fn oauth_start(
    State(state): State<AppState>,
    _: AuthUser,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Json<OAuthStart>> {
    let provider = state.store.get_provider(&id).await?;
    if provider.auth_method != AuthMethod::Oauth2 {
        return Err(ApiError::BadRequest("provider does not use OAuth2".into()));
    }
    let app = require_oauth_app(&state)?;
    let redirect_uri = redirect_uri_for_request(&state, &headers)?;
    let endpoints = state.oauth_endpoints(app.provider_id).await?;
    let pkce = Pkce::generate();
    let csrf = oauth::random_token(24);
    state
        .store
        .create_oauth_state(
            &id,
            &csrf,
            &pkce.verifier,
            redirect_uri,
            OAUTH_STATE_TTL_SECS,
        )
        .await?;
    let url = oauth::authorize_url(AuthorizeRequest {
        endpoint: &endpoints.authorization_endpoint,
        client_id: app.client_id,
        redirect_uri,
        scope: &state.vultr.oauth_scope,
        state: &csrf,
        code_challenge: &pkce.challenge,
    })?;
    Ok(Json(OAuthStart {
        authorize_url: url.into(),
    }))
}

/// `POST /api/oauth/callback` body, as received on the SPA redirect.
#[derive(Deserialize)]
pub struct OAuthCallback {
    /// Authorization code.
    pub code: String,
    /// CSRF state from the authorize URL.
    pub state: String,
}

/// `POST /api/oauth/callback`: check the state, exchange the code, store
/// the tokens, and confirm they work.
///
/// # Errors
///
/// Returns 400 for an unknown or expired state, 502 when Vultr rejects the code.
pub async fn oauth_callback(
    State(state): State<AppState>,
    _: AuthUser,
    Json(cb): Json<OAuthCallback>,
) -> ApiResult<(Extension<AuditNote>, Json<ProviderView>)> {
    let login = state
        .store
        .take_oauth_state(&cb.state)
        .await?
        .ok_or_else(|| {
            ApiError::BadRequest("login link expired or already used; start again".into())
        })?;
    let app = require_oauth_app(&state)?;
    // Vultr wants the exact URL the authorize request used.
    let redirect_uri = match login.redirect_uri.as_deref() {
        Some(uri) => uri,
        None => state.vultr.redirect_uris().next().unwrap_or_default(),
    };
    let provider_id = login.provider_id;
    let endpoints = state.oauth_endpoints(app.provider_id).await?;
    let tokens = oauth::exchange_code(
        &state.http,
        &endpoints.token_endpoint,
        OAuthClient {
            id: app.client_id,
            secret: app.client_secret,
        },
        &cb.code,
        &login.code_verifier,
        redirect_uri,
    )
    .await?;
    let expires_at = tokens
        .expires_in
        .map(|s| chrono::Utc::now().timestamp() + s);
    state
        .store
        .save_tokens(
            &provider_id,
            &tokens.access_token,
            tokens.refresh_token.as_deref(),
            expires_at,
        )
        .await?;
    with_provider!(state, provider_id, |p| p.verify())?;
    let provider = state.store.get_provider(&provider_id).await?;
    let note = AuditNote {
        provider_id: Some(provider_id),
        ..AuditNote::default()
    };
    Ok((Extension(note), Json(view(provider))))
}
