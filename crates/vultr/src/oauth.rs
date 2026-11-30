//! OAuth2 authorization code flow with PKCE (RFC 7636) against Vultr.
//!
//! A Vultr OAuth application is linked to an OIDC provider. The browser goes
//! to the provider's `authorization_endpoint` (the Vultr Console consent
//! screen), and codes and refresh tokens go to its `token_endpoint` with the
//! client authenticated by HTTP Basic. Both come from the discovery document.
//! `POST /v2/oauth/authorize` is the API the consent screen itself calls with
//! the customer's key; a browser cannot be sent there.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use registry::{RegistryError, RegistryResult};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use url::Url;

/// A PKCE verifier and its S256 challenge.
#[derive(Debug, Clone)]
pub struct Pkce {
    /// Kept server-side until the callback.
    pub verifier: String,
    /// Sent in the authorize URL.
    pub challenge: String,
}

impl Pkce {
    /// A fresh 256-bit verifier.
    #[must_use]
    pub fn generate() -> Self {
        let verifier = random_token(32);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        Self {
            verifier,
            challenge,
        }
    }
}

/// `bytes` random bytes, base64url without padding.
#[must_use]
pub fn random_token(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

/// The OAuth application's credentials.
#[derive(Debug, Clone, Copy)]
pub struct OAuthClient<'a> {
    /// Client id.
    pub id: &'a str,
    /// Client secret.
    pub secret: &'a str,
}

/// Parameters of the authorize redirect.
#[derive(Debug, Clone, Copy)]
pub struct AuthorizeRequest<'a> {
    /// Authorization endpoint.
    pub endpoint: &'a str,
    /// Client id.
    pub client_id: &'a str,
    /// Redirect URI registered on the client.
    pub redirect_uri: &'a str,
    /// Space-separated scopes; omitted when empty.
    pub scope: &'a str,
    /// CSRF state, echoed back on the callback.
    pub state: &'a str,
    /// PKCE S256 challenge.
    pub code_challenge: &'a str,
}

/// Build the URL the browser is sent to.
///
/// # Errors
///
/// Returns [`RegistryError::BadRequest`] when the endpoint is not a URL.
pub fn authorize_url(req: AuthorizeRequest<'_>) -> RegistryResult<Url> {
    let mut url = Url::parse(req.endpoint)
        .map_err(|e| RegistryError::BadRequest(format!("invalid authorize URL: {e}")))?;
    {
        let mut q = url.query_pairs_mut();
        q.append_pair("response_type", "code")
            .append_pair("client_id", req.client_id)
            .append_pair("redirect_uri", req.redirect_uri)
            .append_pair("state", req.state)
            .append_pair("code_challenge", req.code_challenge)
            .append_pair("code_challenge_method", "S256");
        if !req.scope.is_empty() {
            q.append_pair("scope", req.scope);
        }
    }
    Ok(url)
}

/// The endpoints named by an OIDC provider's discovery document.
#[derive(Debug, Clone, Deserialize)]
pub struct Discovery {
    /// Where to send the browser for consent.
    pub authorization_endpoint: String,
    /// Where codes and refresh tokens are exchanged.
    pub token_endpoint: String,
}

/// Fetch `/v2/oidc/provider/{id}/.well-known/openid-configuration`. Needs no
/// API key.
///
/// # Errors
///
/// Returns [`RegistryError::NotFound`] for an unknown provider id, or a
/// transport error.
pub async fn discover(
    http: &reqwest::Client,
    api_base: &str,
    provider_id: &str,
) -> RegistryResult<Discovery> {
    let mut url = Url::parse(api_base)
        .map_err(|e| RegistryError::BadRequest(format!("invalid API base: {e}")))?;
    url.path_segments_mut()
        .map_err(|()| RegistryError::BadRequest("API base cannot take a path".into()))?
        .pop_if_empty()
        .extend([
            "v2",
            "oidc",
            "provider",
            provider_id,
            ".well-known",
            "openid-configuration",
        ]);
    let resp = http
        .get(url)
        .send()
        .await
        .map_err(|e| RegistryError::Transport(e.without_url().to_string()))?;
    let status = resp.status();
    let body = resp
        .bytes()
        .await
        .map_err(|e| RegistryError::Transport(e.without_url().to_string()))?;
    if !status.is_success() {
        return Err(crate::client::status_error(status, &body));
    }
    serde_json::from_slice(&body)
        .map_err(|e| RegistryError::Transport(format!("unexpected discovery document: {e}")))
}

