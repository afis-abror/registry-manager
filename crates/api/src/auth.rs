//! JWT sessions: login and the [`AuthUser`] extractor.

use axum::extract::{FromRequestParts, State};
use axum::http::request::Parts;
use axum::http::StatusCode;
use axum::Json;
use domain::AuditOutcome;
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};

use crate::audit;
use crate::error::ApiError;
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
    let mut trail = audit::entry("login".into(), &parts);
    let name = req.username.trim();
    trail.username = Some(name.to_owned());
    let user = state.store.find_user_by_username(name).await?;
    let reason = match &user {
        None => Some("unknown user"),
        Some(u) if !storage::password::verify_password(&req.password, &u.password_hash)? => {
            Some("wrong password")
        }
        Some(_) => None,
    };
    trail.user_id = user.as_ref().map(|u| u.id.clone());
    let (Some(user), None) = (user, reason) else {
        let err = ApiError::Unauthorized("invalid username or password".into());
        trail.status = StatusCode::UNAUTHORIZED.as_u16();
        trail.outcome = AuditOutcome::Failure;
        trail.error = Some(err.to_string());
        trail.detail = reason.map(|r| serde_json::json!({ "reason": r }));
        audit::record(&state, trail).await;
        return Err(err);
    };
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
    }))
}

/// `GET /api/me`: who is signed in and what their grants allow, so the UI
/// can disable what the server would refuse.
pub async fn me(
    AuthUser(claims): AuthUser,
    axum::Extension(perms): axum::Extension<domain::Permissions>,
) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "username": claims.username,
        "role": claims.role,
        "admin": perms.admin,
        "grants": perms.grants,
    }))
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
}
