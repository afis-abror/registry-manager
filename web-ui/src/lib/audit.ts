import type { AuditEntry } from "../api/types";

const ACTIONS: Record<string, string> = {
  login: "Signed in",
  logout: "Signed out",
  "password.change": "Changed own password",
  "user.create": "Added user",
  "user.update": "Changed user",
  "user.delete": "Deleted user",
  "user.grants": "Changed user access",
  "provider.create": "Added provider",
  "provider.update": "Changed provider",
  "provider.delete": "Removed provider",
  "provider.test": "Tested provider",
  "provider.oauth_start": "Started OAuth2 login",
  "provider.oauth_connect": "Connected with OAuth2",
  "registry.create": "Created registry",
  "registry.delete": "Deleted registry",
  "repository.update": "Changed description",
  "repository.delete": "Deleted repository",
  "artifact.delete": "Deleted image",
  "docker_credentials.issue": "Issued Docker login",
  "robot.update": "Changed robot",
  "robot.delete": "Deleted robot",
  "retention.rule_create": "Added retention rule",
  "retention.rule_update": "Changed retention rule",
  "retention.rule_delete": "Deleted retention rule",
  "retention.schedule": "Set retention schedule",
  "retention.run": "Ran retention",
};

/** What an entry did, in words. Unknown actions show as recorded. */
export function actionLabel(e: Pick<AuditEntry, "action" | "outcome" | "detail">): string {
  if (e.action === "login" && e.outcome !== "success") return "Sign-in failed";
  // A run refused before it started has no detail, so it is not called either.
  if (e.action === "retention.run" && e.detail?.dry_run === false) return "Ran retention (deletes)";
  if (e.action === "retention.run" && e.detail?.dry_run === true) return "Ran retention (dry run)";
  return ACTIONS[e.action] ?? e.action;
}

/** Filter choices: a group ends in `.` and matches every action in it. */
export const ACTION_FILTERS = [
  { value: "", label: "All actions" },
  { value: "login", label: "Sign-ins" },
  { value: "logout", label: "Sign-outs" },
  { value: "user.", label: "Users and access" },
  { value: "provider.", label: "Providers" },
  { value: "registry.", label: "Registries" },
  { value: "repository.", label: "Repositories" },
  { value: "artifact.", label: "Images" },
  { value: "docker_credentials.", label: "Docker logins" },
  { value: "robot.", label: "Robots" },
  { value: "retention.", label: "Retention" },
];

/** Deletes and real retention runs stand out in the list. */
export function isDestructive(e: Pick<AuditEntry, "action" | "detail">): boolean {
  return e.action.endsWith(".delete") || (e.action === "retention.run" && e.detail?.dry_run === false);
}

/** The thing acted on and where it lives, as two short lines. */
export function targetLines(e: AuditEntry): { main: string | null; where: string | null } {
  const where = [e.provider_name, e.registry_id && e.registry_id !== "default" ? e.registry_id : null].filter(Boolean).join(" · ");
  if (e.target) return { main: e.target, where: where || null };
  return { main: where || null, where: null };
}

/** `detail` as label/value rows; nested values as compact JSON. */
export function detailRows(detail: AuditEntry["detail"]): [string, string][] {
  if (!detail) return [];
  return Object.entries(detail)
    .filter(([, v]) => v != null)
    .map(([k, v]) => [k.replace(/_/g, " "), typeof v === "string" ? v : JSON.stringify(v)]);
}
