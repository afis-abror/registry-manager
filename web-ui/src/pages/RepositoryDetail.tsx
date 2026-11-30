import { Archive, Copy, Pencil, Search, Terminal, Trash2 } from "lucide-react";
import { useState } from "react";
import { useNavigate, useParams } from "react-router-dom";
import { toast } from "sonner";
import { apiErrorMessage } from "../api/client";
import {
  useArtifacts,
  useDeleteArtifact,
  useDeleteRepository,
  useProvider,
  useRegistry,
  useRepository,
  useUpdateDescription,
} from "../api/queries";
import type { Artifact, Tag } from "../api/types";
import { cn } from "../lib/utils";
import { ActionItem, ActionSeparator, ActionsMenu } from "../components/ActionsMenu";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { CopyButton } from "../components/CopyButton";
import { PageHeader } from "../components/PageHeader";
import { Pager } from "../components/Pager";
import { useCursor } from "../hooks/useCursor";
import { Empty, ErrorState } from "../components/States";
import { InlineSkeleton, TableSkeleton } from "../components/ui/skeleton";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Card } from "../components/ui/card";
import { Input, Textarea } from "../components/ui/input";
import { Table, Td, Th, Tr } from "../components/ui/table";
import { copyToClipboard } from "../lib/actions";
import { filterArtifacts } from "../lib/artifacts";
import { formatBytes, formatTime, imageRef, isDigest, platformLabel, pullRef, shortDigest } from "../lib/format";
import { useCan } from "../hooks/useCan";

/** Platforms shown before the rest fold into "+N". */
const PLATFORMS_SHOWN = 4;
/** Tags shown before the rest fold into "+N". */
const TAGS_SHOWN = 3;
/** Tags this short keep their full width; longer ones give up space first. */
const SHORT_TAG = 16;

/**
 * An artifact's tags on a single line. Long names end in "...", but the full
 * name stays in the DOM, so selecting and copying a tag gets all of it.
 */
function TagLine({ tags }: { tags: Tag[] }) {
  if (tags.length === 0) return <Badge tone="outline">untagged</Badge>;
  const shown = tags.slice(0, TAGS_SHOWN);
  const rest = tags.slice(TAGS_SHOWN);
  return (
    <div className="flex min-w-0 max-w-[13rem] flex-nowrap items-center gap-1 overflow-hidden sm:max-w-[18rem] lg:max-w-[13rem] 2xl:max-w-[22rem]">
      {shown.map((t) => (
        <Badge
          key={t.name}
          tone={t.immutable ? "warning" : "neutral"}
          className={cn("min-w-0", t.name.length <= SHORT_TAG && "shrink-0")}
          title={t.immutable ? `${t.name} (immutable)` : t.name}
        >
          <span className="truncate">{t.name}</span>
        </Badge>
      ))}
      {rest.length ? (
        <Badge tone="outline" className="shrink-0" title={rest.map((t) => t.name).join("\n")}>
          +{rest.length}
        </Badge>
      ) : null}
    </div>
  );
}

/**
 * The OS and CPU of each image in an artifact. Shown only when the provider
 * lists them: an image index alone says nothing, since buildx wraps even a
 * single-platform image in one to attach its provenance.
 */
function Platforms({ artifact }: { artifact: Artifact }) {
  const list = artifact.platforms ?? [];
  if (!list.length) return null;
  // Base images list up to ten platforms; the rest fold into "+N", which
  // names them on hover. The filter still matches every one.
  const shown = list.slice(0, PLATFORMS_SHOWN);
  const rest = list.slice(PLATFORMS_SHOWN);
  return (
    <div className="flex flex-wrap gap-1">
      {shown.map((p) => (
        <Badge key={platformLabel(p)} tone="outline" className="font-mono" title={p.size_bytes != null ? formatBytes(p.size_bytes) : undefined}>
          {platformLabel(p)}
        </Badge>
      ))}
      {rest.length ? (
        <Badge tone="outline" title={rest.map(platformLabel).join("\n")}>
          +{rest.length}
        </Badge>
      ) : null}
    </div>
  );
}

