//! Docker Hub providers: a new kind, the account a token belongs to, and the
//! extra namespaces to browse.

use sea_orm::ConnectionTrait;
use sea_orm_migration::prelude::*;

/// Allow `docker_hub`, add `providers.account` and `providers.namespaces`.
#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE providers DROP CONSTRAINT IF EXISTS providers_kind_check;
                ALTER TABLE providers ADD CONSTRAINT providers_kind_check
                    CHECK (kind IN ('vultr', 'docker_hub'));
                ALTER TABLE providers ADD COLUMN IF NOT EXISTS account TEXT;
                ALTER TABLE providers ADD COLUMN IF NOT EXISTS namespaces TEXT NOT NULL DEFAULT '';",
            )
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // Fails while docker_hub rows exist, which is the point: delete them first.
        manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE providers DROP COLUMN IF EXISTS namespaces;
                ALTER TABLE providers DROP COLUMN IF EXISTS account;
                ALTER TABLE providers DROP CONSTRAINT IF EXISTS providers_kind_check;
                ALTER TABLE providers ADD CONSTRAINT providers_kind_check CHECK (kind IN ('vultr'));",
            )
            .await?;
        Ok(())
    }
}
