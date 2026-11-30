//! The trait every registry provider implements.

use async_trait::async_trait;
use serde_json::Value;

use crate::{
    Artifact, Capabilities, DockerCredentialsRequest, NewRegistry, NewRetentionRule, Page, Paged,
    Plan, Region, Registry, RegistryError, RegistryResult, Repository, RetentionExecution,
    RetentionRule, RetentionSchedule, Robot, RobotUpdate,
};

/// Operations on one provider account.
///
/// `async_trait` keeps the trait object-safe: the API holds providers as
/// `Box<dyn RegistryProvider>` and picks the implementation at runtime.
/// Optional operations default to [`RegistryError::Unsupported`]; a provider
/// that overrides one also sets the matching [`Capabilities`] flag.
#[async_trait]
pub trait RegistryProvider: Send + Sync {
    /// What this provider supports.
    fn capabilities(&self) -> Capabilities;

    /// Check the credentials with the cheapest authenticated call.
    async fn verify(&self) -> RegistryResult<()>;

    /// List registries.
    async fn list_registries(&self, page: &Page) -> RegistryResult<Paged<Registry>>;

    /// Get one registry.
    async fn get_registry(&self, registry_id: &str) -> RegistryResult<Registry>;

    /// List repositories in a registry.
    async fn list_repositories(
        &self,
        registry_id: &str,
        page: &Page,
    ) -> RegistryResult<Paged<Repository>>;

    /// Get one repository. `image` is [`Repository::id`], here and below.
    async fn get_repository(&self, registry_id: &str, image: &str) -> RegistryResult<Repository>;

    /// Delete a repository and every artifact in it.
    async fn delete_repository(&self, registry_id: &str, image: &str) -> RegistryResult<()>;

    /// List artifacts (with their tags) in a repository.
    async fn list_artifacts(
        &self,
        registry_id: &str,
        image: &str,
        page: &Page,
    ) -> RegistryResult<Paged<Artifact>>;

    /// Delete one artifact by digest. Every tag on it goes with it.
    async fn delete_artifact(
        &self,
        registry_id: &str,
        image: &str,
        digest: &str,
    ) -> RegistryResult<()>;

    /// Create a registry.
    async fn create_registry(&self, _input: &NewRegistry) -> RegistryResult<Registry> {
        Err(RegistryError::Unsupported("creating registries"))
    }

    /// Delete a registry and everything in it.
    async fn delete_registry(&self, _registry_id: &str) -> RegistryResult<()> {
        Err(RegistryError::Unsupported("deleting registries"))
    }

    /// Regions a registry can be created in.
    async fn list_regions(&self) -> RegistryResult<Vec<Region>> {
        Err(RegistryError::Unsupported("listing regions"))
    }

    /// Plans a registry can be created on.
    async fn list_plans(&self) -> RegistryResult<Vec<Plan>> {
        Err(RegistryError::Unsupported("listing plans"))
    }

    /// Change a repository description.
    async fn update_repository_description(
        &self,
        _registry_id: &str,
        _image: &str,
        _description: &str,
    ) -> RegistryResult<Repository> {
        Err(RegistryError::Unsupported(
            "editing repository descriptions",
        ))
    }

    /// Issue `docker login` credentials, returned as a Docker `config.json`.
    async fn docker_credentials(
        &self,
        _registry_id: &str,
        _request: DockerCredentialsRequest,
    ) -> RegistryResult<Value> {
        Err(RegistryError::Unsupported("docker credentials"))
    }

    /// List robot accounts.
    async fn list_robots(&self, _registry_id: &str, _page: &Page) -> RegistryResult<Paged<Robot>> {
        Err(RegistryError::Unsupported("robot accounts"))
    }

    /// Edit a robot account.
    async fn update_robot(
        &self,
        _registry_id: &str,
        _name: &str,
        _update: &RobotUpdate,
    ) -> RegistryResult<Robot> {
        Err(RegistryError::Unsupported("robot accounts"))
    }

    /// Delete a robot account.
    async fn delete_robot(&self, _registry_id: &str, _name: &str) -> RegistryResult<()> {
        Err(RegistryError::Unsupported("robot accounts"))
    }

    /// List retention rules.
    async fn list_retention_rules(
        &self,
        _registry_id: &str,
        _page: &Page,
    ) -> RegistryResult<Paged<RetentionRule>> {
        Err(RegistryError::Unsupported("retention rules"))
    }

    /// Add a retention rule.
    async fn create_retention_rule(
        &self,
        _registry_id: &str,
        _rule: &NewRetentionRule,
    ) -> RegistryResult<RetentionRule> {
        Err(RegistryError::Unsupported("retention rules"))
    }

    /// Pause or resume a retention rule.
    async fn set_retention_rule_disabled(
        &self,
        _registry_id: &str,
        _rule_id: i64,
        _disabled: bool,
    ) -> RegistryResult<RetentionRule> {
        Err(RegistryError::Unsupported("retention rules"))
    }

    /// Delete a retention rule.
    async fn delete_retention_rule(&self, _registry_id: &str, _rule_id: i64) -> RegistryResult<()> {
        Err(RegistryError::Unsupported("retention rules"))
    }

    /// Set the retention cron schedule.
    async fn set_retention_schedule(
        &self,
        _registry_id: &str,
        _cron: &str,
    ) -> RegistryResult<RetentionSchedule> {
        Err(RegistryError::Unsupported("retention rules"))
    }

    /// Run retention now; with `dry_run` nothing is deleted.
    async fn run_retention(
        &self,
        _registry_id: &str,
        _dry_run: bool,
    ) -> RegistryResult<RetentionExecution> {
        Err(RegistryError::Unsupported("retention rules"))
    }
}
