//! PostgreSQL persistence (SeaORM).
//!
//! [`Store`] runs migrations on connect, seeds a default admin on an empty
//! `users` table, and encrypts every provider secret with [`SecretBox`]
//! before it reaches the database. Secrets only come back out through
//! [`Store::credentials`], which the API uses to build provider clients. The
//! audit trail is in `audit_log`.

mod audit;
mod crypto;
pub mod entity;
pub mod migration;
pub mod password;

pub use crypto::SecretBox;

use domain::{
    AuthMethod, Error, Grant, Permissions, Provider, ProviderKind, Result, User, UserRole,
};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectOptions, Database, DatabaseConnection, EntityTrait,
    PaginatorTrait, QueryFilter, QueryOrder, Set, TransactionTrait,
};
use sea_orm_migration::MigratorTrait;

use entity::{grants, oauth_states, providers, users};

/// Admin seeded into an empty database.
pub const DEFAULT_ADMIN_USERNAME: &str = "admin";
/// Its password; change it after the first login.
pub const DEFAULT_ADMIN_PASSWORD: &str = "admin";

fn db_err(e: sea_orm::DbErr) -> Error {
    Error::Storage(e.to_string())
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn now_s() -> i64 {
    chrono::Utc::now().timestamp()
}

/// How a new provider authenticates.
#[derive(Clone)]
pub enum ProviderAuth {
    /// A personal API key, verified before it is stored.
    ApiKey {
        /// The key.
        api_key: String,
    },
    /// OAuth2 with the server's configured client; tokens arrive later
    /// through the callback.
    Oauth2,
    /// No credentials: the registry allows anonymous reads.
    Anonymous,
}

impl std::fmt::Debug for ProviderAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ApiKey { .. } => f.write_str("ApiKey(<redacted>)"),
            Self::Oauth2 => f.write_str("Oauth2"),
            Self::Anonymous => f.write_str("Anonymous"),
        }
    }
}

/// The non-secret settings of a provider besides its name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProviderProfile {
    /// Account the API key belongs to (Docker Hub username).
    pub account: Option<String>,
    /// Extra namespaces to browse.
    pub namespaces: Vec<String>,
    /// Registry URL, for self-hosted kinds.
    pub endpoint: Option<String>,
}

/// `scheme://host[:port]` of a registry URL. The OCI API lives at `/v2/`
/// under the root, so a path, query, or credentials in the URL are refused
/// rather than silently dropped.
///
/// # Errors
///
/// Returns [`Error::Validation`] for anything but a plain http(s) origin.
pub fn normalize_endpoint(raw: &str) -> Result<String> {
    let raw = raw.trim().trim_end_matches('/');
    let with_scheme = if raw.contains("://") {
        raw.to_owned()
    } else {
        format!("https://{raw}")
    };
    let url = url::Url::parse(&with_scheme)
        .map_err(|e| Error::Validation(format!("endpoint is not a URL: {e}")))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(Error::Validation("endpoint must be http or https".into()));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(Error::Validation(
            "put the username and password in their own fields, not in the endpoint".into(),
        ));
    }
    if url.path() != "/" || url.query().is_some() || url.fragment().is_some() {
        return Err(Error::Validation(
            "endpoint is the registry's address only, such as https://registry.example.com".into(),
        ));
    }
    let host = url
        .host_str()
        .ok_or_else(|| Error::Validation("endpoint has no host".into()))?;
    Ok(match url.port() {
        Some(port) => format!("{}://{host}:{port}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    })
}

impl ProviderProfile {
    /// Trim the account; lowercase, check, and de-duplicate namespaces.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for a namespace with characters a
    /// registry namespace cannot have.
    pub fn normalized(&self) -> Result<Self> {
        let account = self
            .account
            .as_deref()
            .map(str::trim)
            .filter(|a| !a.is_empty())
            .map(str::to_owned);
        let mut namespaces: Vec<String> = Vec::new();
        for raw in &self.namespaces {
            let ns = raw.trim().to_ascii_lowercase();
            if ns.is_empty() {
                continue;
            }
            if !ns.chars().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-')
            }) {
                return Err(Error::Validation(format!(
                    "namespace `{ns}` may only use a-z, 0-9, '.', '_' and '-'"
                )));
            }
            if !namespaces.contains(&ns) {
                namespaces.push(ns);
            }
        }
        let endpoint = self
            .endpoint
            .as_deref()
            .filter(|e| !e.trim().is_empty())
            .map(normalize_endpoint)
            .transpose()?;
        Ok(Self {
            account,
            namespaces,
            endpoint,
        })
    }
}

