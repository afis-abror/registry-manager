# Registry Manager

A web UI for managing container images across registry providers. You add a
provider (an account at a registry service), then browse its registries,
repositories, and tags, and delete what you no longer need.

Supported providers: **Vultr Container Registry** and **Docker Hub**
(read-only, see below).

A Vultr provider authenticates
with either a Vultr **API key** or **OAuth2** (authorization code with PKCE)
through the Vultr OAuth application this server is configured with.

What works with Vultr today:

- registries: list, create (region and plan), delete
- repositories (images): list, view, edit description, delete
- artifacts and tags: list with size, push and pull times; copy `docker pull`
  commands; delete an artifact by digest
- robot accounts: list, enable or disable, delete
- retention: list, add, pause, and delete rules; set the cron schedule; start a
  dry run or a real run
- `docker login` credentials with an expiry and pull-only or pull-and-push access

What works with Docker Hub today, using only the documented
[Hub API](https://docs.docker.com/reference/api/hub/latest/):

- a provider is a Docker ID plus a personal access token (read-only scope is
  enough); the server swaps them for a ten-minute session token and reuses it
- namespaces play the part of registries: your own, plus organizations you
  list on the provider (the API cannot list them)
- repositories with description and pull count; tags grouped by digest with
  size, push and pull times; copy `docker pull` commands
- no deletes: the Hub API has no documented delete for tags or repositories,
  so the Delete actions stay disabled

Two roles. An `admin` can do everything, including managing users and
providers. A `user` sees only what an admin grants on the Users page: a whole
provider or one registry, with any of

- **Read**: list and view, copy pull commands;
- **Write**: edit descriptions, robots, retention rules and schedule, dry runs,
  `docker login` credentials, and (on a whole provider) create registries;
- **Delete**: delete repositories, artifacts, registries, robots, and rules,
  and start a real retention run.

Write and Delete include Read. The server checks every route
(`crates/api/src/authorize.rs`); the UI only disables what it would refuse.

## How it fits together

```
web-ui (React SPA) ──/api──▶ app (axum) ──▶ RegistryProvider ──▶ api.vultr.com
                                                                  ──▶ hub.docker.com
                                  │
                                  └──▶ PostgreSQL (users, providers, OAuth states)
```

| Crate | Role |
|---|---|
| `crates/domain` | config, users, providers, errors |
| `crates/registry` | provider-neutral types and the `RegistryProvider` trait |
| `crates/vultr` | Vultr client, `RegistryProvider` impl, OAuth2 + PKCE |
| `crates/dockerhub` | Docker Hub client and read-only `RegistryProvider` impl |
| `crates/storage` | SeaORM migrations and entities, AES-256-GCM for stored secrets |
| `crates/api` | axum routes, JWT sessions, admin write guard |
| `crates/app` | the `registry-manager` binary |

A new provider kind is one crate that implements
`RegistryProvider` and reports what it supports through `Capabilities`, plus
an entry in `ProviderKind` (`ALL`, `label`, `short_name`, `auth_methods`). The
add provider dialog lists the kinds from `GET /api/provider-kinds`, and the UI
hides what a provider cannot do.

API keys and OAuth2 tokens are encrypted with
`REGISTRY_SECRET_KEY` before they reach the database, and the API never
returns them. The schema is in [`docs/database.md`](docs/database.md).

## Running it

Requirements: Rust (stable), Node 22+, Docker.

**Local stack** (Postgres + one binary serving the API and the SPA):

```sh
cp .env.sample .env          # set REGISTRY_SECRET_KEY: openssl rand -base64 32
make up                      # http://localhost:8080, sign in as admin / admin
```

Change the admin password on the Account page after the first sign-in.

**Development** (hot reload):

```sh
docker compose up -d postgres
set -a; . ./.env; set +a
cargo run -p app             # API on :7790
cd web-ui && npm ci && npm run dev   # http://localhost:5173, proxies /api to :7790
```

With the dev server, add `http://localhost:5173/oauth/callback` to `REGISTRY_VULTR__OAUTH_REDIRECT_URI`.

## Connecting Vultr

**API key.** In the Vultr portal open *Account → API*, enable the API, and
allow the IP address of the machine running this server. Add a provider with
the key; the server checks it with Vultr before saving it.

**OAuth2.** The OAuth application belongs to the server, not to each
provider.

1. Register an OAuth application in the Vultr Console (*Manage Organization →
   OAuth Applications*, root user only). Its callback URLs are the ones in
   `REGISTRY_VULTR__OAUTH_REDIRECT_URI` (default
   `http://localhost:8080/oauth/callback`). Serving the UI on several
   domains? List one callback per domain, separated by commas; a login uses
   the one on the domain the browser is on, and the add provider dialog
   shows which.
   Vultr accepts `https://` callbacks, and `http://` only for `localhost`
   while the application is a draft. A draft can be authorized only by
   accounts on its allowlist.
2. Put its client id, client secret, and OIDC provider id
   (`oidc_provider_id` on the application) in `.env`:

   ```sh
   VULTR_CLIENT_ID=...
   VULTR_CLIENT_SECRET=...
   VULTR_OIDC_PROVIDER=...
   ```

   `docker compose` passes them to the app. Outside Docker, export the same
   variables, or `REGISTRY_VULTR__OAUTH_CLIENT_ID`, `..._CLIENT_SECRET`, and
   `..._PROVIDER_ID`, which win when both are set.
3. Add a provider, choose **OAuth2**, and give it a name. You go straight to
   Vultr, approve access, and land back on the provider's registries.

Without all three values the OAuth2 option is disabled and only API keys work.

The browser goes to the consent screen named by the provider's discovery
document (`/v2/oidc/provider/{id}/.well-known/openid-configuration`), and the
code is exchanged at its token endpoint with the client id and secret as HTTP
Basic credentials ([Vultr: How to Use PKCE with Vultr
OAuth](https://docs.vultr.com/platform/iam/oauth/access-tokens/how-to-use-pkce-with-vultr-oauth)).
Vultr rotates refresh tokens on every use; the server stores each new one.

Access tokens are refreshed before they expire, and once more if Vultr answers
401. If the refresh token is rejected, the stored tokens are dropped and the
provider shows **Not connected** until you connect again.

## HTTP API

Everything under `/api` needs `Authorization: Bearer <token>` from
`POST /auth/login`. Each route needs the grant described under the roles
above: `GET` needs Read, `DELETE` needs Delete, other writes need Write, and
user and provider management needs an admin.
`{image}` is the repository's `id` from the list, not its name. Vultr uses
base64url of the name without the registry prefix (`simjos/backend` is
`c2ltam9zL2JhY2tlbmQ`) and answers 404 to the name.

| Method | Path |
|---|---|
| `POST` | `/auth/login` |
| `GET` | `/health` |
| `GET` / `PUT` | `/api/me` (with the user's grants), `/api/me/password` |
| `GET` / `POST` | `/api/users` (admin) |
| `PUT` / `DELETE` | `/api/users/{uid}` (admin) |
| `GET` / `PUT` | `/api/users/{uid}/grants` (admin; `PUT` replaces all) |
| `GET` / `POST` | `/api/providers` |
| `GET` / `PUT` / `DELETE` | `/api/providers/{pid}` |
| `POST` | `/api/providers/{pid}/test` |
| `POST` | `/api/providers/{pid}/oauth/start` |
| `GET` | `/api/provider-kinds` |
| `GET` | `/api/oauth/config` |
| `POST` | `/api/oauth/callback` |
| `GET` | `/api/providers/{pid}/regions`, `/plans` |
| `GET` / `POST` | `/api/providers/{pid}/registries` |
| `GET` / `DELETE` | `/api/providers/{pid}/registries/{rid}` |
| `GET` | `.../registries/{rid}/repositories` |
| `GET` / `PUT` / `DELETE` | `.../repositories/{image}` |
| `GET` | `.../repositories/{image}/artifacts` |
| `DELETE` | `.../repositories/{image}/artifacts/{digest}` |
| `POST` | `.../registries/{rid}/docker-credentials` |
| `GET` | `.../registries/{rid}/robots` |
| `PUT` / `DELETE` | `.../robots/{name}` |
| `GET` / `POST` | `.../retention/rules` |
| `PUT` / `DELETE` | `.../retention/rules/{rule_id}` |
| `PUT` | `.../retention/schedule` |
| `POST` | `.../retention/executions` |

List endpoints take `per_page` and `cursor` and return
`{ items, total, next_cursor, prev_cursor }`.

## Known limits

Vultr's API documentation site refuses automated fetches, so endpoint paths and
JSON shapes follow the official Go client
([`govultr/container_registry.go`](https://github.com/vultr/govultr/blob/master/container_registry.go)).
Repository listing and the repository id were checked against a live account.
These points are not yet:

- **Deleting a single tag.** The API deletes an artifact by digest, and every
  tag on that digest goes with it. The delete dialog lists those tags.
- **OAuth2 login.** Built from Vultr's OAuth guides and mock-tested; not yet
  run end to end against a real application.
- **Retention rule fields.** `rule_type` uses Harbor's template names
  (`latestPushedK`, `nDaysSinceLastPush`, ...) and the match actions use
  `matches`; Vultr may expect other values.
- **Robot accounts.** The API has no create call, so robots are created in the
  Vultr portal and managed here.
- **Docker Hub tag digests.** The published schema has a digest only per
  platform image; tags are grouped by the top-level `digest` the API returns
  and fall back to the first image's digest. Not yet checked against a live
  account.

## Development

```sh
make check      # Rust tests, fmt, clippy, web lint, web tests, web build
make test-db    # Rust tests including the Postgres ones (throwaway container)
```

Rules for AI agents working on this repo are in [`AGENTS.md`](AGENTS.md).

## Tasks

| Task | Status |
|---|---|
| Workspace, CI, Docker, agent rules | Done |
| Image publishing and deployment in CI (see [docs/operations.md](docs/operations.md)) | Done |
| Storage: users, providers, OAuth states, encrypted secrets | Done |
| Vultr client: registries, repositories, artifacts, robots, retention, docker credentials | Done |
| OAuth2 with PKCE, token refresh | Done |
| OAuth2 callback per domain (several hosts, one OAuth application) | Done |
| API with JWT sessions and admin write guard | Done |
| Web UI: providers, registries, repositories, artifacts, robots, retention, docker login | Done |
| Verify the "Known limits" against a live Vultr account | To do |
| Users with roles and per-provider / per-registry Read, Write, Delete grants | Done |
| Provider kinds listed by the server; add provider dialog picks one | Done |
| Docker Hub provider (read-only) | Done |
| Check Docker Hub against a live account | To do |
