import { describe, expect, it } from "vitest";
import { describeTemplate, formatBytes, imageRef, pullRef, shortDigest } from "./format";

describe("formatBytes", () => {
  it("uses binary units", () => {
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(250 * 1024 * 1024)).toBe("250 MB");
    expect(formatBytes(null)).toBe("n/a");
  });
});

describe("shortDigest", () => {
  it("keeps the algorithm and twelve hex characters", () => {
    expect(shortDigest("sha256:0123456789abcdef0123")).toBe("sha256:0123456789ab");
  });
});

describe("pullRef", () => {
  it("uses @ for digests and : for tags", () => {
    expect(pullRef("sjc.vultrcr.com/prod/app", "v1")).toBe("sjc.vultrcr.com/prod/app:v1");
    expect(pullRef("sjc.vultrcr.com/prod/app", "sha256:abc")).toBe("sjc.vultrcr.com/prod/app@sha256:abc");
  });
});

describe("describeTemplate", () => {
  it("names the known Harbor templates", () => {
    expect(describeTemplate("latestPushedK", 10)).toBe("Keep the 10 most recently pushed");
    expect(describeTemplate("custom", null)).toBe("custom");
  });
});

describe("imageRef", () => {
  it("does not repeat the registry name Vultr already puts in the repository name", () => {
    expect(imageRef("sgp.vultrcr.com/ngsid", "ngsid/simjos/backend")).toBe("sgp.vultrcr.com/ngsid/simjos/backend");
  });
  it("prepends the whole URN when the name has no registry prefix", () => {
    expect(imageRef("sgp.vultrcr.com/ngsid", "app")).toBe("sgp.vultrcr.com/ngsid/app");
  });
});