fn split_namespaces(stored: &str) -> Vec<String> {
    stored
        .split(',')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// An OAuth2 login waiting for its callback.
#[derive(Clone)]
pub struct PendingLogin {
    /// Provider being connected.
    pub provider_id: String,
    /// PKCE verifier for the token exchange.
    pub code_verifier: String,
    /// Callback URL the login started with; `None` on rows from before it
    /// was stored.
    pub redirect_uri: Option<String>,
}

impl std::fmt::Debug for PendingLogin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingLogin")
            .field("provider_id", &self.provider_id)
            .field("redirect_uri", &self.redirect_uri)
            .finish_non_exhaustive()
    }
}

/// Decrypted secrets of one provider.
#[derive(Clone)]
pub struct ProviderCredentials {
    /// Registry service.
    pub kind: ProviderKind,
    /// Authentication method.
    pub auth_method: AuthMethod,
    /// Bearer token for API calls: the API key or the OAuth2 access token.
    pub bearer: Option<String>,
    /// OAuth2 refresh token.
    pub refresh_token: Option<String>,
    /// Access token expiry, epoch seconds.
    pub token_expires_at: Option<i64>,
    /// Account the API key belongs to, when the kind needs one.
    pub account: Option<String>,
    /// Extra namespaces to browse.
    pub namespaces: Vec<String>,
    /// Registry URL, for self-hosted kinds.
    pub endpoint: Option<String>,
}

impl std::fmt::Debug for ProviderCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProviderCredentials")
            .field("kind", &self.kind)
            .field("auth_method", &self.auth_method)
            .field("has_bearer", &self.bearer.is_some())
            .finish_non_exhaustive()
    }
}

/// Persistence facade; cheap to clone.
#[derive(Debug, Clone)]
pub struct Store {
    db: DatabaseConnection,
    secrets: SecretBox,
}

fn aad(column: &str, id: &str) -> String {
    format!("{column}:{id}")
}

fn hint(api_key: &str) -> String {
    let chars: Vec<char> = api_key.chars().collect();
    chars[chars.len().saturating_sub(4)..].iter().collect()
}

impl Store {
    /// Connect, migrate, and seed the default admin when `users` is empty.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Storage`] when the database is unreachable or a
    /// migration fails.
    pub async fn connect(url: &str, max_connections: u32, secrets: SecretBox) -> Result<Self> {
        let mut opts = ConnectOptions::new(url.to_owned());
        opts.max_connections(max_connections).sqlx_logging(false);
        let db = Database::connect(opts).await.map_err(db_err)?;
        migration::Migrator::up(&db, None).await.map_err(db_err)?;
        let store = Self { db, secrets };
        store.seed_admin().await?;
        Ok(store)
    }

    async fn seed_admin(&self) -> Result<()> {
        if users::Entity::find()
            .count(&self.db)
            .await
            .map_err(db_err)?
            > 0
        {
            return Ok(());
        }
        users::ActiveModel {
            id: Set(uuid::Uuid::new_v4().to_string()),
            username: Set(DEFAULT_ADMIN_USERNAME.to_owned()),
            password_hash: Set(password::hash_password(DEFAULT_ADMIN_PASSWORD)?),
            role: Set(UserRole::Admin.as_str().to_owned()),
            must_change_password: Set(true),
            created_at: Set(now_ms()),
        }
        .insert(&self.db)
        .await
        .map_err(db_err)?;
        tracing::warn!("seeded default admin user; change its password");
        Ok(())
    }

    /// Look a user up by login name.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Storage`] on a database failure.
    pub async fn find_user_by_username(&self, username: &str) -> Result<Option<User>> {
        users::Entity::find()
            .filter(users::Column::Username.eq(username))
            .one(&self.db)
            .await
            .map(|m| m.map(user_from))
            .map_err(db_err)
    }

    /// Look a user up by id.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Storage`] on a database failure.
    pub async fn get_user(&self, id: &str) -> Result<Option<User>> {
        users::Entity::find_by_id(id)
            .one(&self.db)
            .await
            .map(|m| m.map(user_from))
            .map_err(db_err)
    }

