import type { DockerConfig } from "../api/types";

export interface Login {
  host: string;
  username: string;
  password: string;
}

/** Single-quote for POSIX shells. */
export function shellQuote(value: string): string {
  return `'${value.replace(/'/g, `'\\''`)}'`;
}

/** Pull host, user, and password out of a Docker `config.json`. */
export function loginFromConfig(config: DockerConfig): Login | null {
  const [host, entry] = Object.entries(config.auths ?? {})[0] ?? [];
  if (!host || !entry) return null;
  if (entry.username && entry.password) return { host, username: entry.username, password: entry.password };
  if (!entry.auth) return null;
  const decoded = atob(entry.auth);
  const at = decoded.indexOf(":");
  if (at < 0) return null;
  return { host, username: decoded.slice(0, at), password: decoded.slice(at + 1) };
}
