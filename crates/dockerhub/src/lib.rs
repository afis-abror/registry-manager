//! Docker Hub as a [`registry::RegistryProvider`].
//!
//! Built on the documented Hub API (`docs.docker.com/reference/api/hub/latest.yaml`):
//! a username plus personal access token is exchanged for a ten-minute JWT at
//! `POST /v2/auth/token`. Namespaces play the part of registries. The API has
//! no documented delete or description update, so this provider is read-only.

mod client;
mod provider;
mod wire;

pub use client::{DockerHubClient, TokenCache};

/// Hub API base URL.
pub const DEFAULT_API_BASE: &str = "https://hub.docker.com";

/// What Docker Hub supports here: browsing only.
pub const CAPABILITIES: registry::Capabilities = registry::Capabilities {
    delete_images: false,
    delete_repositories: false,
    manage_registries: false,
    repository_description: false,
    robots: false,
    retention: false,
    docker_credentials: false,
};
