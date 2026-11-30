import { Archive, Copy, FolderOpen, Trash2 } from "lucide-react";
import { useState } from "react";
import { Link, useNavigate } from "react-router-dom";
import { toast } from "sonner";
import { apiErrorMessage, seg } from "../../api/client";
import { useDeleteRepository, useProvider, useRepositories } from "../../api/queries";
import type { Repository } from "../../api/types";
import { ActionItem, ActionSeparator, ActionsMenu } from "../../components/ActionsMenu";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { useCan } from "../../hooks/useCan";
import { copyToClipboard } from "../../lib/actions";
import { Pager } from "../../components/Pager";
import { useCursor } from "../../hooks/useCursor";
import { Empty, ErrorState } from "../../components/States";
import { TableSkeleton } from "../../components/ui/skeleton";
import { Card } from "../../components/ui/card";
import { Table, Td, Th, Tr } from "../../components/ui/table";
import { formatTime, imageRef } from "../../lib/format";

export function RepositoriesTab({ pid, rid, urn }: { pid: string; rid: string; urn: string }) {
  const navigate = useNavigate();
  const provider = useProvider(pid);
  const can = useCan(pid, rid);
  const canDelete = provider.data?.capabilities.delete_repositories ?? false;
  const pager = useCursor();
  const repos = useRepositories(pid, rid, pager.cursor);
  const remove = useDeleteRepository(pid, rid);
  const [target, setTarget] = useState<Repository | null>(null);

  const items = repos.data?.items ?? [];
  // A plain OCI registry reports none of these; drop columns nothing fills.
  const cols = {
    artifacts: items.some((r) => r.artifact_count != null),
    pulls: items.some((r) => r.pull_count != null),
    updated: items.some((r) => r.updated_at != null),
  };

  if (repos.isPending) return <TableSkeleton columns={4} label="Loading repositories" />;
  if (repos.isError) return <ErrorState error={repos.error} retry={() => repos.refetch()} providerId={pid} />;
  if (repos.data.items.length === 0)
    return (
      <Empty title="No images pushed yet">
        <code className="font-mono text-xs">docker push {urn || "<registry>"}/app:latest</code>
      </Empty>
    );

  return (
    <>
      <Card>
        <Table>
          <thead>
            <tr>
              <Th>Image</Th>
              {cols.artifacts ? <Th className="text-right">Artifacts</Th> : null}
              {cols.pulls ? <Th className="hidden text-right sm:table-cell">Pulls</Th> : null}
              {cols.updated ? <Th className="hidden md:table-cell">Updated</Th> : null}
              <Th className="w-0">
                <span className="sr-only">Actions</span>
              </Th>
            </tr>
          </thead>
          <tbody>
            {repos.data.items.map((r) => (
              <Tr key={r.id}>
                <Td>
                  <span className="inline-flex items-center gap-2">
                    <Link to={`/providers/${pid}/registries/${rid}/repositories/${seg(r.id)}`} className="font-medium text-primary hover:underline">
                      {r.name}
                    </Link>
                    {r.archived ? (
                      <Archive className="size-4 shrink-0 text-muted-foreground" aria-label="Archived" role="img">
                        <title>Archived: pull only, no new pushes</title>
                      </Archive>
                    ) : null}
                  </span>
                </Td>
                {cols.artifacts ? <Td className="text-right tnum">{r.artifact_count ?? "n/a"}</Td> : null}
                {cols.pulls ? <Td className="hidden text-right tnum sm:table-cell">{r.pull_count ?? "n/a"}</Td> : null}
                {cols.updated ? (
                  <Td className="hidden whitespace-nowrap text-muted-foreground md:table-cell">{formatTime(r.updated_at)}</Td>
                ) : null}
                <Td className="py-1">
                  <ActionsMenu label={`Actions for ${r.name}`}>
                    <ActionItem icon={<FolderOpen />} onSelect={() => navigate(`/providers/${pid}/registries/${rid}/repositories/${seg(r.id)}`)}>
                      Open
                    </ActionItem>
                    <ActionItem icon={<Copy />} disabled={!urn} onSelect={() => copyToClipboard(imageRef(urn, r.name), "Image name")}>
                      Copy image name
                    </ActionItem>
                    <ActionSeparator />
                    <ActionItem
                      icon={<Trash2 />}
                      allowed={can.delete}
                      destructive
                      disabled={!canDelete}
                      reason={`${provider.data?.kind_label ?? "This provider"} cannot delete whole repositories through its API; delete their images instead`}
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
      <Pager
        page={pager.page}
        total={repos.data.total}
        hasNext={Boolean(repos.data.next_cursor)}
        onPrev={pager.prev}
        onNext={() => repos.data.next_cursor && pager.next(repos.data.next_cursor)}
      />
      <ConfirmDialog
        open={target != null}
        onOpenChange={(open) => !open && setTarget(null)}
        title={`Delete ${target?.name ?? ""}?`}
        description={<p>Every artifact and tag in this repository is deleted at {provider.data?.kind_label ?? "the provider"}.</p>}
        typeToConfirm={target?.name}
        confirmLabel="Delete repository"
        pending={remove.isPending}
        onConfirm={() =>
          target &&
          remove.mutate(target.id, {
            onSuccess: () => {
              toast.success(`${target.name} deleted`);
              setTarget(null);
            },
            onError: (err) => toast.error(apiErrorMessage(err, "Could not delete the repository")),
          })
        }
      />
    </>
  );
}
