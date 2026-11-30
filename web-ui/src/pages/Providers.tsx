import { ExternalLink, Pencil, Plus, PlugZap, Trash2 } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router-dom";
import { toast } from "sonner";
import { apiErrorMessage } from "../api/client";
import { useDeleteProvider, useProviders, useStartOAuth, useTestProvider } from "../api/queries";
import type { AuthMethod, Provider } from "../api/types";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { PageHeader } from "../components/PageHeader";
import { Empty, ErrorState } from "../components/States";
import { CardGridSkeleton } from "../components/ui/skeleton";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Card } from "../components/ui/card";
import { useIsAdmin } from "../store/auth";
import { ProviderDialog } from "./ProviderDialog";
import { redirectTo } from "../lib/redirect";
import { ActionItem, ActionSeparator, ActionsMenu } from "../components/ActionsMenu";

const AUTH_LABEL: Record<AuthMethod, string> = { api_key: "API key", oauth2: "OAuth2", anonymous: "Anonymous" };

function tokenExpiry(p: Provider): string | null {
  if (p.auth_method !== "oauth2" || !p.token_expires_at) return null;
  return new Date(p.token_expires_at * 1000).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
}

function ProviderCard({ provider }: { provider: Provider }) {
  const admin = useIsAdmin();
  const [editing, setEditing] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const test = useTestProvider();
  const start = useStartOAuth();
  const remove = useDeleteProvider();
  const expiry = tokenExpiry(provider);

  async function connect() {
    try {
      redirectTo(await start.mutateAsync(provider.id));
    } catch (err) {
      toast.error(apiErrorMessage(err, "Could not start the OAuth2 login"));
    }
  }

  return (
    <Card className="flex flex-col gap-4 p-5">
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <h2 className="truncate font-semibold">{provider.name}</h2>
          <p className="text-sm text-muted-foreground">{provider.kind_label}</p>
        </div>
        <div className="-mr-2 -mt-2 flex items-center gap-1">
          {provider.connected ? <Badge tone="ok">Connected</Badge> : <Badge tone="warning">Not connected</Badge>}
          <ActionsMenu label={`Actions for ${provider.name}`}>
            <ActionItem
              icon={<PlugZap />}
              adminOnly
              disabled={!provider.connected || test.isPending}
              reason="Connect the provider first"
              onSelect={() =>
                test.mutate(provider.id, {
                  onSuccess: () => toast.success(`${provider.kind_label} accepted the credentials`),
                  onError: (err) => toast.error(apiErrorMessage(err, "Connection test failed")),
                })
              }
            >
              Test connection
            </ActionItem>
            {provider.auth_method === "oauth2" ? (
              <ActionItem icon={<ExternalLink />} adminOnly disabled={start.isPending} onSelect={connect}>
                {provider.connected ? "Reconnect" : "Connect"}
              </ActionItem>
            ) : null}
            <ActionItem icon={<Pencil />} adminOnly onSelect={() => setEditing(true)}>
              Edit
            </ActionItem>
            <ActionSeparator />
            <ActionItem icon={<Trash2 />} adminOnly destructive onSelect={() => setDeleting(true)}>
              Remove
            </ActionItem>
          </ActionsMenu>
        </div>
      </div>
      <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm">
        <dt className="text-muted-foreground">Auth</dt>
        <dd>{provider.auth_label ?? AUTH_LABEL[provider.auth_method]}</dd>
        {provider.endpoint ? (
          <>
            <dt className="text-muted-foreground">Endpoint</dt>
            <dd className="truncate font-mono text-xs leading-5" title={provider.endpoint}>
              {provider.endpoint}
            </dd>
          </>
        ) : null}
        {provider.account ? (
          <>
            <dt className="text-muted-foreground">Account</dt>
            <dd className="truncate">{provider.account}</dd>
          </>
        ) : null}
        {provider.namespaces.length ? (
          <>
            <dt className="text-muted-foreground">Orgs</dt>
            <dd className="truncate">{provider.namespaces.join(", ")}</dd>
          </>
        ) : null}
        {provider.auth_method === "api_key" ? (
          <>
            <dt className="text-muted-foreground">Key</dt>
            <dd className="font-mono">••••{provider.secret_hint}</dd>
          </>
        ) : expiry ? (
          <>
            <dt className="text-muted-foreground">Token until</dt>
            <dd>{expiry}</dd>
          </>
        ) : null}
      </dl>
      <div className="mt-auto flex flex-wrap gap-2">
        {provider.connected ? (
          <Button asChild size="sm">
            <Link to={`/providers/${provider.id}`}>Open registries</Link>
          </Button>
        ) : provider.auth_method === "oauth2" && admin ? (
          <Button size="sm" onClick={connect} disabled={start.isPending}>
            <ExternalLink /> Connect
          </Button>
        ) : null}
      </div>
      {editing ? <ProviderDialog open onOpenChange={setEditing} provider={provider} /> : null}
      <ConfirmDialog
        open={deleting}
        onOpenChange={setDeleting}
        title={`Remove ${provider.name}?`}
        description={<p>This removes the stored credentials from Registry Manager. Nothing changes at {provider.kind_label}.</p>}
        confirmLabel="Remove provider"
        pending={remove.isPending}
        onConfirm={() =>
          remove.mutate(provider.id, {
            onSuccess: () => {
              setDeleting(false);
              toast.success("Provider removed");
            },
            onError: (err) => toast.error(apiErrorMessage(err, "Could not remove the provider")),
          })
        }
      />
    </Card>
  );
}

export default function Providers() {
  const admin = useIsAdmin();
  const providers = useProviders();
  const [adding, setAdding] = useState(false);

  return (
    <>
      <PageHeader
        title="Providers"
        description="Accounts at registry services. Each provider gives access to the registries in that account."
        actions={
          admin ? (
            <Button onClick={() => setAdding(true)}>
              <Plus /> Add provider
            </Button>
          ) : null
        }
      />
      {providers.isPending ? <CardGridSkeleton label="Loading providers" /> : null}
      {providers.isError ? <ErrorState error={providers.error} retry={() => providers.refetch()} /> : null}
      {providers.data?.length === 0 ? (
        <Empty title="No providers yet">
          {admin ? "Add a provider with an API key or OAuth2 to see its registries." : "Ask an administrator to add one."}
        </Empty>
      ) : null}
      <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
        {providers.data?.map((p) => <ProviderCard key={p.id} provider={p} />)}
      </div>
      {adding ? <ProviderDialog open onOpenChange={setAdding} /> : null}
    </>
  );
}
