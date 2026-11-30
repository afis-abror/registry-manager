import { Plus, Trash2 } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { apiErrorMessage } from "../../api/client";
import { useProviders, useRegistries, useSetGrants, useUserGrants } from "../../api/queries";
import type { Access, Grant, Provider, UserView } from "../../api/types";
import { ErrorState } from "../../components/States";
import { Button } from "../../components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "../../components/ui/dialog";
import { SearchSelect } from "../../components/ui/search-select";
import { ListRowsSkeleton } from "../../components/ui/skeleton";
import { cn } from "../../lib/utils";

const ALL = "*";
const RIGHTS: Access[] = ["read", "write", "delete"];
const RIGHT_LABEL: Record<Access, string> = { read: "Read", write: "Write", delete: "Delete" };

interface Row extends Grant {
  key: number;
}

/** Turning on write or delete turns on read; turning off read clears them. */
function toggle(row: Row, right: Access): Row {
  const on = !row[right];
  if (right === "read") return on ? { ...row, read: true } : { ...row, read: false, write: false, delete: false };
  return { ...row, [right]: on, read: on ? true : row.read };
}

function RegistryPicker({ row, onChange }: { row: Row; onChange: (registry: string | null) => void }) {
  const registries = useRegistries(row.provider_id, null, Boolean(row.provider_id));
  const options = [
    { value: ALL, label: "All registries" },
    ...(registries.data?.items ?? []).map((r) => ({ value: r.id, label: r.name })),
  ];
  // A stored grant may name a registry the list does not show (deleted, or past page one).
  if (row.registry_id && !options.some((o) => o.value === row.registry_id)) {
    options.push({ value: row.registry_id, label: row.registry_id });
  }
  return (
    <SearchSelect
      aria-label="Registry"
      value={row.registry_id ?? ALL}
      onValueChange={(v) => onChange(v === ALL ? null : v)}
      disabled={!row.provider_id}
      searchPlaceholder="Search registries..."
      options={options}
    />
  );
}

function RowEditor({
  row,
  providers,
  onChange,
  onRemove,
}: {
  row: Row;
  providers: Provider[];
  onChange: (row: Row) => void;
  onRemove: () => void;
}) {
  return (
    <li className="grid gap-2 border-b border-border py-3 last:border-b-0 sm:grid-cols-[1fr_1fr_auto_auto] sm:items-center">
      <SearchSelect
        aria-label="Provider"
        value={row.provider_id}
        onValueChange={(v) => onChange({ ...row, provider_id: v, registry_id: null })}
        placeholder="Select a provider"
        searchPlaceholder="Search providers..."
        options={providers.map((p) => ({ value: p.id, label: p.name, keywords: p.kind_label }))}
      />
      <RegistryPicker row={row} onChange={(registry_id) => onChange({ ...row, registry_id })} />
      <div className="flex gap-1" role="group" aria-label="Rights">
        {RIGHTS.map((r) => (
          <button
            key={r}
            type="button"
            aria-pressed={row[r]}
            onClick={() => onChange(toggle(row, r))}
            className={cn(
              "min-h-11 rounded-md border px-3 text-sm font-medium transition-colors sm:min-h-9",
              row[r]
                ? r === "delete"
                  ? "border-danger/50 bg-danger/10 text-danger"
                  : "border-primary/50 bg-primary/10 text-foreground"
                : "border-border text-muted-foreground hover:text-foreground",
            )}
          >
            {RIGHT_LABEL[r]}
          </button>
        ))}
      </div>
      <Button variant="ghost" size="icon" aria-label="Remove this access" onClick={onRemove}>
        <Trash2 />
      </Button>
    </li>
  );
}

function Editor({ user, initial, onDone }: { user: UserView; initial: Grant[]; onDone: () => void }) {
  const providers = useProviders();
  const save = useSetGrants(user.id);
  const [next, setNext] = useState(initial.length);
  const [rows, setRows] = useState<Row[]>(initial.map((g, i) => ({ ...g, key: i })));

  const add = () => {
    setRows((rs) => [...rs, { key: next, provider_id: providers.data?.[0]?.id ?? "", registry_id: null, read: true, write: false, delete: false }]);
    setNext((n) => n + 1);
  };

  async function submit() {
    const grants: Grant[] = rows
      .filter((r) => r.provider_id && r.read)
      .map(({ provider_id, registry_id, read, write, delete: del }) => ({ provider_id, registry_id, read, write, delete: del }));
    try {
      await save.mutateAsync(grants);
      toast.success(`Access for ${user.username} saved`);
      onDone();
    } catch (err) {
      toast.error(apiErrorMessage(err, "Could not save the access"));
    }
  }

  return (
    <>
      {rows.length === 0 ? (
        <p className="rounded-md border border-dashed border-border px-4 py-6 text-center text-sm text-muted-foreground">
          No access yet. {user.username} sees no providers until you add some.
        </p>
      ) : (
        <ul className="max-h-[50dvh] overflow-y-auto pr-1">
          {rows.map((row) => (
            <RowEditor
              key={row.key}
              row={row}
              providers={providers.data ?? []}
              onChange={(r) => setRows((rs) => rs.map((x) => (x.key === row.key ? r : x)))}
              onRemove={() => setRows((rs) => rs.filter((x) => x.key !== row.key))}
            />
          ))}
        </ul>
      )}
      <Button variant="outline" className="justify-self-start" onClick={add} disabled={!providers.data?.length}>
        <Plus /> Add access
      </Button>
      <DialogFooter>
        <Button variant="outline" onClick={onDone}>
          Cancel
        </Button>
        <Button onClick={submit} disabled={save.isPending}>
          {save.isPending ? "Saving…" : "Save access"}
        </Button>
      </DialogFooter>
    </>
  );
}

/** Edit which providers and registries a user may read, write, or delete. */
export function AccessDialog({ user, onOpenChange }: { user: UserView | null; onOpenChange: (open: boolean) => void }) {
  const grants = useUserGrants(user?.id ?? null);
  return (
    <Dialog open={user != null} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-3xl">
        <DialogHeader>
          <DialogTitle>Access for {user?.username}</DialogTitle>
          <DialogDescription>A provider row with All registries also covers registries created later. Write and Delete include Read.</DialogDescription>
        </DialogHeader>
        <div className="grid gap-3">
          {grants.isPending ? <ListRowsSkeleton rows={2} label="Loading access" /> : null}
          {grants.isError ? <ErrorState error={grants.error} retry={() => grants.refetch()} /> : null}
          {user && grants.data ? <Editor key={user.id} user={user} initial={grants.data} onDone={() => onOpenChange(false)} /> : null}
        </div>
      </DialogContent>
    </Dialog>
  );
}
