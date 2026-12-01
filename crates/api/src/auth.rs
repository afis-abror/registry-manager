//! JWT sessions: login and the [`AuthUser`] extractor.

use axum::extract::{FromRequestParts, State};
use axum::http::request::Parts;
use axum::http::StatusCode;
use axum::Json;
use domain::AuditOutcome;
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};

use crate::audit;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

/// Claims inside an access token.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    /// User id.
    pub sub: String,
    /// Login name.
    pub username: String,
    /// `admin` or `user`.
    pub role: String,
    /// Expiry, epoch seconds.
    pub exp: i64,
}

/// Sign `claims`.
///
/// # Errors
///
/// Returns [`ApiError::Internal`] if signing fails.
pub fn encode_token(claims: &Claims, secret: &str) -> Result<String, ApiError> {
    encode(
        &Header::default(),
        claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|e| ApiError::Internal(format!("failed to sign token: {e}")))
}

/// Verify and decode a token.
///
/// # Errors
///
/// Returns [`ApiError::Unauthorized`] for a bad signature or an expired token.
pub fn decode_token(token: &str, secret: &str) -> Result<Claims, ApiError> {
    decode::<Claims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &Validation::default(),
    )
    .map(|d| d.claims)
    .map_err(|_| ApiError::Unauthorized("session expired or invalid".into()))
}
fn bearer(parts_headers: &axum::http::HeaderMap) -> Result<&str, ApiError> {
    parts_headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| ApiError::Unauthorized("missing bearer token".into()))
}

/// Failed-login throttling: past `MAX_FAILURES` failures for a username,
/// each further failure adds `LOCKOUT` of wait, so guessing costs minutes
/// per attempt. In-memory by design.
#[derive(Debug, Default)]
pub struct LoginThrottle {
    state: std::sync::Mutex<std::collections::HashMap<String, u32>>,
}

/// Failures before the lockout starts.
const MAX_FAILURES: u32 = 5;
/// Wait added per failure beyond `MAX_FAILURES`.
const LOCKOUT: std::time::Duration = std::time::Duration::from_secs(10);

impl LoginThrottle {
    /// Seconds the caller must wait, or 0. Counts a failure. A success clears.
    pub(crate) fn check(&self, username: &str, failed: bool) -> u64 {
        let Ok(mut state) = self.state.lock() else {
            return 0;
        };
        if failed {
            let count = state.entry(username.to_owned()).or_insert(0);
            *count += 1;
            LOCKOUT
                .as_secs()
                .saturating_mul(u64::from(count.saturating_sub(MAX_FAILURES)))
        } else {
            state.remove(username);
            0
        }
    }
}

/// A signed-in user. The user must still exist with the same role.
#[derive(Debug, Clone)]
pub struct AuthUser(pub Claims);

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let claims = decode_token(bearer(&parts.headers)?, &state.jwt_secret)?;
        let user = state
            .store
            .get_user(&claims.sub)
            .await?
            .ok_or_else(|| ApiError::Unauthorized("user no longer exists".into()))?;
        if user.role.as_str() != claims.role {
            return Err(ApiError::Unauthorized("user role changed".into()));
        }
        Ok(Self(claims))
    }
}

/// Login body.
#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    /// Login name.
    pub username: String,
    /// Password.
    pub password: String,
}

/// Login response.
#[derive(Debug, Serialize)]
pub struct LoginResponse {
    /// Signed access token.
    pub token: String,
    /// Lifetime in seconds.
    pub expires_in: i64,
    /// Login name.
    pub username: String,
    /// `admin` or `user`.
    pub role: String,
    /// The account is still on the seeded default password.
    pub must_change_password: bool,
}