function Description({ pid, rid, image, value }: { pid: string; rid: string; image: string; value: string }) {
  const can = useCan(pid, rid);
  const update = useUpdateDescription(pid, rid, image);
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(value);

  if (!editing)
    return (
      <div className="flex items-start gap-2">
        <p className="text-sm text-muted-foreground">{value || "No description."}</p>
        {can.write ? (
          <Button
            variant="ghost"
            size="icon"
            className="-mt-2"
            aria-label="Edit description"
            onClick={() => {
              setDraft(value);
              setEditing(true);
            }}
          >
            <Pencil />
          </Button>
        ) : null}
      </div>
    );
  return (
    <form
      className="grid max-w-xl gap-2"
      onSubmit={(e) => {
        e.preventDefault();
        update.mutate(draft, {
          onSuccess: () => setEditing(false),
          onError: (err) => toast.error(apiErrorMessage(err, "Could not save the description")),
        });
      }}
    >
      <Textarea value={draft} onChange={(e) => setDraft(e.target.value)} aria-label="Description" />
      <div className="flex gap-2">
        <Button type="submit" size="sm" disabled={update.isPending}>
          Save
        </Button>
        <Button size="sm" variant="outline" onClick={() => setEditing(false)}>
          Cancel
        </Button>
      </div>
    </form>
  );
}

const crumbSkeleton = <InlineSkeleton className="h-3.5 w-16" />;

