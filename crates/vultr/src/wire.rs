//! Vultr JSON shapes and their conversion to [`registry`] types. Fields are
//! lenient (`default`) because Vultr omits empty values.

use std::collections::BTreeMap;

use registry::{
    Artifact, Paged, Plan, Region, Registry, Repository, RetentionExecution, RetentionRule,
    RetentionSchedule, Robot, RobotPermission, Selector, Tag,
};
use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Default, Deserialize)]
pub(crate) struct Meta {
    pub total: Option<u64>,
    #[serde(default)]
    pub links: Links,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct Links {
    #[serde(default)]
    pub next: String,
    #[serde(default)]
    pub prev: String,
}

/// Wrap converted items with the cursors; Vultr sends `""` for "no page".
pub(crate) fn paged<W, T>(items: Vec<W>, meta: Option<Meta>, convert: fn(W) -> T) -> Paged<T> {
    let meta = meta.unwrap_or_default();
    let cursor = |s: String| (!s.is_empty()).then_some(s);
    Paged {
        items: items.into_iter().map(convert).collect(),
        total: meta.total,
        next_cursor: cursor(meta.links.next),
        prev_cursor: cursor(meta.links.prev),
    }
}

fn non_empty(s: String) -> Option<String> {
    (!s.is_empty()).then_some(s)
}

#[derive(Debug, Deserialize)]
pub(crate) struct RegistryList {
    #[serde(default)]
    pub registries: Vec<WireRegistry>,
    pub meta: Option<Meta>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireRegistry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub urn: String,
    #[serde(default)]
    pub public: bool,
    #[serde(default)]
    pub date_created: String,
    #[serde(default)]
    pub storage: Option<WireStorage>,
    #[serde(default)]
    pub root_user: Option<WireRootUser>,
    #[serde(default)]
    pub metadata: Option<WireMetadata>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireStorage {
    pub used: Option<WireBytes>,
    pub allowed: Option<WireBytes>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireBytes {
    pub bytes: Option<f64>,
}

/// Vultr also returns the root password here; it is not deserialized.
#[derive(Debug, Deserialize)]
pub(crate) struct WireRootUser {
    #[serde(default)]
    pub username: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireMetadata {
    pub region: Option<WireRegion>,
    pub subscription: Option<WireSubscription>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireSubscription {
    pub billing: Option<WireBilling>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireBilling {
    pub monthly_price: Option<f64>,
}

impl From<WireRegistry> for Registry {
    fn from(w: WireRegistry) -> Self {
        let (used, allowed) = match w.storage {
            Some(s) => (
                s.used.and_then(|b| b.bytes),
                s.allowed.and_then(|b| b.bytes),
            ),
            None => (None, None),
        };
        let (region, monthly_price) = match w.metadata {
            Some(m) => (
                m.region.map(|r| r.name),
                m.subscription
                    .and_then(|s| s.billing)
                    .and_then(|b| b.monthly_price),
            ),
            None => (None, None),
        };
        Self {
            id: w.id,
            name: w.name,
            urn: w.urn,
            public: Some(w.public),
            region,
            created_at: non_empty(w.date_created),
            storage_used_bytes: used,
            storage_allowed_bytes: allowed,
            monthly_price,
            root_username: w.root_user.and_then(|u| non_empty(u.username)),
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct RegionList {
    #[serde(default)]
    pub regions: Vec<WireRegion>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireRegion {
    pub name: String,
    #[serde(default)]
    pub base_url: String,
    pub data_center: Option<WireDataCenter>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireDataCenter {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub country: String,
}

impl From<WireRegion> for Region {
    fn from(w: WireRegion) -> Self {
        let (label, country) = match w.data_center {
            Some(dc) => (non_empty(dc.name), non_empty(dc.country)),
            None => (None, None),
        };
        Self {
            label: label.unwrap_or_else(|| w.name.clone()),
            code: w.name,
            country,
            base_url: non_empty(w.base_url),
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct PlanList {
    #[serde(default)]
    pub plans: BTreeMap<String, WirePlan>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WirePlan {
    #[serde(default)]
    pub vanity_name: String,
    #[serde(default)]
    pub max_storage_mb: u64,
    #[serde(default)]
    pub monthly_price: u64,
}

impl PlanList {
    /// Plans sorted from cheapest to most expensive.
    pub(crate) fn into_plans(self) -> Vec<Plan> {
        let mut plans: Vec<Plan> = self
            .plans
            .into_iter()
            .map(|(id, p)| Plan {
                name: non_empty(p.vanity_name).unwrap_or_else(|| id.clone()),
                id,
                max_storage_mb: p.max_storage_mb,
                monthly_price: p.monthly_price,
            })
            .collect();
        plans.sort_by_key(|p| p.monthly_price);
        plans
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct RepositoryList {
    #[serde(default)]
    pub repositories: Vec<WireRepository>,
    pub meta: Option<Meta>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireRepository {
    pub name: String,
    #[serde(default)]
    pub image: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub added_at: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub pull_count: u64,
    #[serde(default)]
    pub artifact_count: u64,
}

impl From<WireRepository> for Repository {
    fn from(w: WireRepository) -> Self {
        Self {
            id: w.image,
            name: w.name,
            description: w.description,
            created_at: non_empty(w.added_at),
            updated_at: non_empty(w.updated_at),
            pull_count: Some(w.pull_count),
            artifact_count: Some(w.artifact_count),
            archived: false,
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct ArtifactList {
    #[serde(default)]
    pub artifacts: Vec<WireArtifact>,
    pub meta: Option<Meta>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireArtifact {
    pub digest: String,
    #[serde(default)]
    pub artifact_type: String,
    #[serde(default, rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub manifest_media_type: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub tags: Option<Vec<WireTag>>,
    #[serde(default)]
    pub push_time: String,
    #[serde(default)]
    pub pull_time: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireTag {
    pub name: String,
    #[serde(default)]
    pub immutable: bool,
    #[serde(default)]
    pub push_time: String,
    #[serde(default)]
    pub pull_time: String,
}

/// Harbor reports "never pulled" as the zero time.
fn pulled(s: String) -> Option<String> {
    non_empty(s).filter(|t| !t.starts_with("0001-01-01"))
}

impl From<WireArtifact> for Artifact {
    fn from(w: WireArtifact) -> Self {
        Self {
            digest: w.digest,
            kind: non_empty(w.kind).or_else(|| non_empty(w.artifact_type)),
            media_type: non_empty(w.manifest_media_type),
            size_bytes: w.size,
            tags: w
                .tags
                .unwrap_or_default()
                .into_iter()
                .map(|t| Tag {
                    name: t.name,
                    immutable: t.immutable,
                    pushed_at: non_empty(t.push_time),
                    pulled_at: pulled(t.pull_time),
                })
                .collect(),
            pushed_at: non_empty(w.push_time),
            pulled_at: pulled(w.pull_time),
            // The Vultr API does not list the images inside an index.
            platforms: None,
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct RobotList {
    #[serde(default)]
    pub robots: Vec<WireRobot>,
    pub meta: Option<Meta>,
}

/// Vultr may include the robot secret; it is not deserialized.
#[derive(Debug, Deserialize)]
pub(crate) struct WireRobot {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub disable: bool,
    #[serde(default)]
    pub duration: i64,
    #[serde(default)]
    pub creation_time: String,
    #[serde(default)]
    pub permissions: Option<Vec<WirePermission>>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WirePermission {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub namespace: String,
    #[serde(default)]
    pub access: Option<Vec<WireAccess>>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireAccess {
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub resource: String,
    #[serde(default)]
    pub effect: String,
}

impl From<WireRobot> for Robot {
    fn from(w: WireRobot) -> Self {
        Self {
            name: w.name,
            description: w.description,
            disabled: w.disable,
            duration: w.duration,
            created_at: non_empty(w.creation_time),
            permissions: w
                .permissions
                .unwrap_or_default()
                .into_iter()
                .map(|p| RobotPermission {
                    kind: p.kind,
                    namespace: p.namespace,
                    access: p
                        .access
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|a| a.effect != "deny")
                        .map(|a| format!("{}:{}", a.action, a.resource))
                        .collect(),
                })
                .collect(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct RetentionRuleList {
    #[serde(default)]
    pub retention_rules: Vec<WireRetentionRule>,
    pub meta: Option<Meta>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireRetentionRule {
    pub id: i64,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub template: String,
    #[serde(default)]
    pub params: Option<Value>,
    #[serde(default)]
    pub scope_selector: Option<WireScope>,
    #[serde(default)]
    pub tag_selectors: Option<Vec<WireSelector>>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireScope {
    #[serde(default)]
    pub repository: Option<Vec<WireSelector>>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireSelector {
    #[serde(default)]
    pub decoration: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub pattern: String,
}

fn selectors(list: Option<Vec<WireSelector>>) -> Vec<Selector> {
    list.unwrap_or_default()
        .into_iter()
        .map(|s| Selector {
            decoration: s.decoration,
            kind: s.kind,
            pattern: s.pattern,
        })
        .collect()
}

impl From<WireRetentionRule> for RetentionRule {
    fn from(w: WireRetentionRule) -> Self {
        // Harbor keys the parameter by template name, so take the first number.
        let param = w
            .params
            .as_ref()
            .and_then(Value::as_object)
            .and_then(|m| m.values().find_map(Value::as_i64));
        Self {
            id: w.id,
            disabled: w.disabled,
            action: w.action,
            template: w.template,
            param,
            repositories: selectors(w.scope_selector.and_then(|s| s.repository)),
            tags: selectors(w.tag_selectors),
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireSchedule {
    #[serde(default)]
    pub schedule: String,
    #[serde(default)]
    pub next_scheduled_time: String,
}

impl From<WireSchedule> for RetentionSchedule {
    fn from(w: WireSchedule) -> Self {
        Self {
            schedule: w.schedule,
            next_scheduled_time: non_empty(w.next_scheduled_time),
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireExecution {
    #[serde(default)]
    pub start_time: String,
    #[serde(default)]
    pub end_time: String,
    #[serde(default)]
    pub trigger: String,
    #[serde(default)]
    pub dry_run: bool,
}

impl From<WireExecution> for RetentionExecution {
    fn from(w: WireExecution) -> Self {
        Self {
            start_time: non_empty(w.start_time),
            end_time: non_empty(w.end_time),
            trigger: non_empty(w.trigger),
            dry_run: w.dry_run,
        }
    }
}

/// `{"error": "...", "status": 400}`.
#[derive(Debug, Deserialize)]
pub(crate) struct WireError {
    #[serde(default)]
    pub error: String,
}
