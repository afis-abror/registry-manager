//! Route-level authorization: every API route states what it needs, and the
//! signed-in user's [`Permissions`] decide.

use axum::extract::{FromRequestParts, MatchedPath, RawPathParams, State};
use axum::http::Method;
use axum::response::IntoResponse;
use domain::{Access, Permissions, UserRole};

use crate::audit;
use crate::auth::AuthUser;
use crate::error::ApiError;
use crate::state::AppState;

/// What a route needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Need {
    /// No token.
    Public,
    /// Any signed-in user; the handler filters what it returns.
    SignedIn,
    /// An administrator.
    Admin,
    /// Some read access on the provider.
    SeeProvider,
    /// A grant on the whole provider.
    ProviderWide(Access),
    /// A grant on the registry or its provider.
    Registry(Access),
}

const REG: &str = "/api/providers/{pid}/registries/{rid}";

/// The requirement of `method` on the route pattern `path`. Unknown routes
/// need an admin, so a route added without a rule fails closed.
pub(crate) fn need(method: &Method, path: &str) -> Need {
    let read = *method == Method::GET || *method == Method::HEAD;
    match path {
        "/health" | "/auth/login" => Need::Public,
        "/api/me"
        | "/api/me/password"
        | "/api/logout"
        | "/api/provider-kinds"
        | "/api/oauth/config" => Need::SignedIn,
        "/api/providers" if read => Need::SignedIn,
        "/api/providers/{pid}" if read => Need::SeeProvider,
        "/api/providers/{pid}/registries" if read => Need::SeeProvider,
        "/api/providers/{pid}/registries" => Need::ProviderWide(Access::Write),
        // Only the create registry dialog reads these.
        "/api/providers/{pid}/regions" | "/api/providers/{pid}/plans" if read => {
            Need::ProviderWide(Access::Write)
        }
        p if p == REG || p.starts_with(&format!("{REG}/")) => Need::Registry(if read {
            Access::Read
        } else if *method == Method::DELETE {
            Access::Delete
        } else {
            Access::Write
        }),
        _ => Need::Admin,
    }
}

/// Check the route's [`Need`] and leave the user's [`Permissions`] in the
/// request extensions for handlers that filter lists. Every request that is
/// not a read goes on the audit trail, refused or not.
///
/// # Errors
///
/// Returns 401 without a valid session and 403 when the grants fall short.
pub async fn authorize(
    State(state): State<AppState>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Result<axum::response::Response, ApiError> {
    let (mut parts, body) = request.into_parts();
    let path = parts
        .extensions
        .get::<MatchedPath>()
        .map(|m| m.as_str().to_owned())
        .unwrap_or_default();
    let need = need(&parts.method, &path);
    if need == Need::Public {
        return Ok(next
            .run(axum::extract::Request::from_parts(parts, body))
            .await);
    }

    // No user to name before this point, so a 401 is not recorded.
    let AuthUser(claims) = AuthUser::from_request_parts(&mut parts, &state).await?;
    let role = UserRole::from_db(&claims.role);
    let perms = if role == UserRole::Admin {
        Permissions::admin()
    } else {
        state.store.permissions_of(&claims.sub).await?
    };

    let params = RawPathParams::from_request_parts(&mut parts, &state)
        .await
        .ok();
    let param = |name: &str| {
        params
            .as_ref()
            .and_then(|p| {
                p.iter()
                    .find(|(k, _)| *k == name)
                    .map(|(_, v)| v.to_owned())
            })
            .unwrap_or_default()
    };
    let trail = if audit::audited(&parts.method, &path) {
        Some(audit::begin(&state, &parts, &path, &claims, param).await)
    } else {
        None
    };
    let pid = param("pid");
    let allowed = match need {
        Need::Public | Need::SignedIn => true,
        Need::Admin => perms.admin,
        Need::SeeProvider => perms.sees_provider(&pid),
        Need::ProviderWide(access) => perms.allows(&pid, None, access),
        Need::Registry(access) => perms.allows(&pid, Some(&param("rid")), access),
    };
    let response = if allowed {
        parts.extensions.insert(perms);
        next.run(axum::extract::Request::from_parts(parts, body))
            .await
    } else {
        ApiError::Forbidden(match need {
            Need::Admin => "administrator access required".into(),
            Need::Registry(a) | Need::ProviderWide(a) => {
                format!("you have no {} access here", access_word(a))
            }
            _ => "you have no access to this provider".into(),
        })
        .into_response()
    };
    if let Some(entry) = trail {
        audit::finish(&state, entry, audit::Ended::of(&response)).await;
    }
    Ok(response)
}

fn access_word(a: Access) -> &'static str {
    match a {
        Access::Read => "read",
        Access::Write => "write",
        Access::Delete => "delete",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_map_to_their_needs() {
        let reg = "/api/providers/{pid}/registries/{rid}/repositories/{image}";
        assert_eq!(need(&Method::GET, reg), Need::Registry(Access::Read));
        assert_eq!(need(&Method::PUT, reg), Need::Registry(Access::Write));
        assert_eq!(need(&Method::DELETE, reg), Need::Registry(Access::Delete));
        assert_eq!(need(&Method::DELETE, REG), Need::Registry(Access::Delete));
        assert_eq!(
            need(&Method::POST, "/api/providers/{pid}/registries"),
            Need::ProviderWide(Access::Write)
        );
        assert_eq!(need(&Method::POST, "/api/providers"), Need::Admin);
        assert_eq!(need(&Method::GET, "/api/users"), Need::Admin);
        assert_eq!(need(&Method::GET, "/api/audit"), Need::Admin);
        assert_eq!(need(&Method::POST, "/api/logout"), Need::SignedIn);
        assert_eq!(need(&Method::GET, "/api/providers"), Need::SignedIn);
        assert_eq!(need(&Method::POST, "/auth/login"), Need::Public);
        assert_eq!(
            need(&Method::GET, "/api/something-new"),
            Need::Admin,
            "fails closed"
        );
    }
}
