import type { Artifact } from "../api/types";

/** Artifacts whose digest or any tag contains `query`. */
export function filterArtifacts(items: Artifact[], query: string): Artifact[] {
  const q = query.trim().toLowerCase();
  if (!q) return items;
  return items.filter((a) => a.digest.toLowerCase().includes(q) || a.tags.some((t) => t.name.toLowerCase().includes(q)));
}
