//! HTTP transport for the Distribution API: the auth challenge, token
//! exchange, and error mapping.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use registry::{RegistryError, RegistryResult};
use reqwest::header::{HeaderMap, ACCEPT, WWW_AUTHENTICATE};
use reqwest::{Method, StatusCode};
use url::Url;

use crate::cache::{key, OciCache};
use crate::wire::{ErrorBody, TokenResponse};

/// Token lifetime when the token endpoint names none (the spec's default).
const DEFAULT_TOKEN_TTL: u64 = 60;
/// Renew a token this long before it expires.
const TOKEN_MARGIN: u64 = 10;

/// Which API a provider lists through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flavor {
    /// The OCI Distribution API only.
    Generic,
    /// zot: its search extension first, the Distribution API as fallback.
    Zot,
}

/// A client for one registry and one set of credentials.
#[derive(Clone)]
pub struct OciClient {
    pub(crate) http: reqwest::Client,
    pub(crate) base: Url,
    /// `host[:port]`, the pull prefix.
    pub(crate) host: String,
    username: Option<String>,
    password: Option<String>,
    pub(crate) flavor: Flavor,
    pub(crate) cache: Arc<OciCache>,
}

impl fmt::Debug for OciClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OciClient")
            .field("base", &self.base.as_str())
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "<redacted>"))
            .field("flavor", &self.flavor)
            .finish_non_exhaustive()
    }
}

/// A parsed `WWW-Authenticate` header.
#[derive(Debug, PartialEq, Eq)]
enum Challenge {
    Basic,
    Bearer {
        realm: String,
        service: Option<String>,
        scope: Option<String>,
    },
}

/// Parse `Basic realm=...` or `Bearer realm="...",service="...",scope="..."`.
fn parse_challenge(headers: &HeaderMap) -> Option<Challenge> {
    let raw = headers.get(WWW_AUTHENTICATE)?.to_str().ok()?.trim();
    let (scheme, rest) = raw.split_once(' ').unwrap_or((raw, ""));
    if scheme.eq_ignore_ascii_case("basic") {
        return Some(Challenge::Basic);
    }
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let mut realm = None;
    let mut service = None;
    let mut scope = None;
    // Values are quoted and may contain commas (a scope list), so split on
    // `,` only outside quotes.
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in rest.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => parts.push(std::mem::take(&mut current)),
            _ => current.push(c),
        }
    }
    parts.push(current);
    for part in parts {
        if let Some((k, v)) = part.trim().split_once('=') {
            let v = v.trim().to_owned();
            match k.trim().to_ascii_lowercase().as_str() {
                "realm" => realm = Some(v),
                "service" => service = Some(v),
                "scope" => scope = Some(v),
                _ => {}
            }
        }
    }
    Some(Challenge::Bearer {
        realm: realm?,
        service,
        scope,
    })
}

/// Map an error status and body to a [`RegistryError`].
pub(crate) fn status_error(status: StatusCode, body: &[u8]) -> RegistryError {
    let first = serde_json::from_slice::<ErrorBody>(body)
        .ok()
        .and_then(|b| b.errors.into_iter().next());
    let msg = first
        .as_ref()
        .map(|e| {
            if e.message.is_empty() {
                e.code.clone()
            } else {
                e.message.clone()
            }
        })
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| status.to_string());
    let code = first.map(|e| e.code).unwrap_or_default();
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => RegistryError::Unauthorized(msg),
        StatusCode::NOT_FOUND => RegistryError::NotFound(msg),
        StatusCode::TOO_MANY_REQUESTS => RegistryError::RateLimited,
        StatusCode::METHOD_NOT_ALLOWED => {
            RegistryError::Unsupported("this operation on this registry (it answered 405)")
        }
        _ if code == "UNSUPPORTED" => {
            RegistryError::Unsupported("this operation on this registry (it answered UNSUPPORTED)")
        }
        s if s.is_client_error() => RegistryError::BadRequest(msg),
        _ => RegistryError::Upstream(msg),
    }
}

fn transport(e: &reqwest::Error) -> RegistryError {
    RegistryError::Transport(e.to_string())
}

