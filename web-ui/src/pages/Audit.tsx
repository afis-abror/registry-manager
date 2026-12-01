import { ChevronRight, Search } from "lucide-react";
import { Fragment, useEffect, useRef, useState } from "react";
import { useAudit, useUsers } from "../api/queries";
import type { AuditEntry, AuditFilter, AuditOutcome } from "../api/types";
import { PageHeader } from "../components/PageHeader";
import { Pager } from "../components/Pager";
import { Empty, ErrorState } from "../components/States";
import { Badge } from "../components/ui/badge";
import { Card } from "../components/ui/card";
import { Input } from "../components/ui/input";
import { SearchSelect } from "../components/ui/search-select";
import { Segmented } from "../components/ui/segmented";
import { TableSkeleton } from "../components/ui/skeleton";
import { Table, Td, Th, Tr } from "../components/ui/table";
import { useCursor } from "../hooks/useCursor";
import { ACTION_FILTERS, actionLabel, detailRows, isDestructive, targetLines } from "../lib/audit";
import { cn } from "../lib/utils";

const OUTCOMES: { value: AuditOutcome | ""; label: string }[] = [
  { value: "", label: "All" },
  { value: "success", label: "Success" },
  { value: "failure", label: "Failed" },
  { value: "denied", label: "Denied" },
];

function OutcomeBadge({ outcome }: { outcome: AuditOutcome }) {
  if (outcome === "success") return <Badge tone="ok">Success</Badge>;
  if (outcome === "denied") return <Badge tone="warning">Denied</Badge>;
  return <Badge tone="danger">Failed</Badge>;
}

function when(at: number): string {
  return new Date(at).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "medium" });
}

function Details({ e }: { e: AuditEntry }) {
  const rows: [string, string | null][] = [
    ["Request", `${e.method} ${e.path} → ${e.status}`],
    ["Error", e.error],
    ["Provider", e.provider_name ? `${e.provider_name} (${e.provider_id})` : e.provider_id],
    ["Registry", e.registry_id],
    ["Address", e.ip],
    ["Browser", e.user_agent],
    ...detailRows(e.detail),
  ];
  return (
    <dl className="grid gap-x-6 gap-y-1.5 text-sm sm:grid-cols-[8rem_1fr]">
      {rows
        .filter((r): r is [string, string] => Boolean(r[1]))
        .map(([label, value]) => (
          <Fragment key={label}>
            <dt className="capitalize text-muted-foreground">{label}</dt>
            <dd className="min-w-0 break-words font-mono text-xs leading-5 text-foreground">{value}</dd>
          </Fragment>
        ))}
    </dl>
  );
}

function EntryRow({ e, open, onToggle }: { e: AuditEntry; open: boolean; onToggle: () => void }) {
  const { main, where } = targetLines(e);
  const label = actionLabel(e);
  return (
    <>
      <Tr className={cn("cursor-pointer", open && "bg-muted/40")} onClick={onToggle}>
        <Td className="w-0 py-1 pr-0">
          <button
            type="button"
            aria-expanded={open}
            aria-label={`${open ? "Hide" : "Show"} details of ${label} at ${when(e.at)}`}
            onClick={(ev) => {
              ev.stopPropagation();
              onToggle();
            }}
            className="flex size-8 items-center justify-center rounded-md text-muted-foreground hover:bg-accent focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
          >
            <ChevronRight className={cn("size-4 transition-transform", open && "rotate-90")} aria-hidden="true" />
          </button>
        </Td>
        <Td className="hidden whitespace-nowrap text-muted-foreground tnum sm:table-cell">{when(e.at)}</Td>
        <Td className="hidden max-w-40 truncate font-medium sm:table-cell" title={e.username ?? undefined}>
          {e.username ?? <span className="text-muted-foreground">unknown</span>}
        </Td>
        <Td className="min-w-0">
          <span className={cn("whitespace-nowrap", isDestructive(e) && "text-danger")}>{label}</span>
          {/* On a phone the user, time and target ride under the action. */}
          <span className="block max-w-44 truncate text-xs text-muted-foreground sm:max-w-56 sm:hidden">
            {e.username ?? "unknown"} · <span className="tnum">{when(e.at)}</span>
          </span>
          {main ? <span className="block max-w-44 truncate font-mono text-xs text-muted-foreground sm:max-w-56 md:hidden">{main}</span> : null}
        </Td>
        <Td className="hidden max-w-72 md:table-cell">
          {main ? (
            <span className="block truncate font-mono text-xs" title={main}>
              {main}
            </span>
          ) : (
            <span className="text-muted-foreground">-</span>
          )}
          {where ? <span className="block truncate text-xs text-muted-foreground">{where}</span> : null}
        </Td>
        <Td>
          <OutcomeBadge outcome={e.outcome} />
        </Td>
        <Td className="hidden whitespace-nowrap font-mono text-xs text-muted-foreground lg:table-cell">{e.ip ?? "-"}</Td>
      </Tr>
      {open ? (
        <tr className="border-b border-border bg-muted/40">
          <td colSpan={7} className="px-4 pb-4 pt-1 sm:pl-14">
            <Details e={e} />
          </td>
        </tr>
      ) : null}
    </>
  );
}

