//! `providers` table. Every `*_enc` column holds a [`crate::SecretBox`] ciphertext.

use sea_orm::entity::prelude::*;

/// A row in `providers`.
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "providers")]
pub struct Model {
    /// UUID.
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: String,
    /// Display name.
    pub name: String,
    /// `vultr`.
    pub kind: String,
    /// `api_key` or `oauth2`.
    pub auth_method: String,
    /// Encrypted API key.
    pub api_key_enc: Option<String>,
    /// Last four characters of the API key, shown in the UI.
    pub api_key_hint: Option<String>,
    /// Account the API key belongs to (Docker Hub username). Not secret.
    pub account: Option<String>,
    /// Extra namespaces to browse, comma-separated; empty for none.
    pub namespaces: String,
    /// Registry URL for self-hosted kinds (`oci`, `zot`).
    pub endpoint: Option<String>,
    /// Encrypted OAuth2 access token.
    pub access_token_enc: Option<String>,
    /// Encrypted OAuth2 refresh token.
    pub refresh_token_enc: Option<String>,
    /// Access token expiry, epoch seconds.
    pub token_expires_at: Option<i64>,
    /// Epoch millis.
    pub created_at: i64,
    /// Epoch millis.
    pub updated_at: i64,
}

/// No relations are navigated from code.
#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
