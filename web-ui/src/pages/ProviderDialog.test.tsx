import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { api } from "../api/client";
import { redirectTo } from "../lib/redirect";
import { renderRoute } from "../test/utils";
import { ProviderDialog } from "./ProviderDialog";

vi.mock("../lib/redirect", () => ({ redirectTo: vi.fn() }));

function oauthConfig(enabled: boolean, redirect_uri: string | null = "http://10.8.0.3:8080/oauth/callback") {
  vi.spyOn(api, "get").mockImplementation(async (url: string) => {
    if (url === "/api/provider-kinds")
      return {
        data: [
          {
            kind: "vultr",
            label: "Vultr Container Registry",
            short_name: "Vultr",
            secret_label: "API key",
            account_label: null,
            takes_namespaces: false,
            auth_methods: [
              { method: "api_key", available: true },
              { method: "oauth2", available: enabled },
            ],
          },
          {
            kind: "docker_hub",
            label: "Docker Hub",
            short_name: "Docker Hub",
            secret_label: "Personal access token",
            account_label: "Docker ID",
            takes_namespaces: true,
            auth_methods: [{ method: "api_key", available: true }],
          },
          {
            kind: "zot",
            label: "zot",
            short_name: "zot",
            secret_label: "Password or token",
            account_label: "Username",
            takes_namespaces: false,
            takes_endpoint: true,
            auth_methods: [
              { method: "api_key", label: "Username + password", available: true },
              { method: "anonymous", label: "Anonymous", available: true },
            ],
          },
        ],
      };
    if (url === "/api/oauth/config")
      return { data: { enabled, redirect_uri, redirect_uris: ["https://a.example/oauth/callback", "https://b.example/oauth/callback"] } };
    if (url === "/api/providers") return { data: [] };
    throw new Error(`unexpected GET ${url}`);
  });
}

describe("ProviderDialog", () => {
  it("adds an OAuth2 provider with only a name and goes straight to Vultr", async () => {
    oauthConfig(true);
    const post = vi.spyOn(api, "post").mockImplementation(async (url: string) => {
      if (url === "/api/providers") return { data: { id: "p1", auth_method: "oauth2", connected: false } };
      if (url === "/api/providers/p1/oauth/start") return { data: { authorize_url: "https://vultr.example/authorize" } };
      throw new Error(`unexpected POST ${url}`);
    });
    renderRoute(<ProviderDialog open onOpenChange={() => {}} />);

    await userEvent.click(await screen.findByRole("radio", { name: "OAuth2" }));
    expect(screen.queryByLabelText(/Client/)).not.toBeInTheDocument();
    expect(await screen.findByText("http://10.8.0.3:8080/oauth/callback")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Continue to Vultr" }));

    await waitFor(() => expect(redirectTo).toHaveBeenCalledWith("https://vultr.example/authorize"));
    expect(post).toHaveBeenCalledWith("/api/providers", { name: "Vultr", kind: "vultr", auth_method: "oauth2" });
  });

  it("blocks OAuth2 on a domain that is not a listed callback", async () => {
    oauthConfig(true, null);
    renderRoute(<ProviderDialog open onOpenChange={() => {}} />);
    await userEvent.click(await screen.findByRole("radio", { name: "OAuth2" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("open this app from a.example or b.example");
    expect(screen.getByRole("button", { name: "Continue to Vultr" })).toBeDisabled();
  });

  it("adds an anonymous zot registry with only its endpoint", async () => {
    oauthConfig(true);
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: { id: "p9", auth_method: "anonymous", connected: true } });
    renderRoute(<ProviderDialog open onOpenChange={() => {}} />);
    await userEvent.click(await screen.findByRole("combobox", { name: /Provider/ }));
    await userEvent.click(await screen.findByRole("option", { name: "zot" }));
    expect(screen.getByLabelText("Username")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Anonymous" }));
    expect(screen.queryByLabelText("Username")).not.toBeInTheDocument();
    expect(screen.queryByLabelText("Password or token")).not.toBeInTheDocument();
    await userEvent.type(screen.getByLabelText("Endpoint"), "http://zot.local:5000");
    await userEvent.click(screen.getByRole("button", { name: "Add provider" }));
    await waitFor(() =>
      expect(post).toHaveBeenCalledWith("/api/providers", {
        name: "zot",
        kind: "zot",
        auth_method: "anonymous",
        account: "",
        endpoint: "http://zot.local:5000",
      }),
    );
  });

  it("disables OAuth2 when the server has no client", async () => {
    oauthConfig(false);
    renderRoute(<ProviderDialog open onOpenChange={() => {}} />);
    const oauth = await screen.findByRole("radio", { name: "OAuth2" });
    await waitFor(() => expect(oauth).toBeDisabled());
    expect(oauth).toHaveAttribute("title", "Not configured on this server");
    expect(screen.getByRole("radio", { name: "API key" })).toHaveAttribute("aria-checked", "true");
  });

  it("names a new provider after the chosen kind until the user types one", async () => {
    oauthConfig(true);
    renderRoute(<ProviderDialog open onOpenChange={() => {}} />);
    const kind = await screen.findByRole("combobox", { name: /Provider/ });
    await waitFor(() => expect(kind).toHaveTextContent("Vultr Container Registry"));
    await waitFor(() => expect(screen.getByLabelText("Name")).toHaveValue("Vultr"));
  });

  it("adds Docker Hub with a Docker ID, a token, and organizations", async () => {
    oauthConfig(false);
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: { id: "p2", auth_method: "api_key", connected: true } });
    renderRoute(<ProviderDialog open onOpenChange={() => {}} />);

    const kind = await screen.findByRole("combobox", { name: /Provider/ });
    await waitFor(() => expect(kind).toHaveTextContent("Vultr Container Registry"));
    await userEvent.click(kind);
    await userEvent.click(await screen.findByRole("option", { name: /Docker Hub/ }));

    expect(screen.queryByRole("radiogroup", { name: "Authentication" })).not.toBeInTheDocument();
    expect(screen.getByLabelText("Name")).toHaveValue("Docker Hub");
    await userEvent.type(screen.getByLabelText("Docker ID"), "me");
    await userEvent.type(screen.getByLabelText("Personal access token"), "dckr_pat_x");
    await userEvent.type(screen.getByLabelText("Organizations"), "my-org, other");
    await userEvent.click(screen.getByRole("button", { name: "Add provider" }));

    await waitFor(() =>
      expect(post).toHaveBeenCalledWith("/api/providers", {
        name: "Docker Hub",
        kind: "docker_hub",
        auth_method: "api_key",
        api_key: "dckr_pat_x",
        account: "me",
        namespaces: ["my-org", "other"],
      }),
    );
  });
});
