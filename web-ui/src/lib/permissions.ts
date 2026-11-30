import type { Access, Grant, Me } from "../api/types";

/**
 * Mirror of `Permissions::allows` on the server. `registry: null` asks for a
 * provider-wide grant, which creating a registry needs. The server decides;
 * this only disables what it would refuse.
 */
export function allows(me: Me | undefined, provider: string, registry: string | null, access: Access): boolean {
  if (!me) return false;
  if (me.admin) return true;
  return me.grants.some(
    (g) =>
      g.provider_id === provider &&
      has(g, access) &&
      (g.registry_id === null || (registry !== null && g.registry_id === registry)),
  );
}

function has(g: Grant, access: Access): boolean {
  if (access === "read") return g.read || g.write || g.delete;
  return g[access];
}

export const NO_ACCESS = "You don't have access to do this";
