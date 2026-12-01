import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { api } from "../api/client";
import type { AuditEntry } from "../api/types";
import { renderRoute } from "../test/utils";
import Audit from "./Audit";

const base: AuditEntry = {
  id: "e1",
  at: Date.UTC(2026, 11, 1, 9, 30),
  user_id: "u1",
  username: "dina",
  action: "repository.delete",
  outcome: "success",
  status: 204,
  method: "DELETE",
  path: "/api/providers/p1/registries/r1/repositories/team%2Fapp",
  provider_id: "p1",
  provider_name: "Vultr prod",
  registry_id: "r1",
  target: "team/app",
  detail: null,
  error: null,
  ip: "203.0.113.7",
  user_agent: "Mozilla/5.0",
};

const ENTRIES: AuditEntry[] = [
  base,
  { ...base, id: "e2", action: "login", outcome: "failure", status: 401, username: "ghost", user_id: null, target: null, provider_id: null, provider_name: null, registry_id: null, error: "invalid username or password", detail: { reason: "unknown user" } },
  { ...base, id: "e3", action: "retention.run", outcome: "denied", status: 403, target: null, detail: { dry_run: false }, error: "a real retention run deletes images and needs delete access" },
];

function mockApi(next: string | null = null) {
  return vi.spyOn(api, "get").mockImplementation(async (url: string) => {
    if (url === "/api/users") return { data: [{ id: "u1", username: "dina", role: "user", grants: 1, created_at: 0 }] };
    if (url === "/api/audit") return { data: { items: ENTRIES, next_cursor: next } };
    throw new Error(`unexpected GET ${url}`);
  });
}

const route = { path: "/audit", url: "/audit" };

describe("Audit", () => {
  it("lists who did what to which target, and how it ended", async () => {
    mockApi();
    renderRoute(<Audit />, route);
    const row = (await screen.findAllByText("Deleted repository"))[0].closest("tr");
    expect(row).not.toBeNull();
    const cells = within(row as HTMLElement);
    expect(cells.getByText("dina")).toBeInTheDocument();
    expect(cells.getAllByText("team/app").length).toBeGreaterThan(0);
    expect(cells.getByText("Vultr prod · r1")).toBeInTheDocument();
    expect(cells.getByText("Success")).toBeInTheDocument();
    expect(screen.getByText("Sign-in failed")).toBeInTheDocument();
    const run = screen.getByText("Ran retention (deletes)");
    expect(run).toHaveClass("text-danger");
    expect(within(run.closest("tr") as HTMLElement).getByText("Denied")).toBeInTheDocument();
  });

  it("opens a row to show the request, error and extra facts", async () => {
    mockApi();
    renderRoute(<Audit />, route);
    await userEvent.click(await screen.findByText("Sign-in failed"));
    expect(await screen.findByText("invalid username or password")).toBeInTheDocument();
    expect(screen.getByText("unknown user")).toBeInTheDocument();
    expect(screen.getByText("DELETE /api/providers/p1/registries/r1/repositories/team%2Fapp → 401")).toBeInTheDocument();
  });

  it("sends filters to the server and starts again from the first page", async () => {
    const get = mockApi("1700:e3");
    renderRoute(<Audit />, route);
    await userEvent.click(await screen.findByRole("button", { name: "Next" }));
    await waitFor(() => expect(get).toHaveBeenCalledWith("/api/audit", { params: { limit: 50, cursor: "1700:e3" } }));
    await userEvent.click(screen.getByRole("radio", { name: "Denied" }));
    await waitFor(() => expect(get).toHaveBeenLastCalledWith("/api/audit", { params: { outcome: "denied", limit: 50 } }));
    await userEvent.type(screen.getByPlaceholderText(/Search user/), "team/app");
    await waitFor(() =>
      expect(get).toHaveBeenLastCalledWith("/api/audit", { params: { outcome: "denied", q: "team/app", limit: 50 } }),
    );
  });
});
