//! A login remembers the callback URL it started with, so the token exchange
//! repeats it even when the server serves several domains.

use sea_orm::ConnectionTrait;
use sea_orm_migration::prelude::*;

/// Add `oauth_states.redirect_uri`.
#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // Rows live ten minutes; any in flight fall back to the configured URL.
        manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE oauth_states ADD COLUMN IF NOT EXISTS redirect_uri TEXT NOT NULL DEFAULT '';",
            )
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared("ALTER TABLE oauth_states DROP COLUMN IF EXISTS redirect_uri;")
            .await?;
        Ok(())
    }
}
