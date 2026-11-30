//! Per-user grants on providers and registries. The `viewer` role becomes
//! `user`; existing viewers start with no grants.

use sea_orm::ConnectionTrait;
use sea_orm_migration::prelude::*;

/// Rename the role and create `grants`.
#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE users DROP CONSTRAINT IF EXISTS users_role_check;
                UPDATE users SET role = 'user' WHERE role <> 'admin';
                ALTER TABLE users ADD CONSTRAINT users_role_check CHECK (role IN ('admin', 'user'));
                CREATE TABLE IF NOT EXISTS grants (
                    id TEXT PRIMARY KEY,
                    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                    provider_id TEXT NOT NULL REFERENCES providers(id) ON DELETE CASCADE,
                    registry_id TEXT,
                    can_read BOOLEAN NOT NULL,
                    can_write BOOLEAN NOT NULL,
                    can_delete BOOLEAN NOT NULL,
                    created_at BIGINT NOT NULL
                );
                CREATE UNIQUE INDEX IF NOT EXISTS ux_grants_scope
                    ON grants (user_id, provider_id, COALESCE(registry_id, ''));",
            )
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "DROP TABLE IF EXISTS grants;
                ALTER TABLE users DROP CONSTRAINT IF EXISTS users_role_check;
                UPDATE users SET role = 'viewer' WHERE role = 'user';
                ALTER TABLE users ADD CONSTRAINT users_role_check CHECK (role IN ('admin', 'viewer'));",
            )
            .await?;
        Ok(())
    }
}
