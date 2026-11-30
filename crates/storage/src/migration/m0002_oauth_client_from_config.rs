//! The OAuth2 client moves from each provider row to server configuration.

use sea_orm::ConnectionTrait;
use sea_orm_migration::prelude::*;

/// Drop the per-provider OAuth2 client columns.
#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE providers DROP CONSTRAINT IF EXISTS ck_providers_oauth_client;
                ALTER TABLE providers DROP COLUMN IF EXISTS oauth_client_id;
                ALTER TABLE providers DROP COLUMN IF EXISTS oauth_client_secret_enc;",
            )
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // The client secrets are gone; oauth2 rows come back without a client
        // and need REGISTRY_VULTR__OAUTH_CLIENT_* again to connect.
        manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE providers ADD COLUMN IF NOT EXISTS oauth_client_id TEXT;
                ALTER TABLE providers ADD COLUMN IF NOT EXISTS oauth_client_secret_enc TEXT;",
            )
            .await?;
        Ok(())
    }
}
