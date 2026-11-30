//! Self-hosted registries: the OCI and zot kinds, the URL they live at, and
//! anonymous access.

use sea_orm::ConnectionTrait;
use sea_orm_migration::prelude::*;

/// Allow kinds `oci` and `zot` and auth method `anonymous`; add
/// `providers.endpoint`.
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
                    CHECK (kind IN ('vultr', 'docker_hub', 'oci', 'zot'));
                ALTER TABLE providers DROP CONSTRAINT IF EXISTS providers_auth_method_check;
                ALTER TABLE providers ADD CONSTRAINT providers_auth_method_check
                    CHECK (auth_method IN ('api_key', 'oauth2', 'anonymous'));
                ALTER TABLE providers ADD COLUMN IF NOT EXISTS endpoint TEXT;",
            )
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // Fails while oci, zot, or anonymous rows exist: delete them first.
        manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE providers DROP COLUMN IF EXISTS endpoint;
                ALTER TABLE providers DROP CONSTRAINT IF EXISTS providers_auth_method_check;
                ALTER TABLE providers ADD CONSTRAINT providers_auth_method_check
                    CHECK (auth_method IN ('api_key', 'oauth2'));
                ALTER TABLE providers DROP CONSTRAINT IF EXISTS providers_kind_check;
                ALTER TABLE providers ADD CONSTRAINT providers_kind_check
                    CHECK (kind IN ('vultr', 'docker_hub'));",
            )
            .await?;
        Ok(())
    }
}
