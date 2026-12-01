//! Programmatic SeaORM migrations. Every schema change updates
//! `docs/database.md` in the same commit.

pub use sea_orm_migration::prelude::*;

mod m0001_initial;
mod m0002_oauth_client_from_config;
mod m0003_docker_hub;
mod m0004_user_grants;
mod m0005_oauth_state_redirect;
mod m0006_oci_registries;
mod m0007_audit_log;
mod m0008_must_change_password;

/// Brings the schema up to date; run by [`crate::Store::connect`].
pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m0001_initial::Migration),
            Box::new(m0002_oauth_client_from_config::Migration),
            Box::new(m0003_docker_hub::Migration),
            Box::new(m0004_user_grants::Migration),
            Box::new(m0005_oauth_state_redirect::Migration),
            Box::new(m0006_oci_registries::Migration),
            Box::new(m0007_audit_log::Migration),
            Box::new(m0008_must_change_password::Migration),
        ]
    }
}
