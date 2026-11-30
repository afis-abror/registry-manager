//! Provider-neutral container registry model and the [`RegistryProvider`]
//! trait each provider crate implements.
//!
//! A new provider (GHCR, Docker Hub, Harbor, ...) is one crate that implements
//! [`RegistryProvider`] and reports what it supports through
//! [`Capabilities`]; the API and UI hide what a provider cannot do.

mod error;
mod model;
mod provider;

pub use error::{RegistryError, RegistryResult};
pub use model::*;
pub use provider::RegistryProvider;
