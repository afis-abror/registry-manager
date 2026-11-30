//! Registries reached through the OCI Distribution API, as a
//! [`registry::RegistryProvider`].
//!
//! The generic flavor works with any registry that implements the spec
//! (CNCF Distribution / `registry:2`, Harbor, GitLab, ...): repositories come
//! from `GET /v2/_catalog`, tags from `GET /v2/<name>/tags/list`, and digest,
//! size, platforms, and build time from each tag's manifest and config blob.
//! The spec has no repository delete, no descriptions, and no pull counts.
//!
//! The zot flavor asks zot's search extension (`POST /v2/_zot/ext/search`,
//! GraphQL) instead, which returns push and pull times, sizes, platforms, and
//! download counts in one query, and falls back to the generic calls when the
//! extension is off.
//!
//! Authentication follows the registry's `WWW-Authenticate` challenge: none,
//! HTTP Basic, or a bearer token from the challenge's realm.

mod cache;
mod client;
mod provider;
mod wire;
mod zot;

pub use cache::OciCache;
pub use client::{Flavor, OciClient};

/// The id of the one registry an OCI provider has. The Distribution API has
/// no namespaces above repositories, so the whole server is one registry.
pub const REGISTRY_ID: &str = "default";

/// What an OCI registry supports here.
pub const CAPABILITIES: registry::Capabilities = registry::Capabilities {
    // Works when the registry allows it (`REGISTRY_STORAGE_DELETE_ENABLED`
    // for `registry:2`); a refusal is reported as such.
    delete_images: true,
    delete_repositories: false,
    manage_registries: false,
    repository_description: false,
    robots: false,
    retention: false,
    docker_credentials: false,
};
