//! [`RegistryProvider`] for Vultr, one method per `/v2/registry*` endpoint.

use async_trait::async_trait;
use registry::{
    Artifact, Capabilities, DockerCredentialsRequest, NewRegistry, NewRetentionRule, Page, Paged,
    Plan, Region, Registry, RegistryError, RegistryProvider, RegistryResult, Repository,
    RetentionExecution, RetentionRule, RetentionSchedule, Robot, RobotUpdate,
};
use reqwest::Method;
use serde::Serialize;
use serde_json::{json, Value};

use crate::wire::{
    paged, ArtifactList, PlanList, RegionList, RegistryList, RepositoryList, RetentionRuleList,
    RobotList, WireExecution, WireRegistry, WireRepository, WireRetentionRule, WireRobot,
    WireSchedule,
};
use crate::VultrClient;

#[derive(Serialize)]
struct RobotUpdateBody<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    disable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    duration: Option<i64>,
}

#[async_trait]
impl RegistryProvider for VultrClient {
    fn capabilities(&self) -> Capabilities {
        crate::CAPABILITIES
    }

    async fn verify(&self) -> RegistryResult<()> {
        let page = Page {
            per_page: Some(1),
            cursor: None,
        };
        self.get::<RegistryList>(self.paged_url(&["registries"], &page))
            .await
            .map(drop)
    }

    async fn list_registries(&self, page: &Page) -> RegistryResult<Paged<Registry>> {
        let list: RegistryList = self.get(self.paged_url(&["registries"], page)).await?;
        Ok(paged(list.registries, list.meta, Registry::from))
    }

    async fn get_registry(&self, registry_id: &str) -> RegistryResult<Registry> {
        let w: WireRegistry = self.get(self.url(&["registry", registry_id])).await?;
        Ok(w.into())
    }

    async fn create_registry(&self, input: &NewRegistry) -> RegistryResult<Registry> {
        let body = json!({
            "name": input.name,
            "public": input.public,
            "region": input.region,
            "plan": input.plan,
        });
        let w: WireRegistry = self
            .send_json(Method::POST, self.url(&["registry"]), &body)
            .await?;
        Ok(w.into())
    }

    async fn delete_registry(&self, registry_id: &str) -> RegistryResult<()> {
        self.send_empty(
            Method::DELETE,
            self.url(&["registry", registry_id]),
            None::<&()>,
        )
        .await
    }

    async fn list_regions(&self) -> RegistryResult<Vec<Region>> {
        let list: RegionList = self.get(self.url(&["registry", "region", "list"])).await?;
        Ok(list.regions.into_iter().map(Region::from).collect())
    }

    async fn list_plans(&self) -> RegistryResult<Vec<Plan>> {
        let list: PlanList = self.get(self.url(&["registry", "plan", "list"])).await?;
        Ok(list.into_plans())
    }

    async fn list_repositories(
        &self,
        registry_id: &str,
        page: &Page,
    ) -> RegistryResult<Paged<Repository>> {
        let url = self.paged_url(&["registry", registry_id, "repositories"], page);
        let list: RepositoryList = self.get(url).await?;
        Ok(paged(list.repositories, list.meta, Repository::from))
    }

    async fn get_repository(&self, registry_id: &str, image: &str) -> RegistryResult<Repository> {
        let url = self.url(&["registry", registry_id, "repository", image]);
        let w: WireRepository = self.get(url).await?;
        Ok(w.into())
    }

    async fn update_repository_description(
        &self,
        registry_id: &str,
        image: &str,
        description: &str,
    ) -> RegistryResult<Repository> {
        let url = self.url(&["registry", registry_id, "repository", image]);
        let w: WireRepository = self
            .send_json(Method::PUT, url, &json!({ "description": description }))
            .await?;
        Ok(w.into())
    }

    async fn delete_repository(&self, registry_id: &str, image: &str) -> RegistryResult<()> {
        let url = self.url(&["registry", registry_id, "repository", image]);
        self.send_empty(Method::DELETE, url, None::<&()>).await
    }

    async fn list_artifacts(
        &self,
        registry_id: &str,
        image: &str,
        page: &Page,
    ) -> RegistryResult<Paged<Artifact>> {
        let url = self.paged_url(
            &["registry", registry_id, "repository", image, "artifacts"],
            page,
        );
        let list: ArtifactList = self.get(url).await?;
        Ok(paged(list.artifacts, list.meta, Artifact::from))
    }

