import { describe, expect, it } from "vitest";
import type { Me } from "../api/types";
import { allows } from "./permissions";

const user = (grants: Me["grants"]): Me => ({ username: "u", role: "user", admin: false, grants });

describe("allows", () => {
  it("lets a provider-wide grant cover every registry, and create registries", () => {
    const me = user([{ provider_id: "p", registry_id: null, read: true, write: true, delete: false }]);
    expect(allows(me, "p", "r9", "write")).toBe(true);
    expect(allows(me, "p", null, "write")).toBe(true);
    expect(allows(me, "p", "r9", "delete")).toBe(false);
    expect(allows(me, "q", "r9", "read")).toBe(false);
  });

  it("keeps a registry grant on its registry, with delete implying read", () => {
    const me = user([{ provider_id: "p", registry_id: "r1", read: false, write: false, delete: true }]);
    expect(allows(me, "p", "r1", "read")).toBe(true);
    expect(allows(me, "p", "r2", "read")).toBe(false);
    expect(allows(me, "p", null, "read")).toBe(false);
  });

  it("lets admins do anything and nobody act before /api/me answers", () => {
    expect(allows({ username: "a", role: "admin", admin: true, grants: [] }, "p", null, "delete")).toBe(true);
    expect(allows(undefined, "p", "r", "read")).toBe(false);
  });
});
