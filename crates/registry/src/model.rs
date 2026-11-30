//! Provider-neutral registry types, serialized as-is to the UI.

use serde::{Deserialize, Serialize};

/// Cursor pagination request.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Page {
    /// Items per page; the provider clamps it.
    pub per_page: Option<u32>,
    /// Opaque cursor from a previous [`Paged`].
    pub cursor: Option<String>,
}

/// One page of results.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Paged<T> {
    /// The items on this page.
    pub items: Vec<T>,
    /// Total item count, when the provider reports it.
    pub total: Option<u64>,
    /// Cursor for the next page, `None` on the last page.
    pub next_cursor: Option<String>,
    /// Cursor for the previous page, `None` on the first page.
    pub prev_cursor: Option<String>,
}

/// What a provider supports beyond listing and deleting images.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "a flat flag set the UI reads directly"
)]
pub struct Capabilities {
    /// Delete artifacts (manifests by digest).
    pub delete_images: bool,
    /// Delete a whole repository. The OCI Distribution API has no such
    /// operation, so registries reached through it can only delete images.
    pub delete_repositories: bool,
    /// Create and delete whole registries.
    pub manage_registries: bool,
    /// Edit a repository description.
    pub repository_description: bool,
    /// List, edit, and delete robot accounts.
    pub robots: bool,
    /// Retention rules, schedule, and runs.
    pub retention: bool,
    /// Issue `docker login` credentials.
    pub docker_credentials: bool,
}

/// A registry (namespace) at the provider.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Registry {
    /// Provider id.
    pub id: String,
    /// Registry name.
    pub name: String,
    /// Pull prefix, such as `sjc.vultrcr.com/myregistry`.
    pub urn: String,
    /// Whether anonymous pulls are allowed, when the provider says.
    pub public: Option<bool>,
    /// Region code.
    pub region: Option<String>,
    /// Creation time as reported by the provider.
    pub created_at: Option<String>,
    /// Bytes stored.
    pub storage_used_bytes: Option<f64>,
    /// Plan storage limit in bytes.
    pub storage_allowed_bytes: Option<f64>,
    /// Monthly price in USD.
    pub monthly_price: Option<f64>,
    /// Root user name for `docker login`. The password is never forwarded.
    pub root_username: Option<String>,
}

/// Input for creating a registry.
#[derive(Debug, Clone, Deserialize)]
pub struct NewRegistry {
    /// Registry name (lowercase letters and digits).
    pub name: String,
    /// Allow anonymous pulls.
    #[serde(default)]
    pub public: bool,
    /// Region code from [`Region::code`].
    pub region: String,
    /// Plan id from [`Plan::id`].
    pub plan: String,
}

/// A region a registry can live in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Region {
    /// Region code passed back on create.
    pub code: String,
    /// Human-readable location.
    pub label: String,
    /// Country code.
    pub country: Option<String>,
    /// Registry host for this region.
    pub base_url: Option<String>,
}

/// A billing plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Plan {
    /// Plan id passed back on create.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Storage limit in MB.
    pub max_storage_mb: u64,
    /// Monthly price in USD.
    pub monthly_price: u64,
}

/// An image repository inside a registry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Repository {
    /// Identifier the provider expects in repository URLs. Vultr uses
    /// base64url of the name without the registry prefix, not the name.
    pub id: String,
    /// Repository name as the provider reports it. Vultr includes the
    /// registry name (`ngsid/team/app`).
    pub name: String,
    /// Free-text description.
    pub description: String,
    /// Creation time.
    pub created_at: Option<String>,
    /// Last update.
    pub updated_at: Option<String>,
    /// Total pulls, when the provider counts them (the OCI Distribution API
    /// does not).
    pub pull_count: Option<u64>,
    /// Number of artifacts (manifests), when the provider reports it.
    pub artifact_count: Option<u64>,
    /// Archived: kept and pullable, but closed to pushes (Docker Hub).
    pub archived: bool,
}

