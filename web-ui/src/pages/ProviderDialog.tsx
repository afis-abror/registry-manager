import { useState, type FormEvent } from "react";
import { toast } from "sonner";
import { apiErrorMessage } from "../api/client";
import { useOAuthConfig, useProviderKinds, useSaveProvider, useStartOAuth } from "../api/queries";
import type { AuthMethod, Provider, ProviderInput, ProviderKind } from "../api/types";
import { Button } from "../components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "../components/ui/dialog";
import { Input } from "../components/ui/input";
import { Field } from "../components/ui/label";
import { SearchSelect } from "../components/ui/search-select";
import { Segmented } from "../components/ui/segmented";
import { redirectTo } from "../lib/redirect";

interface Props {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  provider?: Provider;
  onSaved?: (provider: Provider) => void;
}

const METHOD_LABEL: Record<AuthMethod, string> = { api_key: "API key", oauth2: "OAuth2", anonymous: "Anonymous" };

export function ProviderDialog({ open, onOpenChange, provider, onSaved }: Props) {
  const editing = Boolean(provider);
  const kinds = useProviderKinds(open);
  const [kind, setKind] = useState<ProviderKind>(provider?.kind ?? "vultr");
  const info = kinds.data?.find((k) => k.kind === kind);
  // Follows the chosen kind until the user types a name of their own.
  const [name, setName] = useState<string | null>(provider?.name ?? null);
  const shownName = name ?? info?.short_name ?? "";
  const [method, setMethod] = useState<AuthMethod>(provider?.auth_method ?? "api_key");
  const [apiKey, setApiKey] = useState("");
  const [account, setAccount] = useState(provider?.account ?? "");
  const [orgs, setOrgs] = useState(provider?.namespaces.join(", ") ?? "");
  const [endpoint, setEndpoint] = useState(provider?.endpoint ?? "");
  const save = useSaveProvider();
  const start = useStartOAuth();
  const oauth = useOAuthConfig(open && method === "oauth2");
  const switching = editing && method !== provider?.auth_method;
  const brand = info?.short_name ?? "the provider";

  const methods = (info?.auth_methods ?? [{ method: "api_key" as const, label: "API key", available: true }]).map((m) => {
    // An existing OAuth2 provider can still be edited if the server lost its client.
    const usable = m.available || (editing && provider?.auth_method === m.method);
    return { value: m.method, label: m.label || METHOD_LABEL[m.method], disabled: !usable, title: usable ? undefined : "Not configured on this server" };
  });
  const methodUsable = methods.some((m) => m.value === method && !m.disabled);

  async function submit(e: FormEvent) {
    e.preventDefault();
    const input: ProviderInput = { name: shownName, kind, auth_method: method };
    if (method === "api_key" && apiKey) input.api_key = apiKey;
    if (info?.account_label) input.account = method === "api_key" ? account : "";
    if (info?.takes_endpoint) input.endpoint = endpoint;
    if (info?.takes_namespaces) input.namespaces = orgs.split(/[\s,]+/).filter(Boolean);
    let saved: Provider;
    try {
      saved = await save.mutateAsync({ id: provider?.id, input });
    } catch (err) {
      toast.error(apiErrorMessage(err, "Could not save the provider"));
      return;
    }
    // A new OAuth2 provider has nothing to show until it logs in, so go
    // straight to the consent screen instead of making the user click Connect.
    if (saved.auth_method === "oauth2" && !saved.connected) {
      try {
        redirectTo(await start.mutateAsync(saved.id));
        return;
      } catch (err) {
        toast.error(apiErrorMessage(err, "Saved, but the login could not start; use Connect on the card"));
      }
    } else {
      toast.success(editing ? "Provider updated" : "Provider added");
    }
    onOpenChange(false);
    onSaved?.(saved);
  }

  const keyRequired = method === "api_key" && (!editing || switching);
  const busy = save.isPending || start.isPending;
  const goesToConsent = method === "oauth2" && (!editing || switching);
  // Vultr only sends the user back to a listed callback, so a login from an unlisted domain cannot finish.
  const unlistedDomain = method === "oauth2" && oauth.data != null && oauth.data.redirect_uri == null;

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{editing ? `Edit ${provider?.name}` : "Add provider"}</DialogTitle>
          <DialogDescription>Credentials are encrypted on the server and never sent back to the browser.</DialogDescription>
        </DialogHeader>
        <form onSubmit={submit} className="grid gap-4">
          <Field label="Provider" htmlFor="provider-kind">
            <SearchSelect
              id="provider-kind"
              value={kind}
              onValueChange={(v) => {
                setKind(v as ProviderKind);
                setMethod("api_key");
              }}
              disabled={editing || !kinds.data}
              placeholder="Select a provider"
              searchPlaceholder="Search providers..."
              options={(kinds.data ?? []).map((k) => ({ value: k.kind, label: k.label }))}
            />
          </Field>
          <Field label="Name" htmlFor="provider-name">
            <Input id="provider-name" value={shownName} onChange={(e) => setName(e.target.value)} required />
          </Field>
          {methods.length > 1 ? (
            <Field label="Authentication" htmlFor="provider-auth">
              <Segmented id="provider-auth" aria-label="Authentication" value={method} onValueChange={setMethod} options={methods} />
            </Field>
          ) : null}
          {info?.takes_endpoint ? (
            <Field label="Endpoint" htmlFor="provider-endpoint" hint="The registry's address, without /v2/. Checked before saving.">
              <Input
                id="provider-endpoint"
                inputMode="url"
                value={endpoint}
                onChange={(e) => setEndpoint(e.target.value)}
                placeholder="https://registry.example.com"
                autoComplete="off"
                required
              />
            </Field>
          ) : null}
          {info?.account_label && method === "api_key" ? (
            <Field label={info.account_label} htmlFor="provider-account">
              <Input id="provider-account" value={account} onChange={(e) => setAccount(e.target.value)} autoComplete="username" required />
            </Field>
          ) : null}
          {method === "api_key" ? (
            <Field
              label={info?.secret_label ?? "API key"}
              htmlFor="api-key"
              hint={editing && !switching ? `Stored key ends in ${provider?.secret_hint ?? "????"}. Leave empty to keep it.` : `Checked with ${brand} before saving.`}
            >
              <Input id="api-key" type="password" autoComplete="off" value={apiKey} onChange={(e) => setApiKey(e.target.value)} required={keyRequired} />
            </Field>
          ) : null}
          {info?.takes_namespaces ? (
            <Field label="Organizations" htmlFor="provider-orgs" hint={`Optional. Browsed besides ${account.trim() || "your own namespace"}; separate with commas.`}>
              <Input id="provider-orgs" value={orgs} onChange={(e) => setOrgs(e.target.value)} placeholder="my-org, other-org" autoComplete="off" />
            </Field>
          ) : null}
          {unlistedDomain ? (
            <p role="alert" className="rounded-md border border-warning/40 bg-warning/10 px-3 py-2 text-xs text-foreground">
              OAuth2 does not work on {window.location.host} yet. Add{" "}
              <code className="break-all font-mono">{window.location.origin}/oauth/callback</code> to{" "}
              <code className="font-mono">REGISTRY_VULTR__OAUTH_REDIRECT_URI</code> and to the Vultr application, or open this app from{" "}
              {oauth.data?.redirect_uris.map((u) => new URL(u).host).join(" or ") || "a listed domain"}.
            </p>
          ) : method === "oauth2" ? (
            <p className="text-xs text-muted-foreground">
              {goesToConsent ? `You approve access on ${brand}, which sends you back to ` : "Callback URL: "}
              <code className="break-all font-mono text-foreground">{oauth.data?.redirect_uri ?? "this server"}</code>.
            </p>
          ) : null}
          <DialogFooter>
            <Button variant="outline" onClick={() => onOpenChange(false)}>
              Cancel
            </Button>
            <Button type="submit" disabled={busy || !info || !methodUsable || (goesToConsent && unlistedDomain)}>
              {busy ? "Saving…" : goesToConsent ? `Continue to ${brand}` : editing ? "Save" : "Add provider"}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
