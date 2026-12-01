import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { api } from "../api/client";
import { useAuth } from "../store/auth";
import { renderRoute } from "../test/utils";
import { AppShell } from "./AppShell";

function mockApi() {
  vi.spyOn(api, "get").mockImplementation(async (url: string) => {
    if (url === "/health") return { data: { status: "ok", version: "0.1.9001" } };
    if (url === "/api/providers")
      return {
        data: [
          { id: "p1", name: "Vultr", kind: "vultr", account: null, namespaces: [], connected: true },
          { id: "p2", name: "Hub", kind: "docker_hub", account: "me", namespaces: [], connected: true },
          { id: "p3", name: "Hub orgs", kind: "docker_hub", account: "me", namespaces: ["my-org"], connected: true },
        ],
      };
    throw new Error(`unexpected GET ${url}`);
  });
}

describe("AppShell", () => {
  it("keeps the account in the header and only versions in the sidebar footer", async () => {
    mockApi();
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: null });
    renderRoute(<AppShell />, { path: "/providers", url: "/providers" });

    expect(await screen.findByText(/^v0\.1\.9001 · web v/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Vultr" })).toHaveAttribute("href", "/providers/p1");
    // One Docker Hub namespace: straight to its repositories; with organizations, the list first.
    expect(screen.getByRole("link", { name: "Hub" })).toHaveAttribute("href", "/providers/p2/registries/me");
    expect(screen.getByRole("link", { name: "Hub orgs" })).toHaveAttribute("href", "/providers/p3");
    expect(screen.queryByRole("menuitem", { name: /Log out/ })).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Account menu for admin" }));
    expect(await screen.findByRole("menuitem", { name: /Change password/ })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("menuitem", { name: /Log out/ }));

    expect(await screen.findByText("navigated away")).toBeInTheDocument();
    expect(useAuth.getState().token).toBeNull();
    // Signing out still reaches the audit log, with the token it just dropped.
    expect(post).toHaveBeenCalledWith("/api/logout", null, expect.objectContaining({ headers: expect.any(Object) }));
  });

  it("links admins to the audit log", async () => {
    mockApi();
    renderRoute(<AppShell />, { path: "/providers", url: "/providers" });
    expect(await screen.findByRole("link", { name: "Audit log" })).toHaveAttribute("href", "/audit");
  });
});
