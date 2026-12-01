# Database

PostgreSQL schema of Registry Manager. Migrations live in
`crates/storage/src/migration/` and run on every server start. Any change to
the schema updates this file in the same commit (see `AGENTS.md`).

Timestamps named `*_at` are epoch **milliseconds** unless the column says
seconds. Every `*_enc` column holds an AES-256-GCM ciphertext written by
`storage::SecretBox` as `v1:<base64(nonce || ciphertext)>`, keyed by
`REGISTRY_SECRET_KEY`. The AAD is `<table>.<field>:<row key>`, so a value
copied to another row or column does not decrypt.

## `users`

People who sign in to the UI. An empty table is seeded with `admin` / `admin`
and `must_change_password = TRUE`, so the first sign-in must set a real password.

| Column | Type | Notes |
|---|---|---|
| `id` | `TEXT` PK | UUID |
| `username` | `TEXT` NOT NULL UNIQUE | login name |
| `password_hash` | `TEXT` NOT NULL | argon2 PHC string |
| `role` | `TEXT` NOT NULL | `admin` or `user` (CHECK `users_role_check`) |
| `must_change_password` | `BOOLEAN` NOT NULL DEFAULT `FALSE` | seeded admin only: the UI forces a password change |
| `created_at` | `BIGINT` NOT NULL | epoch ms |

## `providers`

One account at a registry service.

| Column | Type | Notes |
|---|---|---|
| `id` | `TEXT` PK | UUID |
| `name` | `TEXT` NOT NULL | display name |
| `kind` | `TEXT` NOT NULL | `vultr`, `docker_hub`, `oci`, or `zot` (CHECK `providers_kind_check`) |
| `auth_method` | `TEXT` NOT NULL | `api_key`, `oauth2`, or `anonymous` (CHECK `providers_auth_method_check`); `anonymous` stores no secret and counts as connected |
| `api_key_enc` | `TEXT` | encrypted API key (for `oci`/`zot`, the password or token); AAD `providers.api_key:<id>`; set only for `api_key` |
| `api_key_hint` | `TEXT` | last four characters of the API key, shown in the UI |
| `account` | `TEXT` | account the API key belongs to (Docker Hub Docker ID, OCI/zot username); null for `vultr` and `anonymous`; not secret |
| `namespaces` | `TEXT` NOT NULL DEFAULT `''` | extra namespaces (Docker Hub organizations) to browse, comma-separated, lowercase |
| `endpoint` | `TEXT` | registry origin for `oci` and `zot` (`https://host[:port]`, no path); null for the others |
| `access_token_enc` | `TEXT` | encrypted OAuth2 access token; AAD `providers.access_token:<id>`; null until the login finishes |
| `refresh_token_enc` | `TEXT` | encrypted OAuth2 refresh token; AAD `providers.refresh_token:<id>` |
| `token_expires_at` | `BIGINT` | access token expiry in epoch **seconds** |
| `created_at` | `BIGINT` NOT NULL | epoch ms |
| `updated_at` | `BIGINT` NOT NULL | epoch ms |

The OAuth2 application (client id, client secret, OIDC provider id) is server
configuration (`VULTR_CLIENT_ID`, `VULTR_CLIENT_SECRET`, `VULTR_OIDC_PROVIDER`
in `.env`, or `REGISTRY_VULTR__OAUTH_*`), not a column:
every `oauth2` provider logs in through the same Vultr application.
`refresh_token_enc` is replaced on every refresh, because Vultr rotates
refresh tokens.
Switching a provider's credentials clears the token columns.

## `grants`

What a `user` may do. Admins need no rows. A user with no rows sees nothing.

| Column | Type | Notes |
|---|---|---|
| `id` | `TEXT` PK | UUID |
| `user_id` | `TEXT` NOT NULL | FK `users(id)` ON DELETE CASCADE |
| `provider_id` | `TEXT` NOT NULL | FK `providers(id)` ON DELETE CASCADE |
| `registry_id` | `TEXT` | the provider's registry id (Vultr UUID, Docker Hub namespace); null covers every registry, including later ones |
| `can_read` | `BOOLEAN` NOT NULL | list and view; always true when `can_write` or `can_delete` is |
| `can_write` | `BOOLEAN` NOT NULL | create and change: descriptions, robots, retention, docker logins, new registries (provider-wide rows only) |
| `can_delete` | `BOOLEAN` NOT NULL | delete images, registries, robots, rules; real retention runs |
| `created_at` | `BIGINT` NOT NULL | epoch ms |

Unique index `ux_grants_scope` on `(user_id, provider_id, COALESCE(registry_id, ''))`:
one row per scope. Saving a user's access replaces all of their rows in one
transaction.

## `oauth_states`

OAuth2 logins in progress. A row is deleted when its callback arrives
(single use) and expired rows are purged whenever a new login starts.