/// `POST /auth/login`. Every attempt goes on the audit trail with the name
/// that was typed; the password never does.
///
/// # Errors
///
/// Returns 401 for an unknown user or a wrong password.
pub async fn login(
    State(state): State<AppState>,
    parts: Parts,
    Json(req): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, ApiError> {
    let mut trail = audit::entry("login".into(), &parts, &state.trusted_proxies);
    let name = req.username.trim();
    trail.username = Some(name.to_owned());
    // Throttle before any work: a locked-out username costs no Argon2 run.
    let user = if state.login_throttle.check(name, false) > 0 {
        None
    } else {
        state.store.find_user_by_username(name).await?
    };
    let reason = match &user {
        None => Some("unknown user"),
        Some(u) if !storage::password::verify_password(&req.password, &u.password_hash)? => {
            Some("wrong password")
        }
        Some(_) => None,
    };
    trail.user_id = user.as_ref().map(|u| u.id.clone());
    let (Some(user), None) = (user, reason) else {
        let wait = state.login_throttle.check(name, true);
        let err = if wait > 0 {
            ApiError::TooManyRequests(format!("too many failed logins; wait {wait} seconds"))
        } else {
            ApiError::Unauthorized("invalid username or password".into())
        };
        trail.status = err.status_and_code().0.as_u16();
        trail.outcome = AuditOutcome::Failure;
        trail.error = Some(err.to_string());
        trail.detail = reason.map(|r| serde_json::json!({ "reason": r }));
        audit::record(&state, trail).await;
        return Err(err);
    };
    state.login_throttle.check(name, false);
    let claims = Claims {
        sub: user.id,
        username: user.username.clone(),
        role: user.role.as_str().to_owned(),
        exp: chrono::Utc::now().timestamp() + state.access_expiration,
    };
    let token = encode_token(&claims, &state.jwt_secret)?;
    trail.status = StatusCode::OK.as_u16();
    audit::record(&state, trail).await;
    Ok(Json(LoginResponse {
        token,
        expires_in: state.access_expiration,
        username: user.username,
        role: claims.role,
        must_change_password: user.must_change_password,
    }))
}

/// `GET /api/me`: who is signed in and what their grants allow, so the UI
/// can disable what the server would refuse.
pub async fn me(
    State(state): State<AppState>,
    AuthUser(claims): AuthUser,
    axum::Extension(perms): axum::Extension<domain::Permissions>,
) -> ApiResult<Json<serde_json::Value>> {
    let must_change = state
        .store
        .get_user(&claims.sub)
        .await?
        .map(|u| u.must_change_password)
        .unwrap_or(false);
    Ok(Json(serde_json::json!({
        "username": claims.username,
        "role": claims.role,
        "admin": perms.admin,
        "grants": perms.grants,
        "must_change_password": must_change,
    })))
}

/// Password change body.
#[derive(Debug, Deserialize)]
pub struct PasswordChange {
    /// Current password.
    pub current_password: String,
    /// New password, at least 8 characters.
    pub new_password: String,
}

/// `PUT /api/me/password`.
///
/// # Errors
///
/// Returns 400 for a short new password and 401 for a wrong current one.
pub async fn change_password(
    State(state): State<AppState>,
    AuthUser(claims): AuthUser,
    Json(req): Json<PasswordChange>,
) -> Result<StatusCode, ApiError> {
    if req.new_password.chars().count() < 8 {
        return Err(ApiError::BadRequest(
            "new password must be at least 8 characters".into(),
        ));
    }
    let user = state
        .store
        .get_user(&claims.sub)
        .await?
        .ok_or_else(|| ApiError::Unauthorized("user no longer exists".into()))?;
    if !storage::password::verify_password(&req.current_password, &user.password_hash)? {
        return Err(ApiError::Unauthorized("current password is wrong".into()));
    }
    state
        .store
        .set_password(&user.id, &req.new_password)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests may unwrap")]
mod tests {
    use super::*;

    fn claims(exp_offset: i64) -> Claims {
        Claims {
            sub: "u1".into(),
            username: "admin".into(),
            role: "admin".into(),
            exp: chrono::Utc::now().timestamp() + exp_offset,
        }
    }

    #[test]
    fn token_round_trips() {
        let token = encode_token(&claims(60), "s").unwrap();
        assert_eq!(decode_token(&token, "s").unwrap().sub, "u1");
    }

    #[test]
    fn expired_or_foreign_tokens_are_rejected() {
        let expired = encode_token(&claims(-3600), "s").unwrap();
        assert!(decode_token(&expired, "s").is_err());
        let foreign = encode_token(&claims(60), "other").unwrap();
        assert!(decode_token(&foreign, "s").is_err());
    }

    #[test]
    fn login_throttle_locks_after_five_failures_and_success_clears() {
        let t = LoginThrottle::default();
        for _ in 0..5 {
            assert_eq!(t.check("u", true), 0);
        }
        assert_eq!(t.check("u", true), 10);
        assert_eq!(t.check("u", true), 20);
        // Other usernames are unaffected.
        assert_eq!(t.check("v", true), 0);
        // A success clears the counter.
        assert_eq!(t.check("u", false), 0);
        assert_eq!(t.check("u", true), 0);
    }
}