export default function RepositoryDetail() {
  // The route segment is the provider's repository id, not its name.
  const { pid = "", rid = "", image: id = "" } = useParams();
  const navigate = useNavigate();
  const provider = useProvider(pid);
  const can = useCan(pid, rid);
  const registry = useRegistry(pid, rid);
  const repo = useRepository(pid, rid, id);
  const pager = useCursor();
  const artifacts = useArtifacts(pid, rid, id, pager.cursor);
  const removeArtifact = useDeleteArtifact(pid, rid, id);
  const removeRepo = useDeleteRepository(pid, rid);
  const [query, setQuery] = useState("");
  const [target, setTarget] = useState<Artifact | null>(null);
  const [deletingRepo, setDeletingRepo] = useState(false);

  const name = repo.data?.name ?? "";
  const fullImage = repo.data && registry.data ? imageRef(registry.data.urn, repo.data.name) : "";
  const shown = artifacts.data ? filterArtifacts(artifacts.data.items, query) : [];
  // Providers that do not list platforms (Vultr) get no empty column.
  const showPlatforms = shown.some((a) => a.platforms?.length);
  const kindLabel = provider.data?.kind_label ?? "the provider";
  const canDelete = provider.data?.capabilities.delete_images ?? false;
  const noDelete = `${provider.data?.kind_label ?? "This provider"} cannot delete images through its API`;
  const canDeleteRepo = provider.data?.capabilities.delete_repositories ?? false;
  const noDeleteRepo = `${provider.data?.kind_label ?? "This provider"} cannot delete whole repositories through its API; delete their images instead`;

  return (
    <>
      <PageHeader
        crumbs={[
          { label: "Providers", to: "/providers" },
          { label: provider.data?.name ?? crumbSkeleton, to: `/providers/${pid}` },
          { label: registry.data?.name ?? crumbSkeleton, to: `/providers/${pid}/registries/${rid}` },
          { label: name || crumbSkeleton },
        ]}
        title={name || <InlineSkeleton className="h-7 w-64 max-w-full" />}
        description={
          fullImage ? (
            <span className="flex items-center gap-1">
              <code className="font-mono text-xs text-foreground">{fullImage}</code>
              <CopyButton value={fullImage} label="Copy image name" />
            </span>
          ) : repo.isPending ? (
            <InlineSkeleton className="h-4 w-80 max-w-full" />
          ) : null
        }
        actions={
          repo.data ? (
            <ActionsMenu label={`Actions for ${name}`}>
              <ActionItem icon={<Copy />} disabled={!fullImage} onSelect={() => copyToClipboard(fullImage, "Image name")}>
                Copy image name
              </ActionItem>
              <ActionSeparator />
              <ActionItem
                icon={<Trash2 />}
                allowed={can.delete}
                destructive
                disabled={!canDeleteRepo}
                reason={noDeleteRepo}
                onSelect={() => setDeletingRepo(true)}
              >
                Delete repository
              </ActionItem>
            </ActionsMenu>
          ) : null
        }
      />
      {repo.data ? (
        <div className="mb-6 grid gap-3">
          {provider.data?.capabilities.repository_description ? (
            <Description key={repo.data.description} pid={pid} rid={rid} image={id} value={repo.data.description} />
          ) : repo.data.description ? (
            <p className="text-sm text-muted-foreground">{repo.data.description}</p>
          ) : null}
          {repo.data.archived ? (
            <p className="flex items-center gap-2 text-sm text-muted-foreground">
              <Archive className="size-4 shrink-0" aria-hidden="true" />
              Archived on {provider.data?.kind_label ?? "the provider"}. Images can be pulled; nothing new can be pushed.
            </p>
          ) : null}
          <p className="text-sm text-muted-foreground tnum">
            {[
              repo.data.artifact_count != null
                ? `${repo.data.artifact_count} ${repo.data.artifact_count === 1 ? "artifact" : "artifacts"}`
                : null,
              repo.data.pull_count != null ? `${repo.data.pull_count} pulls` : null,
              repo.data.updated_at ? `updated ${formatTime(repo.data.updated_at)}` : null,
            ]
              .filter(Boolean)
              .join(" · ")}
          </p>
        </div>
      ) : null}

      <div className="mb-3 flex items-center gap-2">
        <div className="relative w-full max-w-xs">
          <Search className="pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" />
          <Input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Filter by tag, digest, or platform" className="pl-9" aria-label="Filter artifacts" />
        </div>
      </div>

      {artifacts.isPending ? <TableSkeleton rows={4} columns={5} label="Loading artifacts" /> : null}
      {artifacts.isError ? <ErrorState error={artifacts.error} retry={() => artifacts.refetch()} providerId={pid} /> : null}
      {artifacts.data && artifacts.data.items.length === 0 ? <Empty title="No artifacts in this repository" /> : null}
      {artifacts.data && artifacts.data.items.length > 0 && shown.length === 0 ? <Empty title={`Nothing on this page matches “${query}”`} /> : null}
      {shown.length ? (
        <Card>
          <Table>
            <thead>
              <tr>
                <Th>Tags</Th>
                {showPlatforms ? <Th className="hidden md:table-cell">Platforms</Th> : null}
                <Th className="hidden sm:table-cell">Digest</Th>
                <Th className="text-right">Size</Th>
                <Th className="hidden xl:table-cell">Pushed</Th>
                <Th className="hidden xl:table-cell">Last pull</Th>
                <Th className="w-0">
                  <span className="sr-only">Actions</span>
                </Th>
              </tr>
            </thead>
            <tbody>
              {shown.map((a) => (
                <Tr key={a.digest}>
                  <Td>
                    <TagLine tags={a.tags} />
                    <code className="mt-1 block font-mono text-xs text-muted-foreground sm:hidden">{shortDigest(a.digest)}</code>
                    {a.platforms?.length ? (
                      <div className="mt-1.5 md:hidden">
                        <Platforms artifact={a} />
                      </div>
                    ) : null}
                  </Td>
                  {showPlatforms ? (
                    <Td className="hidden md:table-cell">
                      <Platforms artifact={a} />
                    </Td>
                  ) : null}
                  <Td className="hidden sm:table-cell">
                    <code className="font-mono text-xs" title={a.digest}>
                      {shortDigest(a.digest)}
                    </code>
                  </Td>
                  <Td className="whitespace-nowrap text-right tnum">{formatBytes(a.size_bytes)}</Td>
                  <Td className="hidden whitespace-nowrap text-muted-foreground xl:table-cell">{formatTime(a.pushed_at)}</Td>
                  <Td className="hidden whitespace-nowrap text-muted-foreground xl:table-cell">{a.pulled_at ? formatTime(a.pulled_at) : "Never"}</Td>
                  <Td className="py-1">
                    <ActionsMenu label={`Actions for ${shortDigest(a.digest)}`}>
                      {a.tags.map((t) => (
                        <ActionItem
                          key={t.name}
                          icon={<Terminal />}
                          disabled={!fullImage}
                          onSelect={() => copyToClipboard(`docker pull ${pullRef(fullImage, t.name)}`, "Pull command")}
                        >
                          <span className="flex min-w-0 items-center gap-1">
                            Copy pull <code className="max-w-[12rem] truncate font-mono text-xs">:{t.name}</code>
                          </span>
                        </ActionItem>
                      ))}
                      <ActionItem
                        icon={<Terminal />}
                        disabled={!fullImage || !isDigest(a.digest)}
                        onSelect={() => copyToClipboard(`docker pull ${pullRef(fullImage, a.digest)}`, "Pull command")}
                      >
                        Copy pull by digest
                      </ActionItem>
                      <ActionItem icon={<Copy />} disabled={!isDigest(a.digest)} onSelect={() => copyToClipboard(a.digest, "Digest")}>
                        Copy digest
                      </ActionItem>
                      <ActionSeparator />
                      <ActionItem
                        icon={<Trash2 />}
                        allowed={can.delete}
                        destructive
                        disabled={!canDelete}
                        reason={noDelete}
                        onSelect={() => setTarget(a)}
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
      {artifacts.data ? (
        <Pager
          page={pager.page}
          total={artifacts.data.total}
          hasNext={Boolean(artifacts.data.next_cursor)}
          onPrev={pager.prev}
          onNext={() => artifacts.data?.next_cursor && pager.next(artifacts.data.next_cursor)}
        />
      ) : null}

      <ConfirmDialog
        open={target != null}
        onOpenChange={(open) => !open && setTarget(null)}
        title="Delete this artifact?"
        description={
          <>
            <p>
              <code className="font-mono">{target ? shortDigest(target.digest) : ""}</code> is deleted at {kindLabel}.
            </p>
            {target && target.tags.length > 0 ? (
              <p>
                {target.tags.length === 1 ? "Its tag goes with it: " : `All ${target.tags.length} tags on it go with it: `}
                <span className="font-medium text-foreground">{target.tags.map((t) => t.name).join(", ")}</span>.
              </p>
            ) : (
              <p>It has no tags.</p>
            )}
            {target?.tags.some((t) => t.immutable) ? <p className="text-warning">Some tags are immutable; Vultr may refuse the delete.</p> : null}
          </>
        }
        confirmLabel="Delete artifact"
        pending={removeArtifact.isPending}
        onConfirm={() =>
          target &&
          removeArtifact.mutate(target.digest, {
            onSuccess: () => {
              toast.success("Artifact deleted");
              setTarget(null);
            },
            onError: (err) => toast.error(apiErrorMessage(err, "Could not delete the artifact")),
          })
        }
      />
      <ConfirmDialog
        open={deletingRepo}
        onOpenChange={setDeletingRepo}
        title={`Delete ${name}?`}
        description={<p>Every artifact and tag in this repository is deleted at {kindLabel}.</p>}
        typeToConfirm={name}
        confirmLabel="Delete repository"
        pending={removeRepo.isPending}
        onConfirm={() =>
          removeRepo.mutate(id, {
            onSuccess: () => {
              toast.success(`${name} deleted`);
              navigate(`/providers/${pid}/registries/${rid}`);
            },
            onError: (err) => toast.error(apiErrorMessage(err, "Could not delete the repository")),
          })
        }
      />
    </>
  );
}