    /// Add a user.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Conflict`] when the username is taken.
    pub async fn create_user(
        &self,
        username: &str,
        password: &str,
        role: UserRole,
    ) -> Result<User> {
        let username = username.trim();
        if username.is_empty() || password.is_empty() {
            return Err(Error::Validation(
                "username and password are required".into(),
            ));
        }
        if self.find_user_by_username(username).await?.is_some() {
            return Err(Error::Conflict(format!("user `{username}` already exists")));
        }
        let model = users::ActiveModel {
            id: Set(uuid::Uuid::new_v4().to_string()),
            username: Set(username.to_owned()),
            password_hash: Set(password::hash_password(password)?),
            role: Set(role.as_str().to_owned()),
            must_change_password: Set(false),
            created_at: Set(now_ms()),
        }
        .insert(&self.db)
        .await
        .map_err(db_err)?;
        Ok(user_from(model))
    }

    /// Replace a user's password.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] for an unknown user.
    pub async fn set_password(&self, id: &str, new_password: &str) -> Result<()> {
        let model = users::Entity::find_by_id(id)
            .one(&self.db)
            .await
            .map_err(db_err)?
            .ok_or_else(|| Error::NotFound("user not found".into()))?;
        let mut active: users::ActiveModel = model.into();
        active.password_hash = Set(password::hash_password(new_password)?);
        active.must_change_password = Set(false);
        active.update(&self.db).await.map_err(db_err)?;
        Ok(())
    }

    /// Every user, by username.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Storage`] on a database failure.
    pub async fn list_users(&self) -> Result<Vec<User>> {
        users::Entity::find()
            .order_by_asc(users::Column::Username)
            .all(&self.db)
            .await
            .map(|v| v.into_iter().map(user_from).collect())
            .map_err(db_err)
    }

    async fn admin_count(&self) -> Result<u64> {
        users::Entity::find()
            .filter(users::Column::Role.eq(UserRole::Admin.as_str()))
            .count(&self.db)
            .await
            .map_err(db_err)
    }

    /// Change a user's role. The last admin cannot be demoted.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] for an unknown user and [`Error::Conflict`]
    /// when it would leave no admin.
    pub async fn set_role(&self, id: &str, role: UserRole) -> Result<User> {
        let model = users::Entity::find_by_id(id)
            .one(&self.db)
            .await
            .map_err(db_err)?
            .ok_or_else(|| Error::NotFound("user not found".into()))?;
        if UserRole::from_db(&model.role) == UserRole::Admin
            && role != UserRole::Admin
            && self.admin_count().await? <= 1
        {
            return Err(Error::Conflict("the last admin cannot be demoted".into()));
        }
        let mut active: users::ActiveModel = model.into();
        active.role = Set(role.as_str().to_owned());
        Ok(user_from(active.update(&self.db).await.map_err(db_err)?))
    }

