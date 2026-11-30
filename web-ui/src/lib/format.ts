import type { Platform } from "../api/types";

/** `1536` -> `1.5 KB`. Binary units, as registries report sizes. */
export function formatBytes(bytes: number | null | undefined): string {
  if (bytes == null || !Number.isFinite(bytes)) return "n/a";
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = -1;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value >= 100 ? value.toFixed(0) : value.toFixed(1)} ${units[unit]}`;
}

/** `sha256:0123456789abcdef...` -> `sha256:0123456789ab`. */
export function shortDigest(digest: string): string {
  const [algo, hex] = digest.includes(":") ? digest.split(":", 2) : ["", digest];
  const short = hex.slice(0, 12);
  return algo ? `${algo}:${short}` : short;
}

/** Provider timestamps come in several shapes; show them in local time when parseable. */
export function formatTime(value: string | null | undefined): string {
  if (!value) return "n/a";
  const parsed = new Date(value.includes("T") ? value : value.replace(" ", "T") + "Z");
  if (Number.isNaN(parsed.getTime())) return value;
  return parsed.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
}

/**
 * Image reference without a tag. Vultr's repository names already start with
 * the registry name that ends the URN, so only the host is prepended then.
 */
export function imageRef(urn: string, name: string): string {
  const slash = urn.indexOf("/");
  if (slash < 0) return `${urn}/${name}`;
  const namespace = urn.slice(slash + 1);
  return name.startsWith(`${namespace}/`) ? `${urn.slice(0, slash)}/${name}` : `${urn}/${name}`;
}

/** A real content digest; providers without one get a placeholder id. */
export function isDigest(value: string): boolean {
  return /^sha256:[0-9a-f]+$/.test(value);
}

/** `linux/arm64/v8`, as `docker pull --platform` spells it. */
export function platformLabel(p: Platform): string {
  return [p.os, p.architecture, p.variant].filter(Boolean).join("/");
}

/** The `docker pull` reference for a tag or digest. */
export function pullRef(image: string, ref: string): string {
  return ref.startsWith("sha256:") ? `${image}@${ref}` : `${image}:${ref}`;
}

/** Human summary of a retention rule template. */
export function describeTemplate(template: string, param: number | null): string {
  const n = param ?? 0;
  switch (template) {
    case "latestPushedK":
      return `Keep the ${n} most recently pushed`;
    case "latestPulledN":
      return `Keep the ${n} most recently pulled`;
    case "nDaysSinceLastPush":
      return `Keep anything pushed in the last ${n} days`;
    case "nDaysSinceLastPull":
      return `Keep anything pulled in the last ${n} days`;
    case "always":
      return "Keep everything";
    default:
      return param == null ? template : `${template} (${n})`;
  }
}
