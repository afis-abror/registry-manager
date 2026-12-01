// Mirrors the Rust types in crates/registry/src/model.rs and crates/domain.

export type Role = "admin" | "user";

/** A user's right on one provider, or one registry of it (`registry_id`). */
export interface Grant {
  provider_id: string;
  registry_id: string | null;
  read: boolean;
  write: boolean;
  delete: boolean;
}

export type Access = "read" | "write" | "delete";

/** `GET /api/me`. */
export interface Me {
  username: string;
  role: Role;
  admin: boolean;
  grants: Grant[];
  /** Still on the seeded default password. */
  must_change_password?: boolean;
}

/** `GET /api/users` entry. */
export interface UserView {
  id: string;
  username: string;
  role: Role;
  grants: number;
  created_at: number;
}
export type ProviderKind = "vultr" | "docker_hub" | "zot" | "oci";
export type AuthMethod = "api_key" | "oauth2" | "anonymous";

export interface Capabilities {
  delete_images: boolean;
  /** The OCI Distribution API has no repository delete. */
  delete_repositories: boolean;
  manage_registries: boolean;
  repository_description: boolean;
  robots: boolean;
  retention: boolean;
  docker_credentials: boolean;
}

export interface Provider {
  id: string;
  name: string;
  kind: ProviderKind;
  auth_method: AuthMethod;
  kind_label: string;
  /** The auth method as this kind names it ("Username + password"). */
  auth_label: string;
  /** Account the key belongs to (Docker ID), for kinds that need one. */
  account: string | null;
  /** Extra namespaces browsed besides the account's own. */
  namespaces: string[];
  /** Registry URL, for self-hosted kinds (OCI, zot). */
  endpoint: string | null;
  connected: boolean;
  secret_hint: string | null;
  token_expires_at: number | null;
  created_at: number;
  updated_at: number;
  capabilities: Capabilities;
}

/** One entry of `GET /api/provider-kinds`. */
export interface ProviderKindInfo {
  kind: ProviderKind;
  label: string;
  short_name: string;
  secret_label: string;
  account_label: string | null;
  takes_namespaces: boolean;
  /** Self-hosted: the user gives the registry's URL. */
  takes_endpoint: boolean;
  auth_methods: { method: AuthMethod; label: string; available: boolean }[];
}

export interface ProviderInput {
  name?: string;
  kind?: ProviderKind;
  auth_method?: AuthMethod;
  api_key?: string;
  account?: string;
  namespaces?: string[];
  endpoint?: string;
}

export interface Paged<T> {
  items: T[];
  total: number | null;
  next_cursor: string | null;
  prev_cursor: string | null;
}

export interface Registry {
  id: string;
  name: string;
  urn: string;
  public: boolean | null;
  region: string | null;
  created_at: string | null;
  storage_used_bytes: number | null;
  storage_allowed_bytes: number | null;
  monthly_price: number | null;
  root_username: string | null;
}

export interface NewRegistry {
  name: string;
  public: boolean;
  region: string;
  plan: string;
}

export interface Region {
  code: string;
  label: string;
  country: string | null;
  base_url: string | null;
}

export interface Plan {
  id: string;
  name: string;
  max_storage_mb: number;
  monthly_price: number;
}

export interface Repository {
  /** What repository URLs take; for Vultr this is not the name. */
  id: string;
  name: string;
  description: string;
  created_at: string | null;
  updated_at: string | null;
  /** Null where the registry counts no pulls (OCI). */
  pull_count: number | null;
  artifact_count: number | null;
  /** Kept and pullable, closed to pushes (Docker Hub). */
  archived?: boolean;
}

export interface Tag {
  name: string;
  immutable: boolean;
  pushed_at: string | null;
  pulled_at: string | null;
}

export interface Artifact {
  digest: string;
  kind: string | null;
  media_type: string | null;
  size_bytes: number;
  tags: Tag[];
  pushed_at: string | null;
  pulled_at: string | null;
  /** Null when the provider does not list the images inside an index. */
  platforms?: Platform[] | null;
}

export interface Platform {
  os: string;
  architecture: string;
  variant: string | null;
  size_bytes: number | null;
}

export interface Robot {
  name: string;
  description: string;
  disabled: boolean;
  duration: number;
  created_at: string | null;
  permissions: { kind: string; namespace: string; access: string[] }[];
}

export interface Selector {
  decoration: string;
  kind: string;
  pattern: string;
}

export interface RetentionRule {
  id: number;
  disabled: boolean;
  action: string;
  template: string;
  param: number | null;
  repositories: Selector[];
  tags: Selector[];
}

export interface NewRetentionRule {
  rule_type: string;
  count?: number;
  repository_action: string;
  repository_match: string;
  tag_action: string;
  tag_match: string;
  untagged: boolean;
}

export interface RetentionSchedule {
  schedule: string;
  next_scheduled_time: string | null;
}

export interface RetentionExecution {
  start_time: string | null;
  end_time: string | null;
  trigger: string | null;
  dry_run: boolean;
}

/** A Docker `config.json`: `{ auths: { host: { auth: base64("user:pass") } } }`. */
export interface DockerConfig {
  auths?: Record<string, { auth?: string; username?: string; password?: string }>;
}

export type AuditOutcome = "success" | "failure" | "denied";

/** One entry of the audit trail. Names are as they were at the time. */
export interface AuditEntry {
  id: string;
  /** Epoch millis. */
  at: number;
  user_id: string | null;
  /** On a failed sign-in, the name that was typed. */
  username: string | null;
  action: string;
  outcome: AuditOutcome;
  status: number;
  method: string;
  path: string;
  provider_id: string | null;
  provider_name: string | null;
  registry_id: string | null;
  target: string | null;
  detail: Record<string, unknown> | null;
  error: string | null;
  ip: string | null;
  user_agent: string | null;
}

export interface AuditPage {
  items: AuditEntry[];
  next_cursor: string | null;
}

export interface AuditFilter {
  user: string;
  action: string;
  outcome: AuditOutcome | "";
  q: string;
}
