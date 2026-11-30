import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { api } from "../api/client";
import { useAuth } from "../store/auth";
import { renderRoute } from "../test/utils";
import RepositoryDetail from "./RepositoryDetail";

const caps = { delete_images: true, delete_repositories: true, manage_registries: true, repository_description: true, robots: true, retention: true, docker_credentials: true };

const ADMIN = { username: "admin", role: "admin", admin: true, grants: [] };
const READER = {
  username: "reader",
  role: "user",
  admin: false,
  grants: [{ provider_id: "p1", registry_id: "r1", read: true, write: false, delete: false }],
};

const PLATFORMS = [
  { os: "linux", architecture: "amd64", variant: null, size_bytes: 1024 },
  { os: "linux", architecture: "arm64", variant: "v8", size_bytes: 1024 },
];

const TAGS = ["v1", "latest"];
const tagsOf = (names: string[]) => names.map((name) => ({ name, immutable: false, pushed_at: null, pulled_at: null }));

function mockApi(me: object = ADMIN, platforms: object[] | null = PLATFORMS, repo: object = {}, tags: string[] = TAGS) {
  vi.spyOn(api, "get").mockImplementation(async (url: string) => {
    if (url === "/api/me") return { data: me };
    if (url === "/api/providers/p1") return { data: { id: "p1", name: "Vultr", capabilities: caps } };
    if (url.endsWith("/registries/r1")) return { data: { id: "r1", name: "prod", urn: "sjc.vultrcr.com/prod" } };
    if (url.endsWith("/artifacts"))
      return {
        data: {
          items: [
            {
              digest: "sha256:0123456789abcdef",
              kind: "IMAGE",
              size_bytes: 2048,
              tags: tagsOf(tags),
              pushed_at: null,
              pulled_at: null,
              media_type: "application/vnd.oci.image.index.v1+json",
              platforms,
            },
          ],
          total: 1,
          next_cursor: null,
          prev_cursor: null,
        },
      };
    if (url.endsWith("/repositories/dGVhbS9hcHA"))
      return { data: { id: "dGVhbS9hcHA", name: "prod/team/app", description: "", pull_count: 3, artifact_count: 1, ...repo } };
    throw new Error(`unexpected GET ${url}`);
  });
}

const route = { path: "/providers/:pid/registries/:rid/repositories/:image", url: "/providers/p1/registries/r1/repositories/dGVhbS9hcHA" };

