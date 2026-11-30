//! Domain error type.

use thiserror::Error;

/// Result alias using [`Error`].
pub type Result<T> = std::result::Result<T, Error>;

/// Errors raised by storage and domain logic.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum Error {
    /// The requested entity does not exist.
    #[error("{0}")]
    NotFound(String),
    /// Input failed validation.
    #[error("{0}")]
    Validation(String),
    /// A unique constraint or state conflict.
    #[error("{0}")]
    Conflict(String),
    /// A database failure.
    #[error("storage error: {0}")]
    Storage(String),
    /// Encrypting or decrypting a stored secret failed.
    #[error("crypto error: {0}")]
    Crypto(String),
    /// Configuration could not be loaded.
    #[error("config error: {0}")]
    Config(String),
    /// Anything else.
    #[error("{0}")]
    Other(String),
}
