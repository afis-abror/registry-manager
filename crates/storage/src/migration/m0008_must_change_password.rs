//! Users still on the seeded default password must change it before the
//! UI opens. Only the seeded `admin` row is flagged: no other user could
//! have been created with `DEFAULT_ADMIN_PASSWORD`.

use sea_orm::ConnectionTrait;
use sea_orm_migration::prelude::*;

/// Add `users.must_change_password`.
#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE users ADD COLUMN must_change_password BOOLEAN NOT NULL DEFAULT FALSE;
                UPDATE users SET must_change_password = TRUE
                WHERE username = 'admin' AND password_hash LIKE '$argon2%';",
            )
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared("ALTER TABLE users DROP COLUMN IF EXISTS must_change_password;")
            .await?;
        Ok(())
    }
}
