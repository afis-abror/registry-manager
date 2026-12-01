//! API error type and its HTTP representation.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use registry::RegistryError;
use serde_json::json;
use thiserror::Error;

/// Result alias for handlers.
pub type ApiResult<T> = Result<T, ApiError>;

/// A handler error, rendered as `{"error": "...", "code": "..."}`.
#[derive(Debug, Error)]
pub enum ApiError {
    /// Bad input (400).
    #[error("{0}")]
    BadRequest(String),
    /// Missing or invalid session (401). The UI logs out on this one only.
    #[error("{0}")]
    Unauthorized(String),
    /// Signed in but not allowed (403).
    #[error("{0}")]
    Forbidden(String),
    /// Not found (404).
    #[error("{0}")]
    NotFound(String),
    /// Conflicts with current state (409).
    #[error("{0}")]
    Conflict(String),
    /// The provider rejected our stored credentials (502, code
    /// `provider_unauthorized`). Kept apart from 401 so the UI does not log out.
    #[error("{0}")]
    ProviderAuth(String),
    /// The provider rate limited us (429).
    #[error("{0}")]
    RateLimited(String),
    /// Login throttled (429); the client must wait before retrying.
    #[error("{0}")]
    TooManyRequests(String),
    /// Any other provider failure (502).
    #[error("{0}")]
    Upstream(String),
    /// Unexpected server failure (500).
    #[error("internal error: {0}")]
    Internal(String),
}

impl ApiError {
    pub(crate) fn status_and_code(&self) -> (StatusCode, &'static str) {
        match self {
            Self::BadRequest(_) => (StatusCode::BAD_REQUEST, "bad_request"),
            Self::Unauthorized(_) => (StatusCode::UNAUTHORIZED, "unauthorized"),
            Self::Forbidden(_) => (StatusCode::FORBIDDEN, "forbidden"),
            Self::NotFound(_) => (StatusCode::NOT_FOUND, "not_found"),
            Self::Conflict(_) => (StatusCode::CONFLICT, "conflict"),
            Self::ProviderAuth(_) => (StatusCode::BAD_GATEWAY, "provider_unauthorized"),
            Self::RateLimited(_) | Self::TooManyRequests(_) => {
                (StatusCode::TOO_MANY_REQUESTS, "rate_limited")
            }
            Self::Upstream(_) => (StatusCode::BAD_GATEWAY, "upstream"),
            Self::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = self.status_and_code();
        if status.is_server_error() {
            tracing::error!(error = %self, "api error");
        }
        let message = self.to_string();
        let mut response =
            (status, Json(json!({ "error": message, "code": code }))).into_response();
        response
            .extensions_mut()
            .insert(crate::audit::ErrorText(message));
        response
    }
}

impl From<domain::Error> for ApiError {
    fn from(e: domain::Error) -> Self {
        match e {
            domain::Error::NotFound(m) => Self::NotFound(m),
            domain::Error::Validation(m) => Self::BadRequest(m),
            domain::Error::Conflict(m) => Self::Conflict(m),
            other => Self::Internal(other.to_string()),
        }
    }
}

impl From<RegistryError> for ApiError {
    fn from(e: RegistryError) -> Self {
        let msg = e.to_string();
        match e {
            RegistryError::Unauthorized(_) => Self::ProviderAuth(msg),
            RegistryError::NotFound(_) => Self::NotFound(msg),
            RegistryError::BadRequest(_) | RegistryError::Unsupported(_) => Self::BadRequest(msg),
            RegistryError::RateLimited => Self::RateLimited(msg),
            _ => Self::Upstream(msg),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_credential_errors_never_map_to_401() {
        let e = ApiError::from(RegistryError::Unauthorized("bad key".into()));
        assert_eq!(e.status_and_code().0, StatusCode::BAD_GATEWAY);
        assert_eq!(e.status_and_code().1, "provider_unauthorized");
    }

    #[test]
    fn unsupported_operations_are_client_errors() {
        let e = ApiError::from(RegistryError::Unsupported("robot accounts"));
        assert_eq!(e.status_and_code().0, StatusCode::BAD_REQUEST);
    }
}
