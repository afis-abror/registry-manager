//! Vultr Container Registry provider.
//!
//! [`VultrClient`] talks to the Vultr API v2 (`/v2/registry*`) with a bearer
//! token, which is either a personal API key or an OAuth2 access token from
//! [`oauth`]. Endpoint paths follow the official `govultr` client.

mod client;
pub mod oauth;
mod provider;
mod rate;
mod wire;

pub use client::VultrClient;
pub use rate::RateLimiter;

/// Everything Vultr supports beyond listing and deleting images.
pub const CAPABILITIES: registry::Capabilities = registry::Capabilities {
    delete_images: true,
    delete_repositories: true,
    manage_registries: true,
    repository_description: true,
    robots: true,
    retention: true,
    docker_credentials: true,
};
