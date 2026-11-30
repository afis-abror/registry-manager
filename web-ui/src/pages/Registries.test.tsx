import { screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { api } from "../api/client";
import { renderRoute } from "../test/utils";
import Registries from "./Registries";

const ME = { username: "admin", role: "admin", admin: true, grants: [] };
const HUB_CAPS = { delete_images: false, manage_registries: false, repository_description: false, robots: false, retention: false, docker_credentials: false };

const namespace = (name: string) => ({
  id: name,
  name,
  urn: `docker.io/${name}`,
  public: null,
  region: null,
  created_at: null,
  storage_used_bytes: null,
  storage_allowed_bytes: null,
  monthly_price: null,
  root_username: null,
});

function mockHub(namespaces: string[]) {
  vi.spyOn(api, "get").mockImplementation(async (url: string) => {
    if (url === "/api/me") return { data: ME };
    if (url === "/api/providers/p1")
      return { data: { id: "p1", name: "Hub", kind: "docker_hub", kind_label: "Docker Hub", auth_method: "api_key", connected: true, capabilities: HUB_CAPS } };
    if (url === "/api/providers/p1/registries")
      return { data: { items: namespaces.map(namespace), total: namespaces.length, next_cursor: null, prev_cursor: null } };
    throw new Error(`unexpected GET ${url}`);
  });
}

const route = { path: "/providers/:pid", url: "/providers/p1" };

describe("Registries", () => {
  it("opens the only namespace of a Docker Hub account straight away", async () => {
    mockHub(["me"]);
    renderRoute(<Registries />, route);
    expect(await screen.findByText("navigated away")).toBeInTheDocument();
  });

  it("leaves out region, storage, and price when no registry has them", async () => {
    mockHub(["me", "my-org"]);
    renderRoute(<Registries />, route);
    expect(await screen.findByRole("link", { name: "my-org" })).toBeInTheDocument();
    for (const column of ["Region", "Storage", "Price"]) {
      expect(screen.queryByRole("columnheader", { name: column })).not.toBeInTheDocument();
    }
    expect(screen.getByRole("columnheader", { name: "Pull prefix" })).toBeInTheDocument();
  });
});
