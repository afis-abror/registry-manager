import { describe, expect, it } from "vitest";
import { describeTemplate, formatBytes, imageRef, platformLabel, pullRef, shortDigest } from "./format";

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

describe("platforms", () => {
  it("spells a platform like docker --platform", () => {
    expect(platformLabel({ os: "linux", architecture: "arm64", variant: "v8", size_bytes: null })).toBe("linux/arm64/v8");
    expect(platformLabel({ os: "linux", architecture: "amd64", variant: null, size_bytes: null })).toBe("linux/amd64");
  });
});