    /// Delete a user and their grants. The last admin cannot be deleted.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] for an unknown user and [`Error::Conflict`]
    /// when it would leave no admin.
    pub async fn delete_user(&self, id: &str) -> Result<()> {
        let user = self
            .get_user(id)
            .await?
            .ok_or_else(|| Error::NotFound("user not found".into()))?;
        if user.role == UserRole::Admin && self.admin_count().await? <= 1 {
            return Err(Error::Conflict("the last admin cannot be deleted".into()));
        }
        users::Entity::delete_by_id(id)
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    /// A user's grants, provider-wide ones first.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Storage`] on a database failure.
    pub async fn list_grants(&self, user_id: &str) -> Result<Vec<Grant>> {
        let rows = grants::Entity::find()
            .filter(grants::Column::UserId.eq(user_id))
            .order_by_asc(grants::Column::ProviderId)
            .order_by_asc(grants::Column::RegistryId)
            .all(&self.db)
            .await
            .map_err(db_err)?;
        Ok(rows
            .into_iter()
            .map(|g| Grant {
                provider_id: g.provider_id,
                registry_id: g.registry_id,
                read: g.can_read,
                write: g.can_write,
                delete: g.can_delete,
            })
            .collect())
    }

    /// Replace all of a user's grants in one transaction. Grants with no
    /// right left are dropped; two grants on the same scope are merged.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] for an unknown user or provider.
    pub async fn replace_grants(&self, user_id: &str, input: &[Grant]) -> Result<Vec<Grant>> {
        if self.get_user(user_id).await?.is_none() {
            return Err(Error::NotFound("user not found".into()));
        }
        let mut merged: Vec<Grant> = Vec::new();
        for g in input.iter().cloned().map(Grant::normalized) {
            if !g.read {
                continue;
            }
            if let Some(m) = merged
                .iter_mut()
                .find(|m| m.provider_id == g.provider_id && m.registry_id == g.registry_id)
            {
                m.write |= g.write;
                m.delete |= g.delete;
            } else {
                merged.push(g);
            }
        }
        for g in &merged {
            self.get_provider(&g.provider_id).await?;
        }
        let txn = self.db.begin().await.map_err(db_err)?;
        grants::Entity::delete_many()
            .filter(grants::Column::UserId.eq(user_id))
            .exec(&txn)
            .await
            .map_err(db_err)?;
        let now = now_ms();
        for g in &merged {
            grants::ActiveModel {
                id: Set(uuid::Uuid::new_v4().to_string()),
                user_id: Set(user_id.to_owned()),
                provider_id: Set(g.provider_id.clone()),
                registry_id: Set(g.registry_id.clone()),
                can_read: Set(g.read),
                can_write: Set(g.write),
                can_delete: Set(g.delete),
                created_at: Set(now),
            }
            .insert(&txn)
            .await
            .map_err(db_err)?;
        }
        txn.commit().await.map_err(db_err)?;
        self.list_grants(user_id).await
    }

    /// The grants of a non-admin user as [`Permissions`]. Callers check the
    /// role first; an admin needs no lookup.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Storage`] on a database failure.
    pub async fn permissions_of(&self, user_id: &str) -> Result<Permissions> {
        Ok(Permissions {
            admin: false,
            grants: self.list_grants(user_id).await?,
        })
    }

    /// All providers, oldest first.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Storage`] on a database failure.
    pub async fn list_providers(&self) -> Result<Vec<Provider>> {
        let rows = providers::Entity::find()
            .order_by_asc(providers::Column::CreatedAt)
            .all(&self.db)
            .await
            .map_err(db_err)?;
        rows.into_iter().map(provider_from).collect()
    }

    /// One provider.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] for an unknown id.
    pub async fn get_provider(&self, id: &str) -> Result<Provider> {
        provider_from(self.provider_row(id).await?)
    }

    async fn provider_row(&self, id: &str) -> Result<providers::Model> {
        providers::Entity::find_by_id(id)
            .one(&self.db)
            .await
            .map_err(db_err)?
            .ok_or_else(|| Error::NotFound("provider not found".into()))
    }

    /// Store a new provider with its secrets encrypted.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for an empty name or secret.
    pub async fn create_provider(
        &self,
        name: &str,
        kind: ProviderKind,
        profile: &ProviderProfile,
        auth: &ProviderAuth,
    ) -> Result<Provider> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::Validation("name is required".into()));
        }
        let profile = profile.normalized()?;
        let id = uuid::Uuid::new_v4().to_string();
        let now = now_ms();
        let mut row = providers::ActiveModel {
            id: Set(id.clone()),
            name: Set(name.to_owned()),
            kind: Set(kind.as_str().to_owned()),
            account: Set(profile.account),
            namespaces: Set(profile.namespaces.join(",")),
            endpoint: Set(profile.endpoint),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        };
        self.apply_auth(&mut row, &id, auth)?;
        let model = row.insert(&self.db).await.map_err(db_err)?;
        provider_from(model)
    }

    /// Rename a provider and optionally replace its credentials. Replacing
    /// credentials drops any stored OAuth2 tokens.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] for an unknown id.
    pub async fn update_provider(
        &self,
        id: &str,
        name: Option<&str>,
        profile: Option<&ProviderProfile>,
        auth: Option<&ProviderAuth>,
    ) -> Result<Provider> {
        let mut row: providers::ActiveModel = self.provider_row(id).await?.into();
        if let Some(n) = name.map(str::trim) {
            if n.is_empty() {
                return Err(Error::Validation("name is required".into()));
            }
            row.name = Set(n.to_owned());
        }
        if let Some(p) = profile {
            let p = p.normalized()?;
            row.account = Set(p.account);
            row.namespaces = Set(p.namespaces.join(","));
            row.endpoint = Set(p.endpoint);
        }
        if let Some(a) = auth {
            self.apply_auth(&mut row, id, a)?;
        }
        row.updated_at = Set(now_ms());
        provider_from(row.update(&self.db).await.map_err(db_err)?)
    }

    fn apply_auth(
        &self,
        row: &mut providers::ActiveModel,
        id: &str,
        auth: &ProviderAuth,
    ) -> Result<()> {
        row.access_token_enc = Set(None);
        row.refresh_token_enc = Set(None);
        row.token_expires_at = Set(None);
        match auth {
            ProviderAuth::ApiKey { api_key } => {
                let key = api_key.trim();
                if key.is_empty() {
                    return Err(Error::Validation("api_key is required".into()));
                }
                row.auth_method = Set(AuthMethod::ApiKey.as_str().to_owned());
                row.api_key_enc = Set(Some(
                    self.secrets.encrypt(key, &aad("providers.api_key", id))?,
                ));
                row.api_key_hint = Set(Some(hint(key)));
            }
            ProviderAuth::Oauth2 => {
                row.auth_method = Set(AuthMethod::Oauth2.as_str().to_owned());
                row.api_key_enc = Set(None);
                row.api_key_hint = Set(None);
            }
            ProviderAuth::Anonymous => {
                row.auth_method = Set(AuthMethod::Anonymous.as_str().to_owned());
                row.api_key_enc = Set(None);
                row.api_key_hint = Set(None);
            }
        }
        Ok(())
    }

    /// Delete a provider. Its pending OAuth states go with it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] for an unknown id.
    pub async fn delete_provider(&self, id: &str) -> Result<()> {
        let res = providers::Entity::delete_by_id(id)
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        if res.rows_affected == 0 {
            return Err(Error::NotFound("provider not found".into()));
        }
        Ok(())
    }

    /// Decrypt a provider's secrets.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] for an unknown id, or [`Error::Crypto`]
    /// when the stored values no longer decrypt (the key changed).
    pub async fn credentials(&self, id: &str) -> Result<ProviderCredentials> {
        let row = self.provider_row(id).await?;
        let open = |v: &Option<String>, col: &str| -> Result<Option<String>> {
            v.as_deref()
                .map(|c| self.secrets.decrypt(c, &aad(col, id)))
                .transpose()
        };
        let auth_method: AuthMethod = row.auth_method.parse()?;
        let bearer = match auth_method {
            AuthMethod::ApiKey => open(&row.api_key_enc, "providers.api_key")?,
            AuthMethod::Oauth2 => open(&row.access_token_enc, "providers.access_token")?,
            AuthMethod::Anonymous => None,
        };
        Ok(ProviderCredentials {
            kind: row.kind.parse()?,
            auth_method,
            bearer,
            refresh_token: open(&row.refresh_token_enc, "providers.refresh_token")?,
            token_expires_at: row.token_expires_at,
            account: row.account.clone(),
            namespaces: split_namespaces(&row.namespaces),
            endpoint: row.endpoint.clone(),
        })
    }

    /// Store OAuth2 tokens. A `None` refresh token keeps the current one,
    /// since token endpoints may omit it on refresh.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] for an unknown id.
    pub async fn save_tokens(
        &self,
        id: &str,
        access_token: &str,
        refresh_token: Option<&str>,
        expires_at: Option<i64>,
    ) -> Result<()> {
        let mut row: providers::ActiveModel = self.provider_row(id).await?.into();
        row.access_token_enc = Set(Some(
            self.secrets
                .encrypt(access_token, &aad("providers.access_token", id))?,
        ));
        if let Some(r) = refresh_token {
            row.refresh_token_enc = Set(Some(
                self.secrets
                    .encrypt(r, &aad("providers.refresh_token", id))?,
            ));
        }
        row.token_expires_at = Set(expires_at);
        row.updated_at = Set(now_ms());
        row.update(&self.db).await.map_err(db_err)?;
        Ok(())
    }

    /// Drop stored OAuth2 tokens, for example after the refresh token was revoked.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] for an unknown id.
    pub async fn clear_tokens(&self, id: &str) -> Result<()> {
        let mut row: providers::ActiveModel = self.provider_row(id).await?.into();
        row.access_token_enc = Set(None);
        row.refresh_token_enc = Set(None);
        row.token_expires_at = Set(None);
        row.updated_at = Set(now_ms());
        row.update(&self.db).await.map_err(db_err)?;
        Ok(())
    }

    /// Remember a pending OAuth2 login for `ttl_secs`. Expired rows are purged.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Storage`] on a database failure.
    pub async fn create_oauth_state(
        &self,
        provider_id: &str,
        state: &str,
        code_verifier: &str,
        redirect_uri: &str,
        ttl_secs: i64,
    ) -> Result<()> {
        oauth_states::Entity::delete_many()
            .filter(oauth_states::Column::ExpiresAt.lt(now_s()))
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        oauth_states::ActiveModel {
            state: Set(state.to_owned()),
            provider_id: Set(provider_id.to_owned()),
            code_verifier_enc: Set(self
                .secrets
                .encrypt(code_verifier, &aad("oauth_states.code_verifier", state))?),
            expires_at: Set(now_s() + ttl_secs),
            redirect_uri: Set(redirect_uri.to_owned()),
        }
        .insert(&self.db)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    /// Consume a pending login once. A second call with the same state, or
    /// an expired one, returns `None`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Storage`] on a database failure.
    pub async fn take_oauth_state(&self, state: &str) -> Result<Option<PendingLogin>> {
        let Some(row) = oauth_states::Entity::find_by_id(state)
            .one(&self.db)
            .await
            .map_err(db_err)?
        else {
            return Ok(None);
        };
        let deleted = oauth_states::Entity::delete_by_id(state)
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        if deleted.rows_affected == 0 || row.expires_at < now_s() {
            return Ok(None);
        }
        let verifier = self.secrets.decrypt(
            &row.code_verifier_enc,
            &aad("oauth_states.code_verifier", state),
        )?;
        Ok(Some(PendingLogin {
            provider_id: row.provider_id,
            code_verifier: verifier,
            redirect_uri: (!row.redirect_uri.is_empty()).then_some(row.redirect_uri),
        }))
    }
}

