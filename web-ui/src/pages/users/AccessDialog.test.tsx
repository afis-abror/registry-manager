import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { api } from "../../api/client";
import { renderRoute } from "../../test/utils";
import { AccessDialog } from "./AccessDialog";

const budi = { id: "u1", username: "budi", role: "user" as const, grants: 0, created_at: 0 };

describe("AccessDialog", () => {
  it("adds a provider-wide grant, and Delete turns on Read", async () => {
    vi.spyOn(api, "get").mockImplementation(async (url: string) => {
      if (url === "/api/users/u1/grants") return { data: [] };
      if (url === "/api/providers") return { data: [{ id: "p1", name: "Vultr", kind_label: "Vultr Container Registry" }] };
      if (url === "/api/providers/p1/registries") return { data: { items: [{ id: "r1", name: "ngsid" }], total: 1, next_cursor: null, prev_cursor: null } };
      throw new Error(`unexpected GET ${url}`);
    });
    const put = vi.spyOn(api, "put").mockImplementation(async (_url: string, body: unknown) => ({ data: body }));
    renderRoute(<AccessDialog user={budi} onOpenChange={() => {}} />);

    expect(await screen.findByText(/No access yet/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Add access" }));
    await userEvent.click(screen.getByRole("button", { name: "Read" }));
    expect(screen.getByRole("button", { name: "Read" })).toHaveAttribute("aria-pressed", "false");
    await userEvent.click(screen.getByRole("button", { name: "Delete" }));
    expect(screen.getByRole("button", { name: "Read" })).toHaveAttribute("aria-pressed", "true");
    await userEvent.click(screen.getByRole("button", { name: "Save access" }));

    await waitFor(() =>
      expect(put).toHaveBeenCalledWith("/api/users/u1/grants", [
        { provider_id: "p1", registry_id: null, read: true, write: false, delete: true },
      ]),
    );
  });
});
