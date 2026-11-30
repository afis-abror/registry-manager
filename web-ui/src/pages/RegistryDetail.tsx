import { useParams, useSearchParams } from "react-router-dom";
import { useProvider, useRegistry } from "../api/queries";
import { CopyButton } from "../components/CopyButton";
import { PageHeader } from "../components/PageHeader";
import { ErrorState } from "../components/States";
import { StorageBar } from "../components/StorageBar";
import { Badge } from "../components/ui/badge";
import { PageHeaderSkeleton, Skeleton, TableSkeleton } from "../components/ui/skeleton";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "../components/ui/tabs";
import { DockerLoginTab } from "./registry/DockerLoginTab";
import { RepositoriesTab } from "./registry/RepositoriesTab";
import { RetentionTab } from "./registry/RetentionTab";
import { RobotsTab } from "./registry/RobotsTab";

export default function RegistryDetail() {
  const { pid = "", rid = "" } = useParams();
  const [params, setParams] = useSearchParams();
  const provider = useProvider(pid);
  const registry = useRegistry(pid, rid);
  const caps = provider.data?.capabilities;
  const tab = params.get("tab") ?? "repositories";

  if (registry.isPending || provider.isPending)
    return (
      <div role="status" aria-label="Loading registry">
        <PageHeaderSkeleton />
        <div className="mb-4 flex gap-6 border-b border-border pb-3">
          {[28, 32, 24, 28].map((w, i) => (
            <Skeleton key={i} className="h-4" style={{ width: `${w * 4}px` }} />
          ))}
        </div>
        <TableSkeleton columns={4} />
      </div>
    );
  if (registry.isError) return <ErrorState error={registry.error} retry={() => registry.refetch()} providerId={pid} />;
  if (provider.isError) return <ErrorState error={provider.error} />;
  const r = registry.data;

  return (
    <>
      <PageHeader
        crumbs={[
          { label: "Providers", to: "/providers" },
          { label: provider.data.name, to: `/providers/${pid}` },
          { label: r.name },
        ]}
        title={r.name}
        description={
          <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
            <span className="flex items-center gap-1">
              <code className="font-mono text-xs text-foreground">{r.urn}</code>
              <CopyButton value={r.urn} label="Copy pull prefix" />
            </span>
            {r.region ? <span className="uppercase">{r.region}</span> : null}
            {r.public != null ? <Badge tone={r.public ? "warning" : "outline"}>{r.public ? "Public" : "Private"}</Badge> : null}
            {r.storage_used_bytes != null ? <StorageBar used={r.storage_used_bytes} allowed={r.storage_allowed_bytes} /> : null}
          </div>
        }
      />
      <Tabs value={tab} onValueChange={(t) => setParams(t === "repositories" ? {} : { tab: t }, { replace: true })}>
        <TabsList>
          <TabsTrigger value="repositories">Repositories</TabsTrigger>
          {caps?.robots ? <TabsTrigger value="robots">Robot accounts</TabsTrigger> : null}
          {caps?.retention ? <TabsTrigger value="retention">Retention</TabsTrigger> : null}
          {caps?.docker_credentials ? <TabsTrigger value="docker">Docker login</TabsTrigger> : null}
        </TabsList>
        <div className="pt-4">
          <TabsContent value="repositories">
            <RepositoriesTab pid={pid} rid={rid} urn={r.urn} />
          </TabsContent>
          <TabsContent value="robots">
            <RobotsTab pid={pid} rid={rid} />
          </TabsContent>
          <TabsContent value="retention">
            <RetentionTab pid={pid} rid={rid} />
          </TabsContent>
          <TabsContent value="docker">
            <DockerLoginTab pid={pid} rid={rid} />
          </TabsContent>
        </div>
      </Tabs>
    </>
  );
}
