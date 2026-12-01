//! The audit trail. [`crate::authorize::authorize`] records every request
//! that is not a read, including the ones it refuses; login records itself
//! because it runs before there is a user. `GET /api/audit` reads it back.

use std::net::SocketAddr;

use axum::extract::{ConnectInfo, Query, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::Response;
use axum::Json;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use domain::{AuditEntry, AuditOutcome, AuditQuery, ProviderKind};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::auth::{AuthUser, Claims};
use crate::error::ApiResult;
use crate::state::AppState;

const REG: &str = "/api/providers/{pid}/registries/{rid}";

/// What a handler adds to its entry, passed back as a response extension.
/// Never put a secret here.
#[derive(Debug, Clone, Default)]
pub(crate) struct AuditNote {
    /// Overrides the target taken from the path.
    pub target: Option<String>,
    /// The provider, for routes without `{pid}` in the path.
    pub provider_id: Option<String>,
    /// Extra facts.
    pub detail: Option<Value>,
}

impl AuditNote {
    pub(crate) fn detail(detail: Value) -> Self {
        Self {
            detail: Some(detail),
            ..Self::default()
        }
    }
}

/// The message of an [`crate::ApiError`], left on its response for the trail.
#[derive(Debug, Clone)]
pub(crate) struct ErrorText(pub String);

/// Reads are not recorded; login records itself.
pub(crate) fn audited(method: &Method, path: &str) -> bool {
    !matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS) && path != "/auth/login"
}

/// The action name of `method` on the route pattern `path`. A route with no
/// name here is recorded as `METHOD pattern`, so nothing goes unrecorded.
pub(crate) fn action(method: &Method, path: &str) -> String {
    let m = method.as_str();
    let name = match (m, path) {
        ("POST", "/api/logout") => "logout",
        ("PUT", "/api/me/password") => "password.change",
        ("POST", "/api/users") => "user.create",
        ("PUT", "/api/users/{uid}") => "user.update",
        ("DELETE", "/api/users/{uid}") => "user.delete",
        ("PUT", "/api/users/{uid}/grants") => "user.grants",
        ("POST", "/api/providers") => "provider.create",
        ("PUT", "/api/providers/{pid}") => "provider.update",
        ("DELETE", "/api/providers/{pid}") => "provider.delete",
        ("POST", "/api/providers/{pid}/test") => "provider.test",
        ("POST", "/api/providers/{pid}/oauth/start") => "provider.oauth_start",
        ("POST", "/api/oauth/callback") => "provider.oauth_connect",
        ("POST", "/api/providers/{pid}/registries") => "registry.create",
        (_, p) if p.starts_with(REG) => match (m, &p[REG.len()..]) {
            ("DELETE", "") => "registry.delete",
            ("PUT", "/repositories/{image}") => "repository.update",
            ("DELETE", "/repositories/{image}") => "repository.delete",
            ("DELETE", "/repositories/{image}/artifacts/{digest}") => "artifact.delete",
            ("POST", "/docker-credentials") => "docker_credentials.issue",
            ("PUT", "/robots/{name}") => "robot.update",
            ("DELETE", "/robots/{name}") => "robot.delete",
            ("POST", "/retention/rules") => "retention.rule_create",
            ("PUT", "/retention/rules/{rule_id}") => "retention.rule_update",
            ("DELETE", "/retention/rules/{rule_id}") => "retention.rule_delete",
            ("PUT", "/retention/schedule") => "retention.schedule",
            ("POST", "/retention/executions") => "retention.run",
            _ => return format!("{m} {path}"),
        },
        _ => return format!("{m} {path}"),
    };
    name.to_owned()
}

/// Where a request came from. Proxy headers are read only when the request
/// came from a trusted proxy (the loopback/ingress peer), so a client that
/// reaches the server directly cannot forge the IP on its audit entries.
pub(crate) fn client(
    headers: &HeaderMap,
    peer: Option<SocketAddr>,
) -> (Option<String>, Option<String>) {
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|v| !v.is_empty())
    };
    let trusted = peer.is_some_and(|p| p.ip().is_loopback());
    let ip = if trusted {
        header("x-real-ip")
            .or_else(|| {
                header("x-forwarded-for")
                    .and_then(|v| v.split(',').next())
                    .map(str::trim)
            })
            .map(str::to_owned)
            .or_else(|| peer.map(|p| p.ip().to_string()))
    } else {
        peer.map(|p| p.ip().to_string())
    };
    (ip, header("user-agent").map(str::to_owned))
}

