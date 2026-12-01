# AGENTS.md: working rules for all AI agents on this repo

These rules are **mandatory for every AI model/agent** working in this
repository (Kiro, Claude, Gemini, Cursor, Copilot, or any other). Read this
file at the start of every session.

---

## Rule 1: Always use the skills in `.agents/skills/`

Before producing or changing any work, **consult the relevant skill(s)** under
[`.agents/skills/`](.agents/skills/) and **apply their rules to your output**.
Skills are not optional reference material; they are the standard this project
is held to.

> `.agents/` is local agent tooling and is git-ignored, so each contributor
> provides it in their own checkout. The links below resolve against your local
> `.agents/skills/` directory.

| Skill | When it applies |
|-------|-----------------|
| [`rust-skills`](.agents/skills/rust-skills/SKILL.md) | Any time you write, review, or refactor **Rust** code. |
| [`antislop`](.agents/skills/antislop/SKILL.md) | The core anti-slop filter. Load whenever generating prose, docs, UI, or code. |
| [`antislop-code`](.agents/skills/antislop-code/SKILL.md) | Whenever writing or editing **code comments**. |
| [`antislop-copywriting`](.agents/skills/antislop-copywriting/SKILL.md) | Whenever writing or editing **user-facing copy / docs / README prose**. |
| [`antislop-human`](.agents/skills/antislop-human/SKILL.md) | Whenever making output read as human-written rather than AI-generated. |
| [`find-skills`](.agents/skills/find-skills/SKILL.md) | When a needed capability might exist as an installable skill. |

1. **Identify** which skills match the task.
2. **Load and read** the matching `SKILL.md` (and the `rules/*.md` files it
   points to) before writing.
3. **Apply** the rules to the work you produce.

## Rule 2: Confirm the skill was applied before moving on

At the end of each task, state briefly:

- which skill(s) were applicable,
- the concrete rules you applied (by identifier, e.g. `err-thiserror-lib`,
  `doc-errors-section`),
- that the skill checklist passed (for antislop skills, the Delivery Gate /
  checklist).

If no skill applies to a task, say so explicitly rather than skipping silently.

## Rule 3: Verify; commit only when told

- After each change run `cargo build`, `cargo clippy --workspace --all-targets
  -- -D warnings`, and `make test-db` (Rust tests against a throwaway Postgres;
  plain `cargo test` skips the database tests). For `web-ui/` run
  `npm run lint`, `npm test`, and `npm run build`.
- Keep `README.md` current: mark the task Done in its checklist.
- Stop after the work is verified. **Do not commit, push, or tag unless the
  user asks for it in that same message.** See "Commits, pushes and tags".

## Rule 4: Screenshot every UI change and store it in S3

Every change that alters what a page shows (anything under `web-ui/src/`
except tests, `*.md`, and pure refactors with no visible effect) ends with
screenshots of the changed pages:

1. Run the changed UI against a backend: the local stack (`make up`,
   `http://localhost:8080`) or `npm run dev` in `web-ui/` with the server on
   port 7790 (`BASE_URL=http://localhost:5173`). The stack only shows the
   change after it is rebuilt; check the version in the sidebar footer.
2. Run `scripts/ui-screenshots.sh <route>...` with every route the change
   touches. It logs in (local `admin`/`admin` by default), takes each page at
   1440 px and 390 px width, and uploads them to
   `s3://afisme/registry-manager-screenshots-dev/ui/<UTC date>/<short commit>/`,
   with `-dirty` after the commit while `web-ui/` has uncommitted changes.
3. Open at least one image and check it shows the change, not a login page or
   an error.
4. List the uploaded `s3://` keys in the final report.

The R2 keys live in a git-ignored `.auth` file in this repo's root; the script
reads them and never prints them. Never print, paste, or log `.auth`. If it is
missing, take the screenshots locally and say the upload was skipped. Pages
that need provider data use a mock Vultr API or the user's own account (read
only, see below); say so when a screenshot could not show a state.

---

## MANDATORY: live registries are read-only by default

The server holds credentials that can delete images and whole registries.

- Tests use mock HTTP servers (`wiremock`), never a real Vultr or Docker Hub
  account.
- Against a real account, only `GET` requests are allowed by default. Any
  create, update, delete, docker-credential issue, or retention run needs the
  user to ask for that exact action in the current message.
- Never print, log, or paste an API key, OAuth token, client secret, robot
  secret, or `REGISTRY_SECRET_KEY`. Provider responses that contain one (the
  registry root password, robot secrets) are not deserialized by
  `crates/vultr/src/wire.rs`; keep it that way.

## Vultr API reference

Vultr's docs site refuses automated fetches. The source of truth for endpoint
paths and JSON shapes is the official Go client,
`vultr/govultr/container_registry.go`. `crates/vultr/src/provider.rs` and
`wire.rs` mirror it. When a live response disagrees, fix `wire.rs` and add the
real shape to `crates/vultr/tests/provider.rs`.

## Docker Hub API reference

The source of truth is the published OpenAPI document,
`https://docs.docker.com/reference/api/hub/latest.yaml`. Use only operations
it documents. It has no delete for tags or repositories and no description
update, so the Docker Hub provider stays read-only; do not add the
undocumented `DELETE /v2/repositories/...` routes the Hub web UI uses unless
the user asks for exactly that.

## OCI registry and zot API reference

