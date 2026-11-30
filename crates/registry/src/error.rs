//! Errors a provider can return.

use thiserror::Error;

/// Result alias using [`RegistryError`].
pub type RegistryResult<T> = Result<T, RegistryError>;

/// A provider call failed.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum RegistryError {
    /// The credentials were rejected (HTTP 401/403).
    #[error("provider rejected the credentials: {0}")]
    Unauthorized(String),
    /// The registry, repository, or artifact does not exist.
    #[error("not found: {0}")]
    NotFound(String),
    /// The request was invalid (HTTP 400/422).
    #[error("invalid request: {0}")]
    BadRequest(String),
    /// Rate limited and retries ran out.
    #[error("rate limited by the provider")]
    RateLimited,
    /// The provider does not implement this operation.
    #[error("{0} is not supported by this provider")]
    Unsupported(&'static str),
    /// Any other upstream failure.
    #[error("provider error: {0}")]
    Upstream(String),
    /// Network or decoding failure.
    #[error("transport error: {0}")]
    Transport(String),
}