fn user_from(m: users::Model) -> User {
    User {
        id: m.id,
        username: m.username,
        password_hash: m.password_hash,
        role: UserRole::from_db(&m.role),
        must_change_password: m.must_change_password,
        created_at: m.created_at,
    }
}

fn provider_from(m: providers::Model) -> Result<Provider> {
    let auth_method: AuthMethod = m.auth_method.parse()?;
    let connected = match auth_method {
        AuthMethod::ApiKey => m.api_key_enc.is_some(),
        AuthMethod::Oauth2 => m.access_token_enc.is_some(),
        AuthMethod::Anonymous => true,
    };
    Ok(Provider {
        id: m.id,
        name: m.name,
        kind: m.kind.parse()?,
        auth_method,
        account: m.account,
        namespaces: split_namespaces(&m.namespaces),
        endpoint: m.endpoint,
        connected,
        secret_hint: m.api_key_hint,
        token_expires_at: m.token_expires_at,
        created_at: m.created_at,
        updated_at: m.updated_at,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests may unwrap")]
mod tests {
    use super::*;

    #[test]
    fn endpoints_are_bare_origins() {
        assert_eq!(
            normalize_endpoint(" https://Registry.Example.com/ ").unwrap(),
            "https://registry.example.com"
        );
        assert_eq!(
            normalize_endpoint("localhost:5000").unwrap(),
            "https://localhost:5000"
        );
        assert_eq!(
            normalize_endpoint("http://10.0.0.5:5000").unwrap(),
            "http://10.0.0.5:5000"
        );
        for bad in [
            "ftp://x",
            "https://user:pw@x",
            "https://x/v2/",
            "https://x?a=1",
            "",
        ] {
            assert!(normalize_endpoint(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn namespaces_are_lowercased_deduplicated_and_checked() {
        let p = ProviderProfile {
            account: Some("  me ".into()),
            namespaces: vec![
                "MyOrg".into(),
                " myorg".into(),
                String::new(),
                "team-2".into(),
            ],
            endpoint: Some("https://Reg.Example/".into()),
        }
        .normalized()
        .unwrap();
        assert_eq!(p.account.as_deref(), Some("me"));
        assert_eq!(p.namespaces, vec!["myorg", "team-2"]);
        assert_eq!(p.endpoint.as_deref(), Some("https://reg.example"));
        let bad = ProviderProfile {
            account: None,
            namespaces: vec!["a,b".into()],
            endpoint: None,
        };
        assert!(bad.normalized().is_err());
        assert_eq!(split_namespaces(""), Vec::<String>::new());
    }

    #[test]
    fn hint_keeps_the_last_four_characters() {
        assert_eq!(hint("ABCDEFGH1234"), "1234");
        assert_eq!(hint("ab"), "ab");
    }
}
