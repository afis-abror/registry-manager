import { describe, expect, it } from "vitest";
import type { Artifact } from "../api/types";
import { filterArtifacts } from "./artifacts";

const artifact = (digest: string, tags: string[]): Artifact => ({
  digest,
  kind: "IMAGE",
  media_type: null,
  size_bytes: 1,
  tags: tags.map((name) => ({ name, immutable: false, pushed_at: null, pulled_at: null })),
  pushed_at: null,
  pulled_at: null,
});

describe("filterArtifacts", () => {
  const items = [artifact("sha256:aaa", ["v1", "latest"]), artifact("sha256:bbb", []), artifact("sha256:ccc", ["v2"])];

  it("matches tags and digests, case-insensitively", () => {
    expect(filterArtifacts(items, "LATEST").map((a) => a.digest)).toEqual(["sha256:aaa"]);
    expect(filterArtifacts(items, "bbb").map((a) => a.digest)).toEqual(["sha256:bbb"]);
    expect(filterArtifacts(items, "  ")).toHaveLength(3);
  });

  it("matches platforms", () => {
    const multi = { ...artifact("sha256:ddd", ["v3"]), platforms: [{ os: "linux", architecture: "arm64", variant: "v8", size_bytes: 1 }] };
    expect(filterArtifacts([...items, multi], "arm64").map((a) => a.digest)).toEqual(["sha256:ddd"]);
    expect(filterArtifacts([...items, multi], "linux/arm64/v8")).toHaveLength(1);
  });
});
