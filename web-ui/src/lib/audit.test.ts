import { describe, expect, it } from "vitest";
import { actionLabel, detailRows, isDestructive } from "./audit";

describe("audit labels", () => {
  it("names a retention run only as far as the entry knows", () => {
    expect(actionLabel({ action: "retention.run", outcome: "success", detail: { dry_run: true } })).toBe("Ran retention (dry run)");
    expect(actionLabel({ action: "retention.run", outcome: "success", detail: { dry_run: false } })).toBe("Ran retention (deletes)");
    // Refused before the handler read the body.
    expect(actionLabel({ action: "retention.run", outcome: "denied", detail: null })).toBe("Ran retention");
    expect(isDestructive({ action: "retention.run", detail: { dry_run: false } })).toBe(true);
  });

  it("tells failed sign-ins apart and keeps unknown actions as recorded", () => {
    expect(actionLabel({ action: "login", outcome: "failure", detail: null })).toBe("Sign-in failed");
    expect(actionLabel({ action: "POST /api/new", outcome: "success", detail: null })).toBe("POST /api/new");
  });

  it("lists detail facts, skipping empty ones", () => {
    expect(detailRows({ dry_run: false, role: null, grants: [{ read: true }] })).toEqual([
      ["dry run", "false"],
      ["grants", '[{"read":true}]'],
    ]);
  });
});
