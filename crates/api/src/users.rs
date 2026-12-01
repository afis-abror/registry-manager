//! User management (admin only, enforced by [`crate::authorize`]).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use domain::{Grant, User, UserRole};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::audit::AuditNote;
use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

/// A user without the password hash.
#[derive(Debug, Serialize)]
pub struct UserView {
    /// User id.
    pub id: String,
    /// Login name.
    pub username: String,
    /// `admin` or `user`.
    pub role: UserRole,
    /// Number of grants; admins need none.
    pub grants: usize,
    /// Creation time (epoch millis).
    pub created_at: i64,
}

async fn view(state: &AppState, user: User) -> ApiResult<UserView> {
    let grants = state.store.list_grants(&user.id).await?.len();
    Ok(UserView {
        id: user.id,
        username: user.username,
        role: user.role,
        grants,
        created_at: user.created_at,
    })
}

const MIN_PASSWORD: usize = 8;

fn check_password(p: &str) -> ApiResult<()> {
    if p.chars().count() < MIN_PASSWORD {
        return Err(ApiError::BadRequest(format!(
            "password must be at least {MIN_PASSWORD} characters"
        )));
    }
    Ok(())
}

/// `GET /api/users`.
///
/// # Errors
///
/// Returns 500 on a database failure.
pub async fn list(State(state): State<AppState>) -> ApiResult<Json<Vec<UserView>>> {
    let mut out = Vec::new();
    for u in state.store.list_users().await? {
        out.push(view(&state, u).await?);
    }
    Ok(Json(out))
}

/// `POST /api/users` body.
#[derive(Deserialize)]
pub struct NewUser {
    /// Login name.
    pub username: String,
    /// Initial password.
    pub password: String,
    /// Defaults to `user`.
    #[serde(default)]
    pub role: Option<UserRole>,
}

/// `POST /api/users`.
///
/// # Errors
///
/// Returns 400 for a short password and 409 for a taken username.
pub async fn create(
    State(state): State<AppState>,
    Json(input): Json<NewUser>,
) -> ApiResult<(StatusCode, Extension<AuditNote>, Json<UserView>)> {
    check_password(&input.password)?;
    let user = state
        .store
        .create_user(
            &input.username,
            &input.password,
            input.role.unwrap_or(UserRole::User),
        )
        .await?;
    let note = AuditNote {
        target: Some(user.username.clone()),
        detail: Some(json!({ "role": user.role })),
        ..AuditNote::default()
    };
    Ok((
        StatusCode::CREATED,
        Extension(note),
        Json(view(&state, user).await?),
    ))
}

/// `PUT /api/users/{uid}` body; omitted fields stay as they are.
#[derive(Deserialize)]
pub struct UserUpdate {
    /// New role.
    #[serde(default)]
    pub role: Option<UserRole>,
    /// New password (an admin reset).
    #[serde(default)]
    pub password: Option<String>,
}

/// `PUT /api/users/{uid}`. A role change ends the user's current session.
///
/// # Errors
///
/// Returns 404 for an unknown user and 409 when the last admin would lose the
/// role.
pub async fn update(
    State(state): State<AppState>,
    Path(uid): Path<String>,
    Json(input): Json<UserUpdate>,
) -> ApiResult<(Extension<AuditNote>, Json<UserView>)> {
    if let Some(p) = &input.password {
        check_password(p)?;
    }
    let mut user = state
        .store
        .get_user(&uid)
        .await?
        .ok_or_else(|| ApiError::NotFound("user not found".into()))?;
    if let Some(role) = input.role {
        user = state.store.set_role(&uid, role).await?;
    }
    if let Some(p) = &input.password {
        state.store.set_password(&uid, p).await?;
    }
    let note = AuditNote::detail(json!({
        "role": input.role,
        "password_reset": input.password.is_some(),
    }));
    Ok((Extension(note), Json(view(&state, user).await?)))
}

/// `DELETE /api/users/{uid}`.
///
/// # Errors
///
/// Returns 400 for your own account, 404 for an unknown user, and 409 for the
/// last admin.
pub async fn delete(
    State(state): State<AppState>,
    AuthUser(me): AuthUser,
    Path(uid): Path<String>,
) -> ApiResult<StatusCode> {
    if me.sub == uid {
        return Err(ApiError::BadRequest(
            "you cannot delete your own account".into(),
        ));
    }
    state.store.delete_user(&uid).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/users/{uid}/grants`.
///
/// # Errors
///
/// Returns 500 on a database failure.
pub async fn grants(
    State(state): State<AppState>,
    Path(uid): Path<String>,
) -> ApiResult<Json<Vec<Grant>>> {
    Ok(Json(state.store.list_grants(&uid).await?))
}

/// `PUT /api/users/{uid}/grants`: replace every grant of the user.
///
/// # Errors
///
/// Returns 404 for an unknown user or provider.
pub async fn set_grants(
    State(state): State<AppState>,
    Path(uid): Path<String>,
    Json(input): Json<Vec<Grant>>,
) -> ApiResult<(Extension<AuditNote>, Json<Vec<Grant>>)> {
    let grants = state.store.replace_grants(&uid, &input).await?;
    let note = AuditNote::detail(json!({ "grants": grants }));
    Ok((Extension(note), Json(grants)))
}
