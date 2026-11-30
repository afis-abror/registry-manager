//! HTTP transport for the Hub API: token exchange, caching, and retries.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use registry::{RegistryError, RegistryResult};
use reqwest::StatusCode;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;
use tokio::time::Instant;
use url::Url;

use crate::wire::{AccessToken, WireError};

/// Hub tokens live ten minutes; renew a little early.
const TOKEN_TTL: Duration = Duration::from_secs(8 * 60);
/// Retries after HTTP 429 before giving up.
const MAX_RETRIES: u32 = 3;

/// Session tokens shared across requests, keyed by a hash of the credentials
/// so the cache never holds a secret in clear as a key.
#[derive(Debug, Default)]
pub struct TokenCache {
    tokens: Mutex<HashMap<String, (String, Instant)>>,
}

/// A Hub client for one account.
#[derive(Clone)]
pub struct DockerHubClient {
    http: reqwest::Client,
    base: Url,
    account: String,
    secret: String,
    namespaces: Vec<String>,
    cache: Arc<TokenCache>,
}

impl fmt::Debug for DockerHubClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DockerHubClient")
            .field("base", &self.base.as_str())
            .field("account", &self.account)
            .field("namespaces", &self.namespaces)
            .field("secret", &"<redacted>")
            .finish_non_exhaustive()
    }
}

impl DockerHubClient {
    /// Build a client. `account` is the Docker ID (or organization name for an
    /// organization access token) and `secret` the token; `namespaces` are
    /// browsed in addition to the account's own.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::BadRequest`] for an invalid base URL or an
    /// empty account.
    pub fn new(
        http: reqwest::Client,
        base: &str,
        account: &str,
        secret: impl Into<String>,
        namespaces: &[String],
        cache: Arc<TokenCache>,
    ) -> RegistryResult<Self> {
        let base = Url::parse(base)
            .map_err(|e| RegistryError::BadRequest(format!("invalid Docker Hub API base: {e}")))?;
        if base.cannot_be_a_base() {
            return Err(RegistryError::BadRequest(
                "invalid Docker Hub API base".into(),
            ));
        }
        let account = account.trim();
        if account.is_empty() {
            return Err(RegistryError::BadRequest("Docker ID is required".into()));
        }
        let mut all = vec![account.to_ascii_lowercase()];
        for ns in namespaces {
            if !all.contains(ns) {
                all.push(ns.clone());
            }
        }
        Ok(Self {
            http,
            base,
            account: account.to_owned(),
            secret: secret.into(),
            namespaces: all,
            cache,
        })
    }

    /// The account's own namespace first, then the extra ones.
    pub(crate) fn namespaces(&self) -> &[String] {
        &self.namespaces
    }

    /// `base` + segments, each percent-encoded.
    pub(crate) fn url(&self, segments: &[&str]) -> Url {
        let mut url = self.base.clone();
        if let Ok(mut path) = url.path_segments_mut() {
            path.pop_if_empty().extend(segments);
        }
        url
    }

    fn cache_key(&self) -> String {
        let mut h = Sha256::new();
        h.update(self.account.as_bytes());
        h.update([0]);
        h.update(self.secret.as_bytes());
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }

    /// A session token, from the cache unless `fresh`.
    async fn token(&self, fresh: bool) -> RegistryResult<String> {
        let key = self.cache_key();
        if !fresh {
            let tokens = self.cache.tokens.lock().await;
            if let Some((token, at)) = tokens.get(&key) {
                if at.elapsed() < TOKEN_TTL {
                    return Ok(token.clone());
                }
            }
        }
        let resp = self
            .http
            .post(self.url(&["v2", "auth", "token"]))
            .json(&serde_json::json!({ "identifier": self.account, "secret": self.secret }))
            .send()
            .await
            .map_err(|e| RegistryError::Transport(e.without_url().to_string()))?;
        let status = resp.status();
        let body = resp
            .bytes()
            .await
            .map_err(|e| RegistryError::Transport(e.without_url().to_string()))?;
        if !status.is_success() {
            return Err(match status_error(status, &body) {
                RegistryError::Unauthorized(_) | RegistryError::BadRequest(_) => {
                    RegistryError::Unauthorized(
                        "Docker Hub rejected the Docker ID or access token".into(),
                    )
                }
                other => other,
            });
        }
        let token: AccessToken = serde_json::from_slice(&body)
            .map_err(|e| RegistryError::Transport(format!("unexpected token response: {e}")))?;
        self.cache
            .tokens
            .lock()
            .await
            .insert(key, (token.access_token.clone(), Instant::now()));
        Ok(token.access_token)
    }

    /// GET and decode. A 401 gets one retry with a new session token; a 429
    /// waits for `Retry-After` (capped) up to [`MAX_RETRIES`] times.
    pub(crate) async fn get<T: DeserializeOwned>(&self, url: Url) -> RegistryResult<T> {
        let mut fresh = false;
        let mut retries = 0;
        loop {
            let token = self.token(fresh).await?;
            let resp = self
                .http
                .get(url.clone())
                .bearer_auth(&token)
                .send()
                .await
                .map_err(|e| RegistryError::Transport(e.without_url().to_string()))?;
            let status = resp.status();
            if status == StatusCode::UNAUTHORIZED && !fresh {
                fresh = true;
                continue;
            }
            if status == StatusCode::TOO_MANY_REQUESTS {
                if retries >= MAX_RETRIES {
                    return Err(RegistryError::RateLimited);
                }
                retries += 1;
                let wait = resp
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(1)
                    .min(10);
                tokio::time::sleep(Duration::from_secs(wait)).await;
                continue;
            }
            let body = resp
                .bytes()
                .await
                .map_err(|e| RegistryError::Transport(e.without_url().to_string()))?;
            if !status.is_success() {
                return Err(status_error(status, &body));
            }
            return serde_json::from_slice(&body).map_err(|e| {
                RegistryError::Transport(format!("unexpected Docker Hub response: {e}"))
            });
        }
    }
}

/// Map an error status and body to a [`RegistryError`].
fn status_error(status: StatusCode, body: &[u8]) -> RegistryError {
    let msg = serde_json::from_slice::<WireError>(body)
        .ok()
        .and_then(|e| e.message.or(e.detail))
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| status.to_string());
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => RegistryError::Unauthorized(msg),
        StatusCode::NOT_FOUND => RegistryError::NotFound(msg),
        StatusCode::TOO_MANY_REQUESTS => RegistryError::RateLimited,
        s if s.is_client_error() => RegistryError::BadRequest(msg),
        _ => RegistryError::Upstream(msg),
    }
}