/// A fresh entry for a request, before its outcome is known.
pub(crate) fn entry(action: String, parts: &Parts) -> AuditEntry {
    let peer = parts
        .extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0);
    let (ip, user_agent) = client(&parts.headers, peer);
    AuditEntry {
        id: uuid::Uuid::new_v4().to_string(),
        at: chrono::Utc::now().timestamp_millis(),
        user_id: None,
        username: None,
        action,
        outcome: AuditOutcome::Success,
        status: 0,
        method: parts.method.to_string(),
        path: parts.uri.path().to_owned(),
        provider_id: None,
        provider_name: None,
        registry_id: None,
        target: None,
        detail: None,
        error: None,
        ip,
        user_agent,
    }
}

/// The entry for an authorized route, with the names it touches looked up
/// now: a delete would leave nothing to look up afterwards.
pub(crate) async fn begin(
    state: &AppState,
    parts: &Parts,
    path: &str,
    claims: &Claims,
    param: impl Fn(&str) -> String,
) -> AuditEntry {
    let mut e = entry(action(&parts.method, path), parts);
    e.user_id = Some(claims.sub.clone());
    e.username = Some(claims.username.clone());
    let present = |name: &str| Some(param(name)).filter(|v| !v.is_empty());
    let mut vultr = false;
    if let Some(pid) = present("pid") {
        if let Ok(p) = state.store.get_provider(&pid).await {
            vultr = p.kind == ProviderKind::Vultr;
            e.provider_name = Some(p.name);
        }
        e.provider_id = Some(pid);
    }
    e.registry_id = present("rid");
    let image = present("image").map(|id| if vultr { vultr_image_name(&id) } else { id });
    e.target = match (image, present("digest")) {
        (Some(image), Some(digest)) => Some(format!("{image}@{digest}")),
        (Some(image), None) => Some(image),
        _ => present("name").or_else(|| present("rule_id").map(|id| format!("rule {id}"))),
    };
    if let Some(uid) = present("uid") {
        e.target = Some(match state.store.get_user(&uid).await {
            Ok(Some(u)) => u.username,
            _ => uid,
        });
    }
    e
}

/// Vultr's repository id is the base64url of its name; the name reads
/// better on the trail. Anything else is kept as it came.
fn vultr_image_name(id: &str) -> String {
    URL_SAFE_NO_PAD
        .decode(id)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_graphic()))
        .unwrap_or_else(|| id.to_owned())
}

async fn provider_name(state: &AppState, pid: &str) -> Option<String> {
    state.store.get_provider(pid).await.ok().map(|p| p.name)
}

/// How a response ended, copied out of it so no reference to the body is
/// held across an await.
#[derive(Debug)]
pub(crate) struct Ended {
    status: u16,
    error: Option<String>,
    note: Option<AuditNote>,
}

impl Ended {
    pub(crate) fn of(response: &Response) -> Self {
        let ext = response.extensions();
        Self {
            status: response.status().as_u16(),
            error: ext.get::<ErrorText>().map(|t| t.0.clone()),
            note: ext.get::<AuditNote>().cloned(),
        }
    }
}

/// Fill in how the request ended and store the entry.
pub(crate) async fn finish(state: &AppState, mut e: AuditEntry, ended: Ended) {
    e.status = ended.status;
    e.outcome = AuditOutcome::of_status(e.status);
    e.error = ended.error;
    if let Some(note) = ended.note {
        if note.target.is_some() {
            e.target = note.target;
        }
        if e.provider_id.is_none() {
            if let Some(pid) = note.provider_id {
                e.provider_name = provider_name(state, &pid).await;
                e.provider_id = Some(pid);
            }
        }
        e.detail = note.detail;
    }
    record(state, e).await;
}

/// Store an entry. A failed write is logged, not returned: the action it
/// describes has already happened.
pub(crate) async fn record(state: &AppState, e: AuditEntry) {
    let action = e.action.clone();
    if let Err(err) = state.store.record_audit(e).await {
        tracing::error!(%action, error = %err, "audit entry not written");
    }
}

/// `POST /api/logout`. Sessions are stateless tokens, so this only puts the
/// logout on the trail; the UI drops the token.
pub async fn logout(_: AuthUser) -> StatusCode {
    StatusCode::NO_CONTENT
}

/// Query of `GET /api/audit`.
#[derive(Debug, Deserialize)]
pub struct ListParams {
    /// `next_cursor` of the previous page.
    pub cursor: Option<String>,
    /// Page size, 1 to 200; 50 when absent.
    pub limit: Option<u64>,
    /// Exact login name.
    pub user: Option<String>,
    /// An action, or a group ending in `.`, such as `repository.`.
    pub action: Option<String>,
    /// `success`, `failure` or `denied`.
    pub outcome: Option<String>,
    /// Provider id.
    pub provider: Option<String>,
    /// Text anywhere in the user, action, provider, target or IP.
    pub q: Option<String>,
    /// Epoch millis, inclusive.
    pub from: Option<i64>,
    /// Epoch millis, exclusive.
    pub to: Option<i64>,
}