The OCI provider follows the OCI Distribution Spec
(`github.com/opencontainers/distribution-spec`, `spec.md`). zot's search
extension follows `pkg/extensions/search/schema.graphql` in
`github.com/project-zot/zot`; the field names in `crates/oci/src/zot.rs`
mirror it. Two things the docs do not say and a live zot showed: "never
pulled" is `1970-01-01T00:00:00Z`, and `Platform.Arch` carries the variant
(`arm64/v8`). `offset` in `requestedPage` counts items, not pages.

Try changes against the local registries (`scripts/dev-registries.sh`),
which hold copies of
public images and may be written to. Someone's real self-hosted registry is
a live account like any other: only `GET` by default.

---

## MANDATORY: only `main` may change a version

Two version numbers, one per deployable part. A commit bumps only the version
of the part it changes.

| Part | Version field | Bump when the commit stages |
|---|---|---|
| server | `version` in the root `Cargo.toml` (`[workspace.package]`) | `crates/`, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `Dockerfile`, `.dockerignore` |
| web | `version` in `web-ui/package.json` (and the matching fields in `web-ui/package-lock.json`) | anything under `web-ui/` except `*.md` |

Everything else bumps nothing: CI workflows, scripts, `docs/`, `README.md`,
`AGENTS.md`.

- **On `main`:** before a commit, check which part it touches and bump exactly
  those versions in that same commit.
- **On any other branch:** do not change either version field.

### How to bump

The **patch** component is a running counter in the `9001`, `9002`, ...
series; every routine change bumps it by one. **Minor / major** belong to the
maintainer, and on such a bump the patch counter restarts at `9001`. No
leading zeroes.

- **Server:** edit `version` in the root `Cargo.toml`, run `cargo build` so
  `Cargo.lock` follows, and stage both.
- **Web:** run `npm version patch --no-git-tag-version` in `web-ui/` and stage
  `package.json` and `package-lock.json`.

### Quick check before committing

```sh
git diff --cached --name-only | grep -E '^(crates/|Cargo\.(toml|lock)$|rust-toolchain\.toml$|Dockerfile$|\.dockerignore$)'
git diff --cached --name-only | grep '^web-ui/' | grep -v '\.md$'
```

Output from a line means that part needs its bump.

## Semgrep before commit

Scan the staged files with Semgrep CE in Docker and treat a finding as a defect:

```sh
git diff --cached --name-only --diff-filter=ACM | xargs -r \
  docker run --rm -v "$PWD:/src" -w /src semgrep/semgrep \
  semgrep scan --config=auto
```

Fix what it reports, or record a false positive with an inline `nosemgrep`
comment and a one-line reason.

## Client IP behind a proxy is not an audit finding

The server runs behind a reverse proxy (Envoy Gateway in the cluster, nginx or
the dev proxy locally). Its TCP peer is always that proxy, never the browser,
so `X-Real-IP` / `X-Forwarded-For` are the only source of the client address
on the audit trail. `crates/api/src/client_ip.rs` reads them **only** when the
peer is loopback or inside `REGISTRY_SERVER__TRUSTED_PROXIES`; any other peer
is recorded as itself. Keep it that way:

- Do not report "audit IP comes from a spoofable header" as a finding, and do
  not narrow the trust back to loopback only. Commit `3bed853` did that, and
  every entry in the cluster showed the gateway pod (`192.168.1.112`) instead
  of the user.
- A client cannot forge its address: a request that does not come from a
  trusted peer has its headers ignored, and the proxy overwrites `X-Real-IP`
  with the address it saw. `X-Forwarded-For` is read from the right, so hops
  a client adds on the left are skipped.
- What is trusted is configuration, not code. In the cluster it is the pod
  CIDR (`192.168.0.0/16`). A real finding would be a trusted range that holds
  something other than proxies, or a route to the server that bypasses the
  proxy from inside that range.

## MANDATORY: database changes update `docs/database.md`

Any commit that changes the schema (a migration in
`crates/storage/src/migration/`, a table, column, index, constraint, or what a
column holds) updates [`docs/database.md`](docs/database.md) in the same
commit, including the "Migrations" list. Before finishing, compare the
document with a local database using its "Checking this document against a
database" queries.

---

## Commits, pushes and tags

**Never commit, push, or tag on your own initiative. Each one needs an explicit
instruction from the user in the message you are acting on.**

- Finishing a task is not permission to commit. Neither is a passing test run
  or an earlier "commit" in the same conversation.
- "Commit" does not imply "push". "Push" does not imply "tag".
- Version bumps travel with the commit they belong to; never stage one for
  later.
- Stage only the intended files; never commit `target/`, `node_modules/`,
  `web-ui/dist/`, or secrets (`.env`, `.auth`, `*.pem`, `*.key`).
- Release tags are annotated, never lightweight:
  `git tag -a v<version> -m "v<version>"` on the commit whose root
  `Cargo.toml` has that version, then `git push origin main v<version>`.
  `v0.1.9004` is lightweight by mistake; leave it, do not recreate it.

If a change is ready and the user has not asked for a commit: say it is ready,
list the files touched, and stop.

---

## antislop pointer

<!-- antislop:installed -->
antislop is installed for this project. Core filter:
[`.agents/skills/antislop/SKILL.md`](.agents/skills/antislop/SKILL.md). Load
the core together with the matching skill whenever a task touches code
comments, copy/docs, or UI. For antislop tasks, ask the user, in their chat
language, whether the filter applies **during** the work or **after** it is
done, before starting.
