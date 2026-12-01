//! Registry, repository, artifact, robot, and retention handlers. Each one
//! is a thin pass-through to the provider's [`registry::RegistryProvider`].

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use domain::{Access, Permissions};
use registry::{
    Artifact, DockerCredentialsRequest, NewRegistry, NewRetentionRule, Page, Paged, Plan, Region,
    Registry, Repository, RetentionExecution, RetentionRule, RetentionSchedule, Robot, RobotUpdate,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::audit::AuditNote;
use crate::auth::AuthUser;
use crate::connect::with_provider;
use crate::error::{ApiError, ApiResult};
use crate::newest;
use crate::state::AppState;

type Res<T> = ApiResult<Json<T>>;

/// A response with facts for its audit entry.
type Noted<T> = ApiResult<(Extension<AuditNote>, Json<T>)>;

fn noted<T>(detail: Value, value: T) -> (Extension<AuditNote>, Json<T>) {
    (Extension(AuditNote::detail(detail)), Json(value))
}

/// `GET .../regions`.
///
/// # Errors
///
/// Returns the provider's error.
pub async fn regions(
    State(s): State<AppState>,
    _: AuthUser,
    Path(pid): Path<String>,
) -> Res<Vec<Region>> {
    with_provider!(s, pid, |p| p.list_regions()).map(Json)
}

/// `GET .../plans`.
///
/// # Errors
///
/// Returns the provider's error.
pub async fn plans(
    State(s): State<AppState>,
    _: AuthUser,
    Path(pid): Path<String>,
) -> Res<Vec<Plan>> {
    with_provider!(s, pid, |p| p.list_plans()).map(Json)
}

/// `GET .../registries`.
///
/// # Errors
///
/// Returns the provider's error.
pub async fn list_registries(
    State(s): State<AppState>,
    Extension(perms): Extension<Permissions>,
    Path(pid): Path<String>,
    Query(page): Query<Page>,
) -> Res<Paged<Registry>> {
    let mut list = with_provider!(s, pid, |p| p.list_registries(&page))?;
    // Users with grants on single registries see only those.
    if let Some(visible) = perms.visible_registries(&pid) {
        list.items.retain(|r| visible.contains(&r.id));
        list.total = Some(list.items.len() as u64);
    }
    Ok(Json(list))
}

/// `POST .../registries`.
///
/// # Errors
///
/// Returns 400 for an invalid name, or the provider's error.
pub async fn create_registry(
    State(s): State<AppState>,
    _: AuthUser,
    Path(pid): Path<String>,
    Json(input): Json<NewRegistry>,
) -> ApiResult<(StatusCode, Extension<AuditNote>, Json<Registry>)> {
    let name = &input.name;
    let valid = !name.is_empty()
        && name.len() <= 255
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    if !valid {
        return Err(ApiError::BadRequest(
            "registry name must be lowercase letters and digits".into(),
        ));
    }
    let created = with_provider!(s, pid, |p| p.create_registry(&input))?;
    let note = AuditNote {
        target: Some(input.name.clone()),
        detail: Some(json!({
            "registry_id": created.id,
            "region": input.region,
            "plan": input.plan,
            "public": input.public,
        })),
        ..AuditNote::default()
    };
    Ok((StatusCode::CREATED, Extension(note), Json(created)))
}

/// `GET .../registries/{rid}`.
///
/// # Errors
///
/// Returns the provider's error.
pub async fn get_registry(
    State(s): State<AppState>,
    _: AuthUser,
    Path((pid, rid)): Path<(String, String)>,
) -> Res<Registry> {
    with_provider!(s, pid, |p| p.get_registry(&rid)).map(Json)
}

/// `DELETE .../registries/{rid}`.
///
/// # Errors
///
/// Returns the provider's error.
pub async fn delete_registry(
    State(s): State<AppState>,
    _: AuthUser,
    Path((pid, rid)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    with_provider!(s, pid, |p| p.delete_registry(&rid))?;
    tracing::info!(%pid, %rid, "registry deleted");
    Ok(StatusCode::NO_CONTENT)
}

/// `GET .../registries/{rid}/repositories`, most recently updated first.
///
/// # Errors
///
/// Returns the provider's error.
pub async fn list_repositories(
    State(s): State<AppState>,
    _: AuthUser,
    Path((pid, rid)): Path<(String, String)>,
    Query(page): Query<Page>,
) -> Res<Paged<Repository>> {
    let rid = &rid;
    with_provider!(s, pid, |p| newest::list(
        &page,
        |pg: Page| async move { p.list_repositories(rid, &pg).await },
        |r: &Repository| newest::millis(r.updated_at.as_deref()),
        |_| {},
    ))
    .map(Json)
}

/// `GET .../repositories/{image}`. `image` arrives percent-decoded, so
/// `team%2Fapp` is `team/app` here.
///
/// # Errors
///
/// Returns the provider's error.
pub async fn get_repository(
    State(s): State<AppState>,
    _: AuthUser,
    Path((pid, rid, image)): Path<(String, String, String)>,
) -> Res<Repository> {
    with_provider!(s, pid, |p| p.get_repository(&rid, &image)).map(Json)
}

/// Repository description body.
#[derive(Debug, Deserialize)]
pub struct DescriptionInput {
    /// New description.
    pub description: String,
}

/// `PUT .../repositories/{image}`.
///
/// # Errors
///
/// Returns the provider's error.
pub async fn update_repository(
    State(s): State<AppState>,
    _: AuthUser,
    Path((pid, rid, image)): Path<(String, String, String)>,
    Json(input): Json<DescriptionInput>,
) -> Noted<Repository> {
    let repo = with_provider!(s, pid, |p| p.update_repository_description(
        &rid,
        &image,
        &input.description
    ))?;
    Ok(noted(json!({ "description": input.description }), repo))
}

/// `DELETE .../repositories/{image}`.
///
/// # Errors
///
/// Returns the provider's error.
pub async fn delete_repository(
    State(s): State<AppState>,
    _: AuthUser,
    Path((pid, rid, image)): Path<(String, String, String)>,
) -> ApiResult<StatusCode> {
    with_provider!(s, pid, |p| p.delete_repository(&rid, &image))?;
    tracing::info!(%pid, %rid, %image, "repository deleted");
    Ok(StatusCode::NO_CONTENT)
}

/// `GET .../repositories/{image}/artifacts`, most recently pushed first.
///
/// # Errors
///
/// Returns the provider's error.
pub async fn list_artifacts(
    State(s): State<AppState>,
    _: AuthUser,
    Path((pid, rid, image)): Path<(String, String, String)>,
    Query(page): Query<Page>,
) -> Res<Paged<Artifact>> {
    let (rid, image) = (&rid, &image);
    with_provider!(s, pid, |p| newest::list(
        &page,
        |pg: Page| async move { p.list_artifacts(rid, image, &pg).await },
        |a: &Artifact| newest::millis(a.pushed_at.as_deref()),
        newest::merge_artifacts,
    ))
    .map(Json)
}

/// `DELETE .../repositories/{image}/artifacts/{digest}`. Removes every tag
/// on the digest.
///
/// # Errors
///
/// Returns 400 for a non-digest reference, or the provider's error.
pub async fn delete_artifact(
    State(s): State<AppState>,
    _: AuthUser,
    Path((pid, rid, image, digest)): Path<(String, String, String, String)>,
) -> ApiResult<StatusCode> {
    with_provider!(s, pid, |p| p.delete_artifact(&rid, &image, &digest))?;
    tracing::info!(%pid, %rid, %image, %digest, "artifact deleted");
    Ok(StatusCode::NO_CONTENT)
}

/// `POST .../registries/{rid}/docker-credentials`.
///
/// # Errors
///
/// Returns the provider's error.
pub async fn docker_credentials(
    State(s): State<AppState>,
    _: AuthUser,
    Path((pid, rid)): Path<(String, String)>,
    Json(req): Json<DockerCredentialsRequest>,
) -> Noted<Value> {
    // The credentials themselves never reach the trail.
    let detail = json!({ "read_write": req.read_write, "expiry_seconds": req.expiry_seconds });
    let creds = with_provider!(s, pid, |p| p.docker_credentials(&rid, req))?;
    Ok(noted(detail, creds))
}

/// `GET .../registries/{rid}/robots`.
///
/// # Errors
///
/// Returns the provider's error.
pub async fn list_robots(
    State(s): State<AppState>,
    _: AuthUser,
    Path((pid, rid)): Path<(String, String)>,
    Query(page): Query<Page>,
) -> Res<Paged<Robot>> {
    with_provider!(s, pid, |p| p.list_robots(&rid, &page)).map(Json)
}

/// `PUT .../robots/{name}`.
///
/// # Errors
///
/// Returns the provider's error.
pub async fn update_robot(
    State(s): State<AppState>,
    _: AuthUser,
    Path((pid, rid, name)): Path<(String, String, String)>,
    Json(update): Json<RobotUpdate>,
) -> Noted<Robot> {
    let robot = with_provider!(s, pid, |p| p.update_robot(&rid, &name, &update))?;
    let detail = json!({
        "description": update.description,
        "disabled": update.disabled,
        "duration": update.duration,
    });
    Ok(noted(detail, robot))
}

/// `DELETE .../robots/{name}`.
///
/// # Errors
///
/// Returns the provider's error.
pub async fn delete_robot(
    State(s): State<AppState>,
    _: AuthUser,
    Path((pid, rid, name)): Path<(String, String, String)>,
) -> ApiResult<StatusCode> {
    with_provider!(s, pid, |p| p.delete_robot(&rid, &name))?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET .../retention/rules`.
///
/// # Errors
///
/// Returns the provider's error.
pub async fn list_retention_rules(
    State(s): State<AppState>,
    _: AuthUser,
    Path((pid, rid)): Path<(String, String)>,
    Query(page): Query<Page>,
) -> Res<Paged<RetentionRule>> {
    with_provider!(s, pid, |p| p.list_retention_rules(&rid, &page)).map(Json)
}

/// `POST .../retention/rules`.
///
/// # Errors
///
/// Returns the provider's error.
pub async fn create_retention_rule(
    State(s): State<AppState>,
    _: AuthUser,
    Path((pid, rid)): Path<(String, String)>,
    Json(rule): Json<NewRetentionRule>,
) -> ApiResult<(StatusCode, Extension<AuditNote>, Json<RetentionRule>)> {
    let created = with_provider!(s, pid, |p| p.create_retention_rule(&rid, &rule))?;
    let note = AuditNote {
        target: Some(format!("rule {}", created.id)),
        detail: Some(json!({
            "rule_type": rule.rule_type,
            "count": rule.count,
            "repository": [rule.repository_action, rule.repository_match],
            "tag": [rule.tag_action, rule.tag_match],
            "untagged": rule.untagged,
        })),
        ..AuditNote::default()
    };
    Ok((StatusCode::CREATED, Extension(note), Json(created)))
}

/// Rule pause/resume body.
#[derive(Debug, Deserialize)]
pub struct RuleToggle {
    /// Pause the rule.
    pub disabled: bool,
}

/// `PUT .../retention/rules/{rule_id}`.
///
/// # Errors
///
/// Returns the provider's error.
pub async fn update_retention_rule(
    State(s): State<AppState>,
    _: AuthUser,
    Path((pid, rid, rule_id)): Path<(String, String, i64)>,
    Json(t): Json<RuleToggle>,
) -> Noted<RetentionRule> {
    let rule = with_provider!(s, pid, |p| p
        .set_retention_rule_disabled(&rid, rule_id, t.disabled))?;
    Ok(noted(json!({ "disabled": t.disabled }), rule))
}

/// `DELETE .../retention/rules/{rule_id}`.
///
/// # Errors
///
/// Returns the provider's error.
pub async fn delete_retention_rule(
    State(s): State<AppState>,
    _: AuthUser,
    Path((pid, rid, rule_id)): Path<(String, String, i64)>,
) -> ApiResult<StatusCode> {
    with_provider!(s, pid, |p| p.delete_retention_rule(&rid, rule_id))?;
    Ok(StatusCode::NO_CONTENT)
}

/// Retention schedule body.
#[derive(Debug, Deserialize)]
pub struct ScheduleInput {
    /// Cron expression, such as `0 0 3 * * *`.
    pub cron: String,
}

/// `PUT .../retention/schedule`.
///
/// # Errors
///
/// Returns 400 for an empty expression, or the provider's error.
pub async fn set_retention_schedule(
    State(s): State<AppState>,
    _: AuthUser,
    Path((pid, rid)): Path<(String, String)>,
    Json(input): Json<ScheduleInput>,
) -> Noted<RetentionSchedule> {
    let cron = input.cron.trim();
    if cron.is_empty() {
        return Err(ApiError::BadRequest("cron is required".into()));
    }
    let schedule = with_provider!(s, pid, |p| p.set_retention_schedule(&rid, cron))?;
    Ok(noted(json!({ "cron": cron }), schedule))
}

/// Retention run body.
#[derive(Debug, Deserialize)]
pub struct RunInput {
    /// Report only; delete nothing.
    #[serde(default = "yes")]
    pub dry_run: bool,
}

fn yes() -> bool {
    true
}

/// `POST .../retention/executions`. Defaults to a dry run.
///
/// # Errors
///
/// Returns the provider's error.
pub async fn run_retention(
    State(s): State<AppState>,
    Extension(perms): Extension<Permissions>,
    Path((pid, rid)): Path<(String, String)>,
    Json(input): Json<RunInput>,
) -> Noted<RetentionExecution> {
    // A dry run only reports; a real run deletes images.
    if !input.dry_run && !perms.allows(&pid, Some(&rid), Access::Delete) {
        return Err(ApiError::Forbidden(
            "a real retention run deletes images and needs delete access".into(),
        ));
    }
    let run = with_provider!(s, pid, |p| p.run_retention(&rid, input.dry_run))?;
    Ok(noted(json!({ "dry_run": input.dry_run }), run))
}
