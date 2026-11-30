//! HTTP transport for the Vultr API.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use registry::{Page, RegistryError, RegistryResult};
use reqwest::{Method, StatusCode};
use serde::de::DeserializeOwned;
use serde::Serialize;
use url::Url;

use crate::wire::WireError;
use crate::RateLimiter;

/// Retries after HTTP 429 before giving up.
const MAX_RETRIES: u32 = 3;

/// A Vultr API client bound to one bearer token.
#[derive(Clone)]
pub struct VultrClient {
    http: reqwest::Client,
    base: Url,
    token: String,
    limiter: Arc<RateLimiter>,
}

impl fmt::Debug for VultrClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VultrClient")
            .field("base", &self.base.as_str())
            .field("token", &"<redacted>")
            .finish_non_exhaustive()
    }
}

impl VultrClient {
    /// Build a client for `base` (normally `https://api.vultr.com`). `token`
    /// is an API key or an OAuth2 access token; both go in the same header.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::BadRequest`] when `base` is not a valid URL.
    pub fn new(
        http: reqwest::Client,
        base: &str,
        token: impl Into<String>,
        limiter: Arc<RateLimiter>,
    ) -> RegistryResult<Self> {
        let base = Url::parse(base)
            .map_err(|e| RegistryError::BadRequest(format!("invalid Vultr API base: {e}")))?;
        if base.cannot_be_a_base() {
            return Err(RegistryError::BadRequest("invalid Vultr API base".into()));
        }
        Ok(Self {
            http,
            base,
            token: token.into(),
            limiter,
        })
    }

    /// `base/v2/<segments...>`. Each segment is percent-encoded on its own, so
    /// an image name like `team/app` becomes one segment `team%2Fapp`.
    pub(crate) fn url(&self, segments: &[&str]) -> Url {
        let mut url = self.base.clone();
        if let Ok(mut path) = url.path_segments_mut() {
            path.pop_if_empty().push("v2").extend(segments);
        }
        url
    }

    pub(crate) fn paged_url(&self, segments: &[&str], page: &Page) -> Url {
        let mut url = self.url(segments);
        {
            let mut q = url.query_pairs_mut();
            if let Some(n) = page.per_page {
                q.append_pair("per_page", &n.clamp(1, 500).to_string());
            }
            if let Some(c) = page.cursor.as_deref().filter(|c| !c.is_empty()) {
                q.append_pair("cursor", c);
            }
        }
        if url.query() == Some("") {
            url.set_query(None);
        }
        url
    }

    pub(crate) async fn get<T: DeserializeOwned>(&self, url: Url) -> RegistryResult<T> {
        let body = self.send(Method::GET, url, None::<&()>).await?;
        decode(&body)
    }

    pub(crate) async fn send_json<B: Serialize + Sync, T: DeserializeOwned>(
        &self,
        method: Method,
        url: Url,
        body: &B,
    ) -> RegistryResult<T> {
        let body = self.send(method, url, Some(body)).await?;
        decode(&body)
    }

    /// Send a request that answers 204 or a body the caller ignores.
    pub(crate) async fn send_empty<B: Serialize + Sync>(
        &self,
        method: Method,
        url: Url,
        body: Option<&B>,
    ) -> RegistryResult<()> {
        self.send(method, url, body).await.map(drop)
    }

    pub(crate) async fn send<B: Serialize + Sync>(
        &self,
        method: Method,
        url: Url,
        body: Option<&B>,
    ) -> RegistryResult<Vec<u8>> {
        let mut attempt = 0;
        loop {
            self.limiter.acquire().await;
            let mut req = self
                .http
                .request(method.clone(), url.clone())
                .bearer_auth(&self.token);
            if let Some(b) = body {
                req = req.json(b);
            }
            let resp = req
                .send()
                .await
                .map_err(|e| RegistryError::Transport(e.without_url().to_string()))?;
            let status = resp.status();

            if status == StatusCode::TOO_MANY_REQUESTS {
                if attempt >= MAX_RETRIES {
                    return Err(RegistryError::RateLimited);
                }
                let wait = retry_after(&resp).unwrap_or(Duration::from_millis(500 << attempt));
                tracing::debug!(?wait, attempt, "vultr rate limited, retrying");
                tokio::time::sleep(wait).await;
                attempt += 1;
                continue;
            }

            let bytes = resp
                .bytes()
                .await
                .map_err(|e| RegistryError::Transport(e.without_url().to_string()))?;
            if status.is_success() {
                return Ok(bytes.to_vec());
            }
            return Err(status_error(status, &bytes));
        }
    }
}

fn retry_after(resp: &reqwest::Response) -> Option<Duration> {
    resp.headers()
        .get(reqwest::header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
        .map(|s| Duration::from_secs(s.min(30)))
}

fn decode<T: DeserializeOwned>(body: &[u8]) -> RegistryResult<T> {
    serde_json::from_slice(body)
        .map_err(|e| RegistryError::Transport(format!("unexpected Vultr response: {e}")))
}

/// Map a non-success status to an error, keeping Vultr's message.
pub(crate) fn status_error(status: StatusCode, body: &[u8]) -> RegistryError {
    let message = serde_json::from_slice::<WireError>(body)
        .ok()
        .map(|e| e.error)
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| {
            status
                .canonical_reason()
                .unwrap_or("request failed")
                .to_owned()
        });
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => RegistryError::Unauthorized(message),
        StatusCode::NOT_FOUND => RegistryError::NotFound(message),
        StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY => {
            RegistryError::BadRequest(message)
        }
        _ => RegistryError::Upstream(format!("HTTP {}: {message}", status.as_u16())),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests may unwrap")]
mod tests {
    use super::*;

    fn client() -> VultrClient {
        VultrClient::new(
            reqwest::Client::new(),
            "https://api.vultr.com",
            "k",
            Arc::new(RateLimiter::default()),
        )
        .unwrap()
    }

    #[test]
    fn url_encodes_slashes_inside_an_image_name() {
        let url = client().url(&["registry", "r1", "repository", "team/app"]);
        assert_eq!(
            url.as_str(),
            "https://api.vultr.com/v2/registry/r1/repository/team%2Fapp"
        );
    }

    #[test]
    fn paged_url_adds_only_the_given_parameters() {
        let c = client();
        let none = c.paged_url(&["registries"], &Page::default());
        assert_eq!(none.as_str(), "https://api.vultr.com/v2/registries");
        let page = Page {
            per_page: Some(9999),
            cursor: Some("abc==".into()),
        };
        let both = c.paged_url(&["registries"], &page);
        assert_eq!(
            both.as_str(),
            "https://api.vultr.com/v2/registries?per_page=500&cursor=abc%3D%3D"
        );
    }

    #[test]
    fn status_error_keeps_the_vultr_message() {
        let err = status_error(
            StatusCode::NOT_FOUND,
            br#"{"error":"no such registry","status":404}"#,
        );
        assert!(matches!(err, RegistryError::NotFound(m) if m == "no such registry"));
        let err = status_error(StatusCode::UNAUTHORIZED, b"");
        assert!(matches!(err, RegistryError::Unauthorized(_)));
    }

    #[test]
    fn debug_output_hides_the_token() {
        let shown = format!("{:?}", client());
        assert!(!shown.contains("\"k\""));
        assert!(shown.contains("redacted"));
    }
}
