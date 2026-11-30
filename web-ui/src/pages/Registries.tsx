import { Copy, FolderOpen, Globe, Lock, Plus, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";
import { toast } from "sonner";
import { apiErrorMessage } from "../api/client";
import { useDeleteRegistry, useMe, useProvider, useRegistries } from "../api/queries";
import type { Registry } from "../api/types";
import { ActionItem, ActionSeparator, ActionsMenu } from "../components/ActionsMenu";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { copyToClipboard } from "../lib/actions";
import { CopyButton } from "../components/CopyButton";
import { PageHeader } from "../components/PageHeader";
import { Pager } from "../components/Pager";
import { useCursor } from "../hooks/useCursor";
import { Empty, ErrorState } from "../components/States";
import { StorageBar } from "../components/StorageBar";
import { Button } from "../components/ui/button";
import { Card } from "../components/ui/card";
import { PageHeaderSkeleton, TableSkeleton } from "../components/ui/skeleton";
import { Table, Td, Th, Tr } from "../components/ui/table";
import { allows } from "../lib/permissions";
import { CreateRegistryDialog } from "./CreateRegistryDialog";

export default function Registries() {
  const { pid = "" } = useParams();
  const me = useMe().data;
  const navigate = useNavigate();
  const provider = useProvider(pid);
  const pager = useCursor();
  const registries = useRegistries(pid, pager.cursor, provider.data?.connected ?? false);
  const remove = useDeleteRegistry(pid);
  const [creating, setCreating] = useState(false);
  const [target, setTarget] = useState<Registry | null>(null);
  const canManage = allows(me, pid, null, "write") && provider.data?.capabilities.manage_registries;
  const items = registries.data?.items ?? [];
  // Docker Hub namespaces have no region, plan, or quota; drop columns nothing fills.
  const hasRegion = items.some((r) => r.region != null);
  const hasStorage = items.some((r) => r.storage_used_bytes != null || r.storage_allowed_bytes != null);
  const hasPrice = items.some((r) => r.monthly_price != null);
  // A provider whose registries cannot be managed and that has just one (a
  // Docker Hub account without organizations) opens straight on it.
  const only =
    pager.page === 1 && provider.data?.capabilities.manage_registries === false && items.length === 1 && !registries.data?.next_cursor
      ? items[0]
      : null;
  useEffect(() => {
    if (only) navigate(`/providers/${pid}/registries/${only.id}`, { replace: true });
  }, [only, pid, navigate]);

  // While redirecting, keep the skeleton up instead of flashing a one-row table.
  if (provider.isPending || only)
    return (
      <div role="status" aria-label="Loading registries">
        <PageHeaderSkeleton actions={1} />
        <TableSkeleton rows={3} columns={5} />
      </div>
    );
  if (provider.isError) return <ErrorState error={provider.error} />;
  const p = provider.data;

  return (
    <>
      <PageHeader
        crumbs={[{ label: "Providers", to: "/providers" }, { label: p.name }]}
        title="Registries"
        description={`${p.name} · ${p.auth_method === "api_key" ? "API key" : "OAuth2"}`}
        actions={
          canManage && p.connected ? (
            <Button onClick={() => setCreating(true)}>
              <Plus /> Create registry
            </Button>
          ) : null
        }
      />
      {!p.connected ? (
        <Empty title="This provider is not connected">
          <Link to="/providers" className="text-primary hover:underline">
            Finish the OAuth2 login on the Providers page.
          </Link>
        </Empty>
      ) : null}
      {registries.isPending && p.connected ? <TableSkeleton rows={3} columns={5} label="Loading registries" /> : null}
      {registries.isError ? <ErrorState error={registries.error} retry={() => registries.refetch()} providerId={pid} /> : null}
      {registries.data?.items.length === 0 ? (
        <Empty title="No registries in this account">{canManage ? "Create one to start pushing images." : null}</Empty>
      ) : null}
      {registries.data?.items.length ? (
        <Card>
          <Table>
            <thead>
              <tr>
                <Th>Name</Th>
                <Th className="hidden md:table-cell">Pull prefix</Th>
                {hasRegion ? <Th className="hidden sm:table-cell">Region</Th> : null}
                {hasStorage ? <Th>Storage</Th> : null}
                {hasPrice ? <Th className="hidden text-right lg:table-cell">Price</Th> : null}
                <Th className="w-0">
                  <span className="sr-only">Actions</span>
                </Th>
              </tr>
            </thead>
            <tbody>
              {registries.data.items.map((r) => (
                <Tr key={r.id}>
                  <Td>
                    <span className="inline-flex items-center gap-1.5">
                      {/* Public is the case worth noticing, so it gets the warning color. */}
                      {r.public == null ? null : r.public ? (
                        <Globe className="size-4 shrink-0 text-warning" aria-label="Public" role="img">
                          <title>Public: anyone can pull</title>
                        </Globe>
                      ) : (
                        <Lock className="size-4 shrink-0 text-muted-foreground" aria-label="Private" role="img">
                          <title>Private</title>
                        </Lock>
                      )}
                      <Link to={`/providers/${pid}/registries/${r.id}`} className="font-medium text-primary hover:underline">
                        {r.name}
                      </Link>
                    </span>
                  </Td>
                  <Td className="hidden md:table-cell">
                    <div className="flex items-center gap-1">
                      <code className="font-mono text-xs">{r.urn}</code>
                      {r.urn ? <CopyButton value={r.urn} label="Copy pull prefix" /> : null}
                    </div>
                  </Td>
                  {hasRegion ? <Td className="hidden uppercase sm:table-cell">{r.region ?? "n/a"}</Td> : null}
                  {hasStorage ? (
                    <Td>
                      <StorageBar used={r.storage_used_bytes} allowed={r.storage_allowed_bytes} />
                    </Td>
                  ) : null}
                  {hasPrice ? (
                    <Td className="hidden text-right tnum lg:table-cell">{r.monthly_price != null ? `$${r.monthly_price.toFixed(2)}/mo` : "n/a"}</Td>
                  ) : null}
                  <Td className="py-1">
                    <ActionsMenu label={`Actions for ${r.name}`}>
                      <ActionItem icon={<FolderOpen />} onSelect={() => navigate(`/providers/${pid}/registries/${r.id}`)}>
                        Open
                      </ActionItem>
                      <ActionItem icon={<Copy />} disabled={!r.urn} onSelect={() => copyToClipboard(r.urn, "Pull prefix")}>
                        Copy pull prefix
                      </ActionItem>
                      <ActionSeparator />
                      <ActionItem
                        icon={<Trash2 />}
                        allowed={allows(me, pid, r.id, "delete")}
                        destructive
                        disabled={!p.capabilities.manage_registries}
                        reason="This provider does not support deleting registries"
                        onSelect={() => setTarget(r)}
                      >
                        Delete
                      </ActionItem>
                    </ActionsMenu>
                  </Td>
                </Tr>
              ))}
            </tbody>
          </Table>
        </Card>
      ) : null}
      {registries.data ? (
        <Pager
          page={pager.page}
          total={registries.data.total}
          hasNext={Boolean(registries.data.next_cursor)}
          onPrev={pager.prev}
          onNext={() => registries.data?.next_cursor && pager.next(registries.data.next_cursor)}
        />
      ) : null}
      {creating ? <CreateRegistryDialog pid={pid} open onOpenChange={setCreating} /> : null}
      <ConfirmDialog
        open={target != null}
        onOpenChange={(open) => !open && setTarget(null)}
        title={`Delete registry ${target?.name ?? ""}?`}
        description={
          <>
            <p>Every repository and image in it is deleted at {p.kind_label}. This cannot be undone.</p>
            <p>Billing for the registry stops.</p>
          </>
        }
        typeToConfirm={target?.name}
        confirmLabel="Delete registry"
        pending={remove.isPending}
        onConfirm={() =>
          target &&
          remove.mutate(target.id, {
            onSuccess: () => {
              toast.success(`Registry ${target.name} deleted`);
              setTarget(null);
            },
            onError: (err) => toast.error(apiErrorMessage(err, "Could not delete the registry")),
          })
        }
      />
    </>
  );
}
