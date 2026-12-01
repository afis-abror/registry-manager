//! Core types shared by every crate: configuration, users, providers, the
//! audit trail, errors.

pub mod access;
pub mod audit;
pub mod config;
pub mod error;
pub mod provider;
pub mod user;

pub use access::{Access, Grant, Permissions};
pub use audit::{AuditEntry, AuditOutcome, AuditQuery};
pub use config::{
    AppConfig, AuditConfig, DatabaseConfig, DockerHubConfig, JwtConfig, OAuthApp, ServerConfig,
    VultrConfig,
};
pub use error::{Error, Result};
pub use provider::{AuthMethod, Provider, ProviderKind};
pub use user::{User, UserRole};
