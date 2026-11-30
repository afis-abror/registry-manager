import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { api } from "../api/client";
import { useAuth } from "../store/auth";
import { renderRoute } from "../test/utils";
import RepositoryDetail from "./RepositoryDetail";

const caps = { delete_images: true, manage_registries: true, repository_description: true, robots: true, retention: true, docker_credentials: true };

const ADMIN = { username: "admin", role: "admin", admin: true, grants: [] };
const READER = {
  username: "reader",
  role: "user",
  admin: false,
  grants: [{ provider_id: "p1", registry_id: "r1", read: true, write: false, delete: false }],
};

function mockApi(me: object = ADMIN) {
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
              media_type: null,
              size_bytes: 2048,
              tags: [
                { name: "v1", immutable: false, pushed_at: null, pulled_at: null },
                { name: "latest", immutable: false, pushed_at: null, pulled_at: null },
              ],
              pushed_at: null,
              pulled_at: null,
            },
          ],
          total: 1,
          next_cursor: null,
          prev_cursor: null,
        },
      };
    if (url.endsWith("/repositories/dGVhbS9hcHA"))
      return { data: { id: "dGVhbS9hcHA", name: "prod/team/app", description: "", pull_count: 3, artifact_count: 1 } };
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
    expect(await screen.findByText("3 pulls · updated n/a")).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Actions for sha256:0123456789ab" }));
    const del = await screen.findByRole("menuitem", { name: "Delete" });
    expect(del).toHaveAttribute("data-disabled");
    expect(del).toHaveAttribute("title", "Docker Hub cannot delete images through its API");
  });
});
