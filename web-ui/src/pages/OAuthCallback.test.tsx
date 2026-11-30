import { screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { api } from "../api/client";
import { renderRoute } from "../test/utils";
import OAuthCallback from "./OAuthCallback";

describe("OAuthCallback", () => {
  it("posts code and state once, then leaves for the provider", async () => {
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: { id: "p9" } });
    renderRoute(<OAuthCallback />, { path: "/oauth/callback", url: "/oauth/callback?code=c1&state=s1" });
    await waitFor(() => expect(screen.getByText("navigated away")).toBeInTheDocument());
    expect(post).toHaveBeenCalledOnce();
    expect(post).toHaveBeenCalledWith("/api/oauth/callback", { code: "c1", state: "s1" });
  });

  it("shows the provider's denial without calling the server", async () => {
    const post = vi.spyOn(api, "post");
    renderRoute(<OAuthCallback />, { path: "/oauth/callback", url: "/oauth/callback?error=access_denied" });
    expect(await screen.findByRole("alert")).toHaveTextContent('Vultr returned "access_denied"');
    expect(post).not.toHaveBeenCalled();
  });
});