/// A finished response: status, headers, and body.
pub(crate) struct Reply {
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl OciClient {
    /// Build a client for the registry at `endpoint` (`https://host[:port]`).
    /// Without a username the client is anonymous.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::BadRequest`] for an endpoint that is not an
    /// http(s) URL with a host.
    pub fn new(
        http: reqwest::Client,
        endpoint: &str,
        username: Option<&str>,
        password: Option<String>,
        flavor: Flavor,
        cache: Arc<OciCache>,
    ) -> RegistryResult<Self> {
        let base = Url::parse(endpoint)
            .map_err(|e| RegistryError::BadRequest(format!("invalid registry endpoint: {e}")))?;
        if !matches!(base.scheme(), "http" | "https") || base.cannot_be_a_base() {
            return Err(RegistryError::BadRequest(
                "registry endpoint must be an http(s) URL".into(),
            ));
        }
        let host = match (base.host_str(), base.port()) {
            (Some(h), Some(p)) => format!("{h}:{p}"),
            (Some(h), None) => h.to_owned(),
            (None, _) => {
                return Err(RegistryError::BadRequest(
                    "registry endpoint has no host".into(),
                ))
            }
        };
        let username = username
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .map(str::to_owned);
        Ok(Self {
            http,
            base,
            host,
            password: username.as_ref().and(password),
            username,
            flavor,
            cache,
        })
    }

    /// `base` + `/v2/` + segments. A repository name's `/` separate segments,
    /// so each part is percent-encoded on its own.
    pub(crate) fn url(&self, segments: &[&str]) -> Url {
        let mut url = self.base.clone();
        if let Ok(mut path) = url.path_segments_mut() {
            path.clear().push("v2");
            for s in segments {
                path.extend(s.split('/'));
            }
            // The API root is `/v2/`, with the slash.
            if segments.is_empty() {
                path.push("");
            }
        }
        url
    }

    /// Who is asking, for cache keys; the password is part of it so a
    /// changed password does not reuse an old token.
    fn identity(&self) -> String {
        key(&[
            self.base.as_str(),
            self.username.as_deref().unwrap_or(""),
            self.password.as_deref().unwrap_or(""),
        ])
    }

    fn basic(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.username {
            Some(u) => req.basic_auth(u, self.password.as_deref()),
            None => req,
        }
    }

    /// Whether credentials may go to `realm`: only the registry's own host.
    /// Docker Hub, Harbor, and GitLab hand tokens out from the registry host
    /// itself, and any other host is an exfiltration path a compromised
    /// registry could name in its `WWW-Authenticate` challenge.
    fn may_send_credentials(&self, realm: &Url) -> bool {
        realm.host_str() == self.base.host_str()
    }

    /// Get a bearer token from the challenge's realm.
    async fn fetch_token(
        &self,
        realm: &str,
        service: Option<&str>,
        scope: Option<&str>,
    ) -> RegistryResult<(String, Duration)> {
        let mut url = Url::parse(realm)
            .map_err(|_| RegistryError::Upstream("registry sent an invalid token realm".into()))?;
        {
            let mut q = url.query_pairs_mut();
            if let Some(s) = service {
                q.append_pair("service", s);
            }
            if let Some(s) = scope {
                // A challenge may name several scopes separated by spaces.
                for one in s.split(' ').filter(|s| !s.is_empty()) {
                    q.append_pair("scope", one);
                }
            }
        }
        let mut req = self.http.get(url.clone());
        if self.may_send_credentials(&url) {
            req = self.basic(req);
        }
        let resp = req.send().await.map_err(|e| transport(&e))?;
        let status = resp.status();
        let body = resp.bytes().await.map_err(|e| transport(&e))?;
        if !status.is_success() {
            return Err(match status_error(status, &body) {
                RegistryError::Unauthorized(_) | RegistryError::BadRequest(_) => {
                    RegistryError::Unauthorized(
                        "the registry rejected the username or password".into(),
                    )
                }
                other => other,
            });
        }
        let t: TokenResponse = serde_json::from_slice(&body)
            .map_err(|e| RegistryError::Upstream(format!("unexpected token response: {e}")))?;
        let token = t
            .token
            .or(t.access_token)
            .filter(|t| !t.is_empty())
            .ok_or_else(|| RegistryError::Upstream("token response had no token".into()))?;
        let ttl = t
            .expires_in
            .unwrap_or(DEFAULT_TOKEN_TTL)
            .saturating_sub(TOKEN_MARGIN)
            .max(5);
        Ok((token, Duration::from_secs(ttl)))
    }

    /// Send a request, answering the registry's auth challenge once. `scope`
    /// keys the token cache (`repository:<name>:pull`, `registry:catalog:*`).
    pub(crate) async fn send(
        &self,
        method: Method,
        url: Url,
        scope: &str,
        accept: Option<&str>,
        json: Option<&serde_json::Value>,
    ) -> RegistryResult<Reply> {
        let server = self.base.as_str().to_owned();
        let token_key = key(&[&self.identity(), scope]);
        let build = |auth: Auth<'_>| {
            let mut req = self.http.request(method.clone(), url.clone());
            if let Some(a) = accept {
                req = req.header(ACCEPT, a);
            }
            if let Some(body) = json {
                req = req.json(body);
            }
            match auth {
                Auth::None => req,
                Auth::Basic => self.basic(req),
                Auth::Bearer(t) => req.bearer_auth(t),
            }
        };

        let cached = self.cache.token(&token_key).await;
        let first = if let Some(t) = cached.as_deref() {
            Auth::Bearer(t)
        } else if self.username.is_some() && self.cache.uses_basic(&server).await {
            Auth::Basic
        } else {
            Auth::None
        };
        let resp = build(first).send().await.map_err(|e| transport(&e))?;
        let resp = if resp.status() == StatusCode::UNAUTHORIZED {
            match parse_challenge(resp.headers()) {
                Some(Challenge::Basic) if self.username.is_some() => {
                    self.cache.mark_basic(&server).await;
                    build(Auth::Basic).send().await.map_err(|e| transport(&e))?
                }
                Some(Challenge::Bearer {
                    realm,
                    service,
                    scope: wanted,
                }) => {
                    self.cache.drop_token(&token_key).await;
                    let scope_param = wanted.as_deref().or((!scope.is_empty()).then_some(scope));
                    let (token, ttl) = self
                        .fetch_token(&realm, service.as_deref(), scope_param)
                        .await?;
                    let resp = build(Auth::Bearer(&token))
                        .send()
                        .await
                        .map_err(|e| transport(&e))?;
                    if resp.status().is_success() {
                        self.cache.put_token(token_key, token, ttl).await;
                    }
                    resp
                }
                _ => resp,
            }
        } else {
            resp
        };

        let status = resp.status();
        let headers = resp.headers().clone();
        let body = resp.bytes().await.map_err(|e| transport(&e))?.to_vec();
        if !status.is_success() {
            return Err(status_error(status, &body));
        }
        Ok(Reply { headers, body })
    }