/// A page of the trail.
#[derive(Debug, Serialize)]
pub struct AuditPage {
    /// Newest first.
    pub items: Vec<AuditEntry>,
    /// Pass back as `cursor` for older entries; absent on the last page.
    pub next_cursor: Option<String>,
}

fn parse_cursor(raw: &str) -> Option<(i64, String)> {
    let (at, id) = raw.split_once(':')?;
    Some((at.parse().ok()?, id.to_owned()))
}

fn non_empty(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

/// `GET /api/audit`, admins only.
///
/// # Errors
///
/// Returns 400 for a malformed cursor or outcome.
pub async fn list(
    State(state): State<AppState>,
    Query(p): Query<ListParams>,
) -> ApiResult<Json<AuditPage>> {
    let bad = |what: &str| crate::ApiError::BadRequest(format!("invalid {what}"));
    let before = match non_empty(p.cursor) {
        Some(c) => Some(parse_cursor(&c).ok_or_else(|| bad("cursor"))?),
        None => None,
    };
    let outcome = match non_empty(p.outcome) {
        Some(o) => Some(AuditOutcome::parse(&o).ok_or_else(|| bad("outcome"))?),
        None => None,
    };
    let limit = p.limit.unwrap_or(50).clamp(1, 200);
    let mut items = state
        .store
        .list_audit(&AuditQuery {
            before,
            limit: limit + 1,
            username: non_empty(p.user),
            action: non_empty(p.action),
            outcome,
            provider_id: non_empty(p.provider),
            text: non_empty(p.q),
            from: p.from,
            to: p.to,
        })
        .await?;
    let more = items.len() as u64 > limit;
    items.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    let next_cursor = more
        .then(|| items.last().map(|e| format!("{}:{}", e.at, e.id)))
        .flatten();
    Ok(Json(AuditPage { items, next_cursor }))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests may unwrap")]
mod tests {
    use super::*;

    #[test]
    fn routes_have_action_names() {
        let reg = |s: &str| format!("{REG}{s}");
        assert_eq!(
            action(&Method::DELETE, &reg("/repositories/{image}")),
            "repository.delete"
        );
        assert_eq!(
            action(
                &Method::DELETE,
                &reg("/repositories/{image}/artifacts/{digest}")
            ),
            "artifact.delete"
        );
        assert_eq!(action(&Method::DELETE, REG), "registry.delete");
        assert_eq!(action(&Method::POST, "/api/providers"), "provider.create");
        assert_eq!(
            action(&Method::POST, "/api/new-thing"),
            "POST /api/new-thing"
        );
    }

    #[test]
    fn reads_and_login_are_not_recorded_here() {
        assert!(!audited(&Method::GET, REG));
        assert!(!audited(&Method::POST, "/auth/login"));
        assert!(audited(&Method::DELETE, REG));
        assert!(audited(&Method::POST, "/api/logout"));
    }

    #[test]
    fn proxy_headers_are_trusted_only_from_a_loopback_peer() {
        let peer: SocketAddr = "10.0.0.9:5000".parse().unwrap();
        let loopback: SocketAddr = "127.0.0.1:5000".parse().unwrap();
        let mut h = HeaderMap::new();
        h.insert("x-real-ip", "198.51.100.4".parse().unwrap());
        // Direct peer: headers ignored.
        assert_eq!(client(&h, Some(peer)).0.as_deref(), Some("10.0.0.9"));
        // Loopback peer (the ingress): headers win.
        assert_eq!(
            client(&h, Some(loopback)).0.as_deref(),
            Some("198.51.100.4")
        );
        h.clear();
        h.insert("x-forwarded-for", "203.0.113.7, 10.0.0.2".parse().unwrap());
        assert_eq!(client(&h, Some(loopback)).0.as_deref(), Some("203.0.113.7"));
        // No header from the ingress: fall back to the peer.
        assert_eq!(
            client(&HeaderMap::new(), Some(loopback)).0.as_deref(),
            Some("127.0.0.1")
        );
        // No peer, no headers: no IP.
        assert_eq!(client(&HeaderMap::new(), None).0, None);
    }

    #[test]
    fn vultr_image_ids_read_as_names() {
        assert_eq!(vultr_image_name("c2ltam9zL2JhY2tlbmQ"), "simjos/backend");
        assert_eq!(vultr_image_name("team/app"), "team/app");
        assert_eq!(vultr_image_name("4pyT"), "4pyT", "not ASCII once decoded");
    }

    #[test]
    fn cursors_round_trip() {
        assert_eq!(parse_cursor("1700:abc"), Some((1700, "abc".into())));
        assert_eq!(parse_cursor("x:abc"), None);
        assert_eq!(parse_cursor("1700"), None);
    }
}
