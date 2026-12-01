//! `audit_log` table.

use sea_orm::entity::prelude::*;

/// A row in `audit_log`. See [`domain::AuditEntry`] for what each column holds.
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "audit_log")]
pub struct Model {
    /// UUID.
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: String,
    /// Epoch millis.
    pub created_at: i64,
    /// Acting user, no foreign key.
    pub user_id: Option<String>,
    /// Login name at the time.
    pub username: Option<String>,
    /// Such as `repository.delete`.
    pub action: String,
    /// `success`, `failure` or `denied`.
    pub outcome: String,
    /// HTTP status.
    pub status: i32,
    /// HTTP method.
    pub method: String,
    /// Request path.
    pub path: String,
    /// Provider touched, no foreign key.
    pub provider_id: Option<String>,
    /// Provider name at the time.
    pub provider_name: Option<String>,
    /// Registry touched.
    pub registry_id: Option<String>,
    /// Image, digest, robot, rule or user acted on.
    pub target: Option<String>,
    /// Extra facts, never secrets.
    pub detail: Option<Json>,
    /// Error message on failure.
    pub error: Option<String>,
    /// Client address.
    pub ip: Option<String>,
    /// Client `User-Agent`.
    pub user_agent: Option<String>,
}

/// No relations.
#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
