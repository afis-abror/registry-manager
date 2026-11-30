//! `oauth_states` table: one row per OAuth2 login in progress.

use sea_orm::entity::prelude::*;

/// A row in `oauth_states`.
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "oauth_states")]
pub struct Model {
    /// Random CSRF state sent in the authorize URL.
    #[sea_orm(primary_key, auto_increment = false)]
    pub state: String,
    /// Provider being connected.
    pub provider_id: String,
    /// Encrypted PKCE verifier.
    pub code_verifier_enc: String,
    /// Epoch seconds after which the state is rejected.
    pub expires_at: i64,
    /// Callback URL sent in the authorize URL; empty on rows from before
    /// `m0005`.
    pub redirect_uri: String,
}

/// No relations are navigated from code.
#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
