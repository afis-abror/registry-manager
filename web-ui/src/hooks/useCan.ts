import { useMe } from "../api/queries";
import { allows } from "../lib/permissions";

/** What the signed-in user may do on a registry, or provider-wide with `registry` null. */
export function useCan(provider: string, registry: string | null) {
  const me = useMe().data;
  return {
    read: allows(me, provider, registry, "read"),
    write: allows(me, provider, registry, "write"),
    delete: allows(me, provider, registry, "delete"),
  };
}
