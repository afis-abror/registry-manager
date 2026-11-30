//! Users, providers, and pending OAuth2 logins.

use sea_orm::ConnectionTrait;
use sea_orm_migration::prelude::*;

/// Create `users`, `providers`, and `oauth_states`.
#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "CREATE TABLE IF NOT EXISTS users (
                    id TEXT PRIMARY KEY,
                    username TEXT NOT NULL UNIQUE,
                    password_hash TEXT NOT NULL,
                    role TEXT NOT NULL CHECK (role IN ('admin', 'viewer')),
                    created_at BIGINT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS providers (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    kind TEXT NOT NULL CHECK (kind IN ('vultr')),
                    auth_method TEXT NOT NULL CHECK (auth_method IN ('api_key', 'oauth2')),
                    api_key_enc TEXT,
                    api_key_hint TEXT,
                    oauth_client_id TEXT,
                    oauth_client_secret_enc TEXT,
                    access_token_enc TEXT,
                    refresh_token_enc TEXT,
                    token_expires_at BIGINT,
                    created_at BIGINT NOT NULL,
                    updated_at BIGINT NOT NULL,
                    CONSTRAINT ck_providers_oauth_client
                        CHECK (auth_method <> 'oauth2'
                            OR (oauth_client_id IS NOT NULL AND oauth_client_secret_enc IS NOT NULL))
                );
                CREATE TABLE IF NOT EXISTS oauth_states (
                    state TEXT PRIMARY KEY,
                    provider_id TEXT NOT NULL REFERENCES providers(id) ON DELETE CASCADE,
                    code_verifier_enc TEXT NOT NULL,
                    expires_at BIGINT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS ix_oauth_states_expires_at ON oauth_states (expires_at);",
            )
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "DROP TABLE IF EXISTS oauth_states;
                DROP TABLE IF EXISTS providers;
                DROP TABLE IF EXISTS users;",
            )
            .await?;
        Ok(())
    }
}