| Column | Type | Notes |
|---|---|---|
| `state` | `TEXT` PK | random CSRF state sent in the authorize URL |
| `provider_id` | `TEXT` NOT NULL | FK `providers(id)` ON DELETE CASCADE |
| `code_verifier_enc` | `TEXT` NOT NULL | encrypted PKCE verifier; AAD `oauth_states.code_verifier:<state>` |
| `expires_at` | `BIGINT` NOT NULL | epoch **seconds**; ten minutes after start |
| `redirect_uri` | `TEXT` NOT NULL DEFAULT `''` | callback URL the login started with, repeated in the token exchange; empty on rows from before `m0005` |

Index `ix_oauth_states_expires_at` on `expires_at`.

## `audit_log`

The audit trail: every sign-in (failed ones too), sign-out, and request that
changes something, including ones refused for missing access. Reads are not
recorded. No foreign keys, so an entry outlives the user and provider it
names; names are copied in when it is written. Rows older than
`REGISTRY_AUDIT__RETENTION_DAYS` (default 365, `0` keeps them) are deleted at
start and once a day.

| Column | Type | Notes |
|---|---|---|
| `id` | `TEXT` PK | UUID |
| `created_at` | `BIGINT` NOT NULL | epoch ms |
| `user_id` | `TEXT` | acting user; on a failed sign-in, the account the typed name matched, else null |
| `username` | `TEXT` | login name at the time; on a failed sign-in, what was typed |
| `action` | `TEXT` NOT NULL | such as `login`, `repository.delete`, `retention.run`; a route without a name is stored as `METHOD /route/{pattern}` |
| `outcome` | `TEXT` NOT NULL | CHECK `IN ('success', 'failure', 'denied')`; `denied` is a 403 |
| `status` | `INTEGER` NOT NULL | HTTP status of the response |
| `method` | `TEXT` NOT NULL | HTTP method |
| `path` | `TEXT` NOT NULL | request path without the query |
| `provider_id` | `TEXT` | provider touched |
| `provider_name` | `TEXT` | its name at the time |
| `registry_id` | `TEXT` | registry touched |
| `target` | `TEXT` | image, `image@digest`, robot, `rule <id>`, or a user's name |
| `detail` | `JSONB` | extra facts from the handler, such as `dry_run` or a user's new role; never a password, key, token or docker credential |
| `error` | `TEXT` | the API error message when it did not succeed |
| `ip` | `TEXT` | From a trusted proxy (loopback or `REGISTRY_SERVER__TRUSTED_PROXIES`): `X-Real-IP`, else the right-most `X-Forwarded-For` hop that is not a proxy. From any other peer: the peer address |
| `user_agent` | `TEXT` | the client's `User-Agent` |

Text columns are cut to 512 characters. Indexes `ix_audit_log_created` on
`(created_at DESC, id DESC)` (the list and its cursor) and `ix_audit_log_user`
on `(username, created_at DESC)`.

## References and deletes

| From | To | On delete |
|---|---|---|
| `oauth_states.provider_id` | `providers.id` | CASCADE |
| `grants.user_id` | `users.id` | CASCADE |
| `grants.provider_id` | `providers.id` | CASCADE |

## Migrations

| Id | What |
|---|---|
| `m0001_initial` | `users`, `providers`, `oauth_states` |
| `m0002_oauth_client_from_config` | drops `providers.oauth_client_id`, `providers.oauth_client_secret_enc`, and `ck_providers_oauth_client` |
| `m0003_docker_hub` | allows `kind = 'docker_hub'`; adds `providers.account` and `providers.namespaces` |
| `m0004_user_grants` | renames role `viewer` to `user` (existing viewers get no grants); adds `grants` |
| `m0005_oauth_state_redirect` | adds `oauth_states.redirect_uri` |
| `m0006_oci_registries` | allows `kind` `oci` and `zot` and `auth_method` `anonymous`; adds `providers.endpoint` |
| `m0007_audit_log` | adds `audit_log` |
| `m0008_must_change_password` | adds `users.must_change_password`; flags the seeded admin |

## Checking this document against a database

```sql
SELECT table_name, column_name, data_type, is_nullable
FROM information_schema.columns
WHERE table_schema = 'public' AND table_name IN ('users', 'providers', 'grants', 'oauth_states', 'audit_log')
ORDER BY table_name, ordinal_position;

SELECT conname, pg_get_constraintdef(oid)
FROM pg_constraint
WHERE conrelid IN ('users'::regclass, 'providers'::regclass, 'grants'::regclass, 'oauth_states'::regclass, 'audit_log'::regclass);

SELECT indexname, indexdef FROM pg_indexes WHERE tablename IN ('grants', 'audit_log');

SELECT version FROM seaql_migrations ORDER BY version;
```