    async fn delete_artifact(
        &self,
        registry_id: &str,
        image: &str,
        digest: &str,
    ) -> RegistryResult<()> {
        if !digest.starts_with("sha256:") {
            return Err(RegistryError::BadRequest(
                "an artifact is deleted by its sha256 digest".into(),
            ));
        }
        let url = self.url(&[
            "registry",
            registry_id,
            "repository",
            image,
            "artifact",
            digest,
        ]);
        self.send_empty(Method::DELETE, url, None::<&()>).await
    }

    async fn docker_credentials(
        &self,
        registry_id: &str,
        request: DockerCredentialsRequest,
    ) -> RegistryResult<Value> {
        let mut url = self.url(&["registry", registry_id, "docker-credentials"]);
        {
            let mut q = url.query_pairs_mut();
            if let Some(s) = request.expiry_seconds {
                q.append_pair("expiry_seconds", &s.to_string());
            }
            q.append_pair(
                "read_write",
                if request.read_write { "true" } else { "false" },
            );
        }
        let body = self.send(Method::OPTIONS, url, None::<&()>).await?;
        serde_json::from_slice(&body)
            .map_err(|e| RegistryError::Transport(format!("unexpected Vultr response: {e}")))
    }

    async fn list_robots(&self, registry_id: &str, page: &Page) -> RegistryResult<Paged<Robot>> {
        let url = self.paged_url(&["registry", registry_id, "robots"], page);
        let list: RobotList = self.get(url).await?;
        Ok(paged(list.robots, list.meta, Robot::from))
    }

    async fn update_robot(
        &self,
        registry_id: &str,
        name: &str,
        update: &RobotUpdate,
    ) -> RegistryResult<Robot> {
        let body = RobotUpdateBody {
            description: update.description.as_deref(),
            disable: update.disabled,
            duration: update.duration,
        };
        let url = self.url(&["registry", registry_id, "robot", name]);
        let w: WireRobot = self.send_json(Method::PUT, url, &body).await?;
        Ok(w.into())
    }

    async fn delete_robot(&self, registry_id: &str, name: &str) -> RegistryResult<()> {
        let url = self.url(&["registry", registry_id, "robot", name]);
        self.send_empty(Method::DELETE, url, None::<&()>).await
    }

    async fn list_retention_rules(
        &self,
        registry_id: &str,
        page: &Page,
    ) -> RegistryResult<Paged<RetentionRule>> {
        let url = self.paged_url(&["registry", registry_id, "retention", "rules"], page);
        // A registry that never had a rule has no policy yet, and Vultr answers
        // 404 "Registry does not have a Retention Policy" (seen on a live
        // account) rather than an empty list.
        let list: RetentionRuleList = match self.get(url).await {
            Err(RegistryError::NotFound(msg)) if msg.contains("Retention Policy") => {
                return Ok(Paged {
                    items: Vec::new(),
                    total: Some(0),
                    next_cursor: None,
                    prev_cursor: None,
                });
            }
            other => other?,
        };
        Ok(paged(list.retention_rules, list.meta, RetentionRule::from))
    }

    async fn create_retention_rule(
        &self,
        registry_id: &str,
        rule: &NewRetentionRule,
    ) -> RegistryResult<RetentionRule> {
        let url = self.url(&["registry", registry_id, "retention", "rules"]);
        let w: WireRetentionRule = self.send_json(Method::POST, url, rule).await?;
        Ok(w.into())
    }

    async fn set_retention_rule_disabled(
        &self,
        registry_id: &str,
        rule_id: i64,
        disabled: bool,
    ) -> RegistryResult<RetentionRule> {
        let id = rule_id.to_string();
        let url = self.url(&["registry", registry_id, "retention", "rules", &id]);
        let w: WireRetentionRule = self
            .send_json(Method::PUT, url, &json!({ "disabled": disabled }))
            .await?;
        Ok(w.into())
    }

    async fn delete_retention_rule(&self, registry_id: &str, rule_id: i64) -> RegistryResult<()> {
        let id = rule_id.to_string();
        let url = self.url(&["registry", registry_id, "retention", "rules", &id]);
        self.send_empty(Method::DELETE, url, None::<&()>).await
    }

    async fn set_retention_schedule(
        &self,
        registry_id: &str,
        cron: &str,
    ) -> RegistryResult<RetentionSchedule> {
        let url = self.url(&["registry", registry_id, "retention", "schedule"]);
        let w: WireSchedule = self
            .send_json(Method::PUT, url, &json!({ "cron": cron }))
            .await?;
        Ok(w.into())
    }

    async fn run_retention(
        &self,
        registry_id: &str,
        dry_run: bool,
    ) -> RegistryResult<RetentionExecution> {
        let url = self.url(&["registry", registry_id, "retention", "executions"]);
        let w: WireExecution = self
            .send_json(Method::POST, url, &json!({ "dry_run": dry_run }))
            .await?;
        Ok(w.into())
    }
}