const NO_FILTER: AuditFilter = { user: "", action: "", outcome: "", q: "" };

export default function Audit() {
  const [filter, setFilter] = useState<AuditFilter>(NO_FILTER);
  const [search, setSearch] = useState("");
  const [open, setOpen] = useState<string | null>(null);
  const pager = useCursor();
  const users = useUsers();
  const audit = useAudit(filter, pager.cursor);

  const change = (patch: Partial<AuditFilter>) => {
    setFilter((f) => ({ ...f, ...patch }));
    pager.reset();
  };

  // Search once typing stops, not on every key.
  const { reset } = pager;
  const applied = useRef("");
  useEffect(() => {
    const q = search.trim();
    if (q === applied.current) return;
    const id = window.setTimeout(() => {
      applied.current = q;
      setFilter((f) => ({ ...f, q }));
      reset();
    }, 300);
    return () => window.clearTimeout(id);
  }, [search, reset]);

  const userOptions = [{ value: "", label: "All users" }, ...(users.data ?? []).map((u) => ({ value: u.username, label: u.username }))];
  const filtered = filter.user !== "" || filter.action !== "" || filter.outcome !== "" || filter.q !== "";

  return (
    <>
      <PageHeader
        title="Audit log"
        description="Every sign-in and every change, with who made it and from where. Browsing is not recorded."
      />
      <div className="mb-4 grid gap-3 sm:grid-cols-2 xl:grid-cols-[minmax(0,1fr)_12rem_12rem_auto]">
        <label className="relative block">
          <span className="sr-only">Search</span>
          <Search className="pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" aria-hidden="true" />
          <Input value={search} onChange={(ev) => setSearch(ev.target.value)} placeholder="Search user, image, provider, IP" className="pl-9" />
        </label>
        <SearchSelect aria-label="User" value={filter.user} onValueChange={(user) => change({ user })} options={userOptions} searchPlaceholder="Find a user" />
        <SearchSelect
          aria-label="Action"
          value={filter.action}
          onValueChange={(action) => change({ action })}
          options={ACTION_FILTERS}
          searchPlaceholder="Find an action"
        />
        <Segmented aria-label="Result" value={filter.outcome} onValueChange={(outcome) => change({ outcome })} options={OUTCOMES} />
      </div>
      {audit.isPending ? <TableSkeleton rows={8} columns={5} label="Loading audit log" /> : null}
      {audit.isError ? <ErrorState error={audit.error} retry={() => audit.refetch()} /> : null}
      {audit.data?.items.length === 0 ? (
        <Empty title={filtered ? "Nothing matches these filters" : "Nothing recorded yet"}>
          {filtered ? "Clear a filter or search for something else." : "Sign-ins and changes show up here as they happen."}
        </Empty>
      ) : null}
      {audit.data?.items.length ? (
        <>
          <Card className={cn("transition-opacity", audit.isPlaceholderData && "opacity-60")}>
            <Table>
              <thead>
                <tr>
                  <Th className="w-0">
                    <span className="sr-only">Details</span>
                  </Th>
                  <Th className="hidden sm:table-cell">Time</Th>
                  <Th className="hidden sm:table-cell">User</Th>
                  <Th>Action</Th>
                  <Th className="hidden md:table-cell">Target</Th>
                  <Th>Result</Th>
                  <Th className="hidden lg:table-cell">Address</Th>
                </tr>
              </thead>
              <tbody>
                {audit.data.items.map((e) => (
                  <EntryRow key={e.id} e={e} open={open === e.id} onToggle={() => setOpen((o) => (o === e.id ? null : e.id))} />
                ))}
              </tbody>
            </Table>
          </Card>
          <Pager
            page={pager.page}
            total={null}
            hasNext={Boolean(audit.data.next_cursor)}
            onPrev={pager.prev}
            onNext={() => audit.data.next_cursor && pager.next(audit.data.next_cursor)}
          />
        </>
      ) : null}
    </>
  );
}
