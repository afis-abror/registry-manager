import type { Artifact } from "../api/types";
import { platformLabel } from "./format";

/** Artifacts whose digest, any tag, or any platform (`linux/arm64`) contains `query`. */
export function filterArtifacts(items: Artifact[], query: string): Artifact[] {
  const q = query.trim().toLowerCase();
  if (!q) return items;
  return items.filter(
    (a) =>
      a.digest.toLowerCase().includes(q) ||
      a.tags.some((t) => t.name.toLowerCase().includes(q)) ||
      (a.platforms ?? []).some((p) => platformLabel(p).toLowerCase().includes(q)),
  );
}