/// Tokens returned by the token endpoint.
#[derive(Clone, Deserialize)]
pub struct TokenSet {
    /// Bearer token for API calls.
    pub access_token: String,
    /// Token used to get a new access token.
    #[serde(default)]
    pub refresh_token: Option<String>,
    /// Access token lifetime in seconds.
    #[serde(default)]
    pub expires_in: Option<i64>,
}

impl std::fmt::Debug for TokenSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokenSet")
            .field("access_token", &"<redacted>")
            .field("has_refresh_token", &self.refresh_token.is_some())
            .field("expires_in", &self.expires_in)
            .finish()
    }
}

#[derive(Deserialize)]
struct TokenError {
    #[serde(default)]
    error: String,
    #[serde(default)]
    error_description: String,
}

/// Swap an authorization code for tokens.
///
/// # Errors
///
/// Returns [`RegistryError::Unauthorized`] when Vultr rejects the code or
/// client, or a transport error.
pub async fn exchange_code(
    http: &reqwest::Client,
    token_url: &str,
    client: OAuthClient<'_>,
    code: &str,
    code_verifier: &str,
    redirect_uri: &str,
) -> RegistryResult<TokenSet> {
    // Vultr names the field `redirect_url`, not RFC 6749's `redirect_uri`.
    let form = [
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_url", redirect_uri),
        ("code_verifier", code_verifier),
    ];
    token_request(http, token_url, client, &form).await
}

/// Get a new access token with a refresh token. Vultr rotates refresh tokens:
/// store the one in the response, because the old one stops working and
/// reusing it revokes the whole grant.
///
/// # Errors
///
/// Returns [`RegistryError::Unauthorized`] when the refresh token is no longer
/// valid, or a transport error.
pub async fn refresh(
    http: &reqwest::Client,
    token_url: &str,
    client: OAuthClient<'_>,
    refresh_token: &str,
) -> RegistryResult<TokenSet> {
    let form = [
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
    ];
    token_request(http, token_url, client, &form).await
}

async fn token_request(
    http: &reqwest::Client,
    token_url: &str,
    client: OAuthClient<'_>,
    form: &[(&str, &str)],
) -> RegistryResult<TokenSet> {
    let resp = http
        .post(token_url)
        .basic_auth(client.id, Some(client.secret))
        .form(form)
        .send()
        .await
        .map_err(|e| RegistryError::Transport(e.without_url().to_string()))?;
    let status = resp.status();
    let body = resp
        .bytes()
        .await
        .map_err(|e| RegistryError::Transport(e.without_url().to_string()))?;
    if status.is_success() {
        return serde_json::from_slice(&body)
            .map_err(|e| RegistryError::Transport(format!("unexpected token response: {e}")));
    }
    if let Ok(e) = serde_json::from_slice::<TokenError>(&body) {
        if !e.error.is_empty() {
            let detail = if e.error_description.is_empty() {
                e.error
            } else {
                format!("{}: {}", e.error, e.error_description)
            };
            return Err(RegistryError::Unauthorized(detail));
        }
    }
    Err(crate::client::status_error(status, &body))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests may unwrap")]
mod tests {
    use super::*;

    #[test]
    fn challenge_is_the_s256_of_the_verifier() {
        // RFC 7636 appendix B test vector.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        let p = Pkce::generate();
        assert_eq!(p.verifier.len(), 43);
        assert_ne!(Pkce::generate().verifier, p.verifier);
    }

    #[test]
    fn authorize_url_carries_pkce_and_state() {
        let url = authorize_url(AuthorizeRequest {
            endpoint: "https://console.vultr.com/oauth/authorize",
            client_id: "cid",
            redirect_uri: "http://localhost:8080/oauth/callback",
            scope: "",
            state: "st",
            code_challenge: "ch",
        })
        .unwrap();
        let pairs: Vec<(String, String)> = url.query_pairs().into_owned().collect();
        assert!(pairs.contains(&("code_challenge_method".into(), "S256".into())));
        assert!(pairs.contains(&("state".into(), "st".into())));
        assert!(!pairs.iter().any(|(k, _)| k == "scope"));
    }
}