/// A pushed manifest. Several tags can point at one artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Artifact {
    /// Manifest digest (`sha256:...`).
    pub digest: String,
    /// Artifact kind, such as `IMAGE`.
    pub kind: Option<String>,
    /// Manifest media type.
    pub media_type: Option<String>,
    /// Size in bytes.
    pub size_bytes: u64,
    /// Tags pointing at this digest.
    pub tags: Vec<Tag>,
    /// Push time.
    pub pushed_at: Option<String>,
    /// Last pull time.
    pub pulled_at: Option<String>,
    /// OS and CPU of each image in it, attestations left out. `None` when
    /// the provider does not report them. An image index media type alone
    /// does not mean several platforms: buildx wraps a single-platform image
    /// in an index to attach its provenance.
    pub platforms: Option<Vec<Platform>>,
}

/// One OS and CPU an artifact runs on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Platform {
    /// Operating system, such as `linux`.
    pub os: String,
    /// CPU architecture, such as `amd64`.
    pub architecture: String,
    /// CPU variant, such as `v8` for `arm64`.
    pub variant: Option<String>,
    /// Compressed size of this platform's image in bytes.
    pub size_bytes: Option<u64>,
}

/// A tag on an artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Tag {
    /// Tag name.
    pub name: String,
    /// Whether the tag is protected from overwrite and delete.
    pub immutable: bool,
    /// Push time.
    pub pushed_at: Option<String>,
    /// Last pull time.
    pub pulled_at: Option<String>,
}

/// A robot (machine) account. Its secret is never forwarded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Robot {
    /// Robot name, used as the login.
    pub name: String,
    /// Description.
    pub description: String,
    /// Whether the robot is disabled.
    pub disabled: bool,
    /// Lifetime in days; `-1` never expires.
    pub duration: i64,
    /// Creation time.
    pub created_at: Option<String>,
    /// Granted permissions.
    pub permissions: Vec<RobotPermission>,
}

/// One permission block of a robot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RobotPermission {
    /// Scope kind, such as `project`.
    pub kind: String,
    /// Scope namespace.
    pub namespace: String,
    /// `action:resource` pairs that are allowed, such as `pull:repository`.
    pub access: Vec<String>,
}

/// Changes to a robot; `None` leaves a field as it is.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct RobotUpdate {
    /// New description.
    pub description: Option<String>,
    /// Disable or enable.
    pub disabled: Option<bool>,
    /// New lifetime in days; `-1` never expires.
    pub duration: Option<i64>,
}

/// A tag retention rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RetentionRule {
    /// Rule id.
    pub id: i64,
    /// Whether the rule is paused.
    pub disabled: bool,
    /// Action, normally `retain`.
    pub action: String,
    /// Rule template, such as `latestPushedK`.
    pub template: String,
    /// The rule's numeric parameter (count or days), when it has one.
    pub param: Option<i64>,
    /// Repository selectors.
    pub repositories: Vec<Selector>,
    /// Tag selectors.
    pub tags: Vec<Selector>,
}

/// A pattern match used by a retention rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Selector {
    /// `matches` or `excludes`.
    pub decoration: String,
    /// Selector kind, such as `doublestar`.
    pub kind: String,
    /// Glob pattern.
    pub pattern: String,
}

/// Input for a new retention rule.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewRetentionRule {
    /// Rule template, such as `latestPushedK` or `nDaysSinceLastPush`.
    pub rule_type: String,
    /// Count or days for the template.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// `matches` or `excludes` for the repository pattern.
    pub repository_action: String,
    /// Repository glob, such as `**`.
    pub repository_match: String,
    /// `matches` or `excludes` for the tag pattern.
    pub tag_action: String,
    /// Tag glob, such as `**`.
    pub tag_match: String,
    /// Whether untagged artifacts are included.
    #[serde(default)]
    pub untagged: bool,
}

/// When retention runs automatically.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RetentionSchedule {
    /// Cron expression.
    pub schedule: String,
    /// Next run time.
    pub next_scheduled_time: Option<String>,
}

/// A retention run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RetentionExecution {
    /// Start time.
    pub start_time: Option<String>,
    /// End time.
    pub end_time: Option<String>,
    /// What started it, such as `MANUAL`.
    pub trigger: Option<String>,
    /// Whether nothing was actually deleted.
    pub dry_run: bool,
}

/// Options for issuing `docker login` credentials.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct DockerCredentialsRequest {
    /// Lifetime in seconds; the provider default applies when `None`.
    pub expiry_seconds: Option<u64>,
    /// Grant push as well as pull.
    #[serde(default)]
    pub read_write: bool,
}