    /// Check the registry answers at `/v2/` and, with a username, that the
    /// credentials log in. A registry that allows anonymous reads answers
    /// 200 without asking, so the login is tried up front: Basic on `/v2/`,
    /// or a token from the realm a Bearer challenge names.
    pub(crate) async fn verify_login(&self) -> RegistryResult<()> {
        let root = self.url(&[]);
        let Some(user) = &self.username else {
            return self
                .send(Method::GET, root, "", None, None)
                .await
                .map(|_| ());
        };
        let resp = self
            .http
            .get(root.clone())
            .basic_auth(user, self.password.as_deref())
            .send()
            .await
            .map_err(|e| transport(&e))?;
        let status = resp.status();
        if status.is_success() {
            self.cache.mark_basic(self.base.as_str()).await;
            return Ok(());
        }
        if status != StatusCode::UNAUTHORIZED {
            let body = resp.bytes().await.map_err(|e| transport(&e))?;
            return Err(status_error(status, &body));
        }
        match parse_challenge(resp.headers()) {
            Some(Challenge::Bearer { realm, service, .. }) => self
                .fetch_token(&realm, service.as_deref(), None)
                .await
                .map(|_| ()),
            _ => Err(RegistryError::Unauthorized(
                "the registry rejected the username or password".into(),
            )),
        }
    }

    /// GET and decode JSON.
    pub(crate) async fn get_json<T: serde::de::DeserializeOwned>(
        &self,
        url: Url,
        scope: &str,
        accept: Option<&str>,
    ) -> RegistryResult<(T, HeaderMap)> {
        let reply = self.send(Method::GET, url, scope, accept, None).await?;
        let value = serde_json::from_slice(&reply.body)
            .map_err(|e| RegistryError::Upstream(format!("unexpected registry response: {e}")))?;
        Ok((value, reply.headers))
    }
}

#[derive(Clone, Copy)]
enum Auth<'a> {
    None,
    Basic,
    Bearer(&'a str),
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests may unwrap")]
mod tests {
    use super::*;
    use reqwest::header::HeaderValue;

    fn challenge(v: &str) -> Option<Challenge> {
        let mut h = HeaderMap::new();
        h.insert(WWW_AUTHENTICATE, HeaderValue::from_str(v).unwrap());
        parse_challenge(&h)
    }

    #[test]
    fn challenges_parse_with_commas_inside_quotes() {
        assert_eq!(challenge("Basic realm=\"zot\""), Some(Challenge::Basic));
        assert_eq!(
            challenge(
                "Bearer realm=\"https://auth.example/token\",service=\"reg\",scope=\"repository:a/b:pull,push\""
            ),
            Some(Challenge::Bearer {
                realm: "https://auth.example/token".into(),
                service: Some("reg".into()),
                scope: Some("repository:a/b:pull,push".into()),
            })
        );
        assert_eq!(challenge("Negotiate abc"), None);
    }

    #[test]
    fn repository_names_keep_their_slashes_as_segments() {
        let c = OciClient::new(
            reqwest::Client::new(),
            "http://localhost:5000",
            None,
            None,
            Flavor::Generic,
            Arc::default(),
        )
        .unwrap();
        assert_eq!(
            c.url(&["team/app", "tags", "list"]).as_str(),
            "http://localhost:5000/v2/team/app/tags/list"
        );
        assert_eq!(c.host, "localhost:5000");
    }

    #[test]
    fn credentials_go_only_to_the_registry_host() {
        let c = OciClient::new(
            reqwest::Client::new(),
            "https://reg.local:5000",
            Some("u"),
            Some("p".into()),
            Flavor::Generic,
            Arc::default(),
        )
        .unwrap();
        assert!(c.may_send_credentials(&Url::parse("https://reg.local:5000/token").unwrap()));
        assert!(!c.may_send_credentials(&Url::parse("https://auth.example/token").unwrap()));
        assert!(
            c.may_send_credentials(&Url::parse("http://reg.local:5001/token").unwrap()),
            "same host, different port"
        );
    }
}
