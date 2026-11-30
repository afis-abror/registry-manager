//! `grants` table.

use sea_orm::entity::prelude::*;

/// A row in `grants`.
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "grants")]
pub struct Model {
    /// UUID.
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: String,
    /// `users.id`; deleting the user deletes the grant.
    pub user_id: String,
    /// `providers.id`; deleting the provider deletes the grant.
    pub provider_id: String,
    /// One registry, or null for every registry of the provider.
    pub registry_id: Option<String>,
    /// List and view.
    pub can_read: bool,
    /// Create and change.
    pub can_write: bool,
    /// Delete.
    pub can_delete: bool,
    /// Epoch millis.
    pub created_at: i64,
}

/// Relations are enforced by foreign keys in the migration.
#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