describe("RepositoryDetail", () => {
  it("names every tag that goes with a deleted artifact and calls the digest URL", async () => {
    mockApi();
    const del = vi.spyOn(api, "delete").mockResolvedValue({ data: null });
    renderRoute(<RepositoryDetail />, route);

    await userEvent.click(await screen.findByRole("button", { name: "Actions for sha256:0123456789ab" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Delete" }));
    expect(await screen.findByText(/All 2 tags on it go with it/)).toBeInTheDocument();
    expect(screen.getByText("v1, latest")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Delete artifact" }));
    await waitFor(() =>
      expect(del).toHaveBeenCalledWith("/api/providers/p1/registries/r1/repositories/dGVhbS9hcHA/artifacts/sha256%3A0123456789abcdef"),
    );
  });

  it("titles the page by name and builds the pull reference from the registry host", async () => {
    mockApi();
    vi.spyOn(api, "delete").mockResolvedValue({ data: null });
    renderRoute(<RepositoryDetail />, route);
    expect(await screen.findByRole("heading", { name: "prod/team/app" })).toBeInTheDocument();
    expect(await screen.findByText("sjc.vultrcr.com/prod/team/app")).toBeInTheDocument();
  });

  it("lists the platforms of a multi-arch artifact", async () => {
    mockApi();
    renderRoute(<RepositoryDetail />, route);
    expect(await screen.findByRole("columnheader", { name: "Platforms" })).toBeInTheDocument();
    // Once in the column, once under the tags on narrow screens.
    expect(screen.getAllByText("linux/arm64/v8")).toHaveLength(2);
    expect(screen.getAllByText("linux/amd64")).toHaveLength(2);
  });

  it("keeps a long tag on one line but whole in the DOM", async () => {
    mockApi();
    renderRoute(<RepositoryDetail />, route);
    const tag = await screen.findByText("latest");
    expect(tag).toHaveClass("truncate");
    expect(tag.parentElement).toHaveAttribute("title", "latest");
    expect(tag.parentElement?.parentElement).toHaveClass("flex-nowrap");
  });

  it("folds platforms past the fourth into +N", async () => {
    const arches = ["amd64", "arm64", "386", "ppc64le", "riscv64", "s390x"];
    mockApi(
      ADMIN,
      arches.map((architecture) => ({ os: "linux", architecture, variant: null, size_bytes: 1 })),
    );
    renderRoute(<RepositoryDetail />, route);
    // Once in the column, once under the tags on narrow screens.
    const more = await screen.findAllByText("+2");
    expect(more[0]).toHaveAttribute("title", "linux/riscv64\nlinux/s390x");
    expect(screen.queryByText("linux/s390x")).not.toBeInTheDocument();
  });

  it("folds tags past the third into +N", async () => {
    mockApi(ADMIN, null, {}, ["latest", "v3", "v2", "v1", "sha-0123456789abcdef0123456789abcdef01234567"]);
    renderRoute(<RepositoryDetail />, route);
    const more = await screen.findByText("+2");
    expect(more).toHaveAttribute("title", "v1\nsha-0123456789abcdef0123456789abcdef01234567");
    expect(screen.queryByText("v1", { selector: "span.truncate" })).not.toBeInTheDocument();
  });

  it("says when a repository is archived", async () => {
    mockApi(ADMIN, null, { archived: true });
    renderRoute(<RepositoryDetail />, route);
    expect(await screen.findByText(/Archived on .*nothing new can be pushed/)).toBeInTheDocument();
  });

  it("leaves out the platforms column when the provider does not list them", async () => {
    mockApi(ADMIN, null);
    renderRoute(<RepositoryDetail />, route);
    expect(await screen.findByText("latest")).toBeInTheDocument();
    expect(screen.queryByRole("columnheader", { name: "Platforms" })).not.toBeInTheDocument();
    expect(screen.queryByText(/Multi-arch/)).not.toBeInTheDocument();
  });

  it("holds the table's place with a skeleton while artifacts load", async () => {
    vi.spyOn(api, "get").mockImplementation(() => new Promise(() => {}));
    renderRoute(<RepositoryDetail />, route);
    expect(await screen.findByRole("status", { name: "Loading artifacts" })).toBeInTheDocument();
    expect(screen.queryByText("Loading")).not.toBeInTheDocument();
  });

  it("keeps Delete in the menu for a read-only user, disabled", async () => {
    useAuth.setState({ role: "user" });
    mockApi(READER);
    renderRoute(<RepositoryDetail />, route);
    await userEvent.click(await screen.findByRole("button", { name: "Actions for sha256:0123456789ab" }));
    const del = await screen.findByRole("menuitem", { name: "Delete" });
    expect(del).toHaveAttribute("data-disabled");
    expect(del).toHaveAttribute("title", "You don't have access to do this");
    expect(screen.queryByRole("button", { name: "Edit description" })).not.toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "Copy digest" })).not.toHaveAttribute("data-disabled");
  });

  it("keeps Delete disabled, with the reason, when the provider cannot delete", async () => {
    vi.spyOn(api, "get").mockImplementation(async (url: string) => {
      if (url === "/api/me") return { data: ADMIN };
      if (url === "/api/providers/p1")
        return { data: { id: "p1", name: "Hub", kind_label: "Docker Hub", capabilities: { ...caps, delete_images: false } } };
      if (url.endsWith("/registries/r1")) return { data: { id: "r1", name: "me", urn: "docker.io/me" } };
      if (url.endsWith("/artifacts"))
        return {
          data: {
            items: [{ digest: "sha256:0123456789abcdef", kind: "IMAGE", media_type: null, size_bytes: 1, tags: [], pushed_at: null, pulled_at: null }],
            total: null,
            next_cursor: null,
            prev_cursor: null,
          },
        };
      if (url.endsWith("/repositories/dGVhbS9hcHA"))
        return { data: { id: "dGVhbS9hcHA", name: "me/app", description: "", pull_count: 3, artifact_count: null } };
      throw new Error(`unexpected GET ${url}`);
    });
    renderRoute(<RepositoryDetail />, route);
    // No update time from the provider: the line leaves it out instead of "n/a".
    expect(await screen.findByText("3 pulls")).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Actions for sha256:0123456789ab" }));
    const del = await screen.findByRole("menuitem", { name: "Delete" });
    expect(del).toHaveAttribute("data-disabled");
    expect(del).toHaveAttribute("title", "Docker Hub cannot delete images through its API");
  });

  it("on an OCI registry deletes images but not the whole repository", async () => {
    vi.spyOn(api, "get").mockImplementation(async (url: string) => {
      if (url === "/api/me") return { data: ADMIN };
      if (url === "/api/providers/p1")
        return { data: { id: "p1", name: "zot", kind_label: "zot", capabilities: { ...caps, delete_repositories: false } } };
      if (url.endsWith("/registries/r1")) return { data: { id: "r1", name: "zot.local:5000", urn: "zot.local:5000" } };
      if (url.endsWith("/artifacts"))
        return {
          data: {
            items: [{ digest: "sha256:0123456789abcdef", kind: "IMAGE", media_type: null, size_bytes: 1, tags: [], pushed_at: null, pulled_at: null }],
            total: null,
            next_cursor: null,
            prev_cursor: null,
          },
        };
      if (url.endsWith("/repositories/dGVhbS9hcHA"))
        return { data: { id: "dGVhbS9hcHA", name: "team/app", description: "", pull_count: null, artifact_count: null, updated_at: null } };
      throw new Error(`unexpected GET ${url}`);
    });
    renderRoute(<RepositoryDetail />, route);
    expect(await screen.findByText("zot.local:5000/team/app")).toBeInTheDocument();
    expect(screen.queryByText(/pulls/)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Actions for team/app" }));
    const repoDelete = await screen.findByRole("menuitem", { name: "Delete repository" });
    expect(repoDelete).toHaveAttribute("data-disabled");
    expect(repoDelete.getAttribute("title")).toMatch(/delete their images instead/);
    await userEvent.keyboard("{Escape}");
    await userEvent.click(await screen.findByRole("button", { name: "Actions for sha256:0123456789ab" }));
    expect(await screen.findByRole("menuitem", { name: "Delete" })).not.toHaveAttribute("data-disabled");
  });
});
