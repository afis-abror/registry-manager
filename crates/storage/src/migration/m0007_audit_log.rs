//! The audit trail. No foreign keys: an entry outlives the user and the
//! provider it names.

use sea_orm::ConnectionTrait;
use sea_orm_migration::prelude::*;

/// Create `audit_log`.
#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "CREATE TABLE IF NOT EXISTS audit_log (
                    id TEXT PRIMARY KEY,
                    created_at BIGINT NOT NULL,
                    user_id TEXT,
                    username TEXT,
                    action TEXT NOT NULL,
                    outcome TEXT NOT NULL CHECK (outcome IN ('success', 'failure', 'denied')),
                    status INTEGER NOT NULL,
                    method TEXT NOT NULL,
                    path TEXT NOT NULL,
                    provider_id TEXT,
                    provider_name TEXT,
                    registry_id TEXT,
                    target TEXT,
                    detail JSONB,
                    error TEXT,
                    ip TEXT,
                    user_agent TEXT
                );
                CREATE INDEX IF NOT EXISTS ix_audit_log_created
                    ON audit_log (created_at DESC, id DESC);
                CREATE INDEX IF NOT EXISTS ix_audit_log_user
                    ON audit_log (username, created_at DESC);",
            )
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared("DROP TABLE IF EXISTS audit_log;")
            .await?;
        Ok(())
    }
}
