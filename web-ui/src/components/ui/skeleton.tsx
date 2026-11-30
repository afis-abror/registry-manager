import type { HTMLAttributes } from "react";
import { cn } from "../../lib/utils";

/** A pulsing block that holds the place of content still loading. */
export function Skeleton({ className, ...props }: HTMLAttributes<HTMLDivElement>) {
  return <div className={cn("animate-pulse rounded-md bg-muted motion-reduce:animate-none", className)} aria-hidden="true" {...props} />;
}

/** For phrasing content such as a heading, where a `<div>` is invalid HTML. */
export function InlineSkeleton({ className }: { className?: string }) {
  return (
    <span
      className={cn("inline-block animate-pulse rounded-md bg-muted align-middle motion-reduce:animate-none", className)}
      aria-hidden="true"
    />
  );
}

/** `role="status"` with a name only when the placeholder stands alone. */
function statusProps(label?: string) {
  return label ? { role: "status", "aria-label": label } : {};
}

/**
 * The outline of a `<Card><Table>`: a header row and `rows` rows at the real
 * row height, so the page does not jump when data replaces it. Columns past
 * the second hide on phones, as the real tables do.
 */
export function TableSkeleton({ rows = 6, columns = 4, label }: { rows?: number; columns?: number; label?: string }) {
  const hide = (i: number) => (i >= 2 ? "hidden sm:block" : "");
  return (
    <div {...statusProps(label)} className="skeleton-enter overflow-hidden rounded-lg border border-border bg-card">
      <div className="flex h-9 items-center gap-6 border-b border-border px-4">
        {Array.from({ length: columns }, (_, i) => (
          <Skeleton key={i} className={cn("h-3 flex-1", i === 0 && "flex-[2]", hide(i))} />
        ))}
      </div>
      {Array.from({ length: rows }, (_, row) => (
        <div key={row} className="flex h-14 items-center gap-6 border-b border-border px-4 last:border-b-0">
          {Array.from({ length: columns }, (_, i) => (
            <div key={i} className={cn("flex-1", i === 0 && "flex-[2]", hide(i))}>
              {/* Varied widths read as text; a uniform grid reads as a loading bar. */}
              <Skeleton className={cn("h-3.5", (row + i) % 3 === 0 ? "w-3/5" : "w-full")} />
            </div>
          ))}
        </div>
      ))}
    </div>
  );
}

/** Breadcrumb, title, and the line under it, as `PageHeader` lays them out. */
export function PageHeaderSkeleton({ crumbs = true, actions = 0 }: { crumbs?: boolean; actions?: number }) {
  return (
    <div className="skeleton-enter mb-6 grid gap-2" aria-hidden="true">
      {crumbs ? <Skeleton className="h-4 w-56 max-w-full" /> : null}
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="grid gap-2">
          <Skeleton className="h-8 w-48" />
          <Skeleton className="h-4 w-72 max-w-full" />
        </div>
        {actions > 0 ? (
          <div className="flex gap-2">
            {Array.from({ length: actions }, (_, i) => (
              <Skeleton key={i} className="h-10 w-36" />
            ))}
          </div>
        ) : null}
      </div>
    </div>
  );
}

/** Provider cards: name and kind, the auth lines, and the button row. */
export function CardGridSkeleton({ count = 3, label }: { count?: number; label?: string }) {
  return (
    <div {...statusProps(label)} className="skeleton-enter grid gap-4 md:grid-cols-2 xl:grid-cols-3">
      {Array.from({ length: count }, (_, i) => (
        <div key={i} className="flex flex-col gap-4 rounded-lg border border-border bg-card p-5">
          <div className="flex items-start justify-between gap-3">
            <div className="grid gap-2">
              <Skeleton className="h-5 w-28" />
              <Skeleton className="h-4 w-44" />
            </div>
            <Skeleton className="h-5 w-20" />
          </div>
          <div className="grid gap-2">
            <Skeleton className="h-4 w-36" />
            <Skeleton className="h-4 w-28" />
          </div>
          <div className="flex gap-2">
            <Skeleton className="h-9 w-28" />
            <Skeleton className="h-9 w-16" />
          </div>
        </div>
      ))}
    </div>
  );
}

/** Rows of a divided list, such as retention rules: a title line and a detail line. */
export function ListRowsSkeleton({ rows = 3, label }: { rows?: number; label?: string }) {
  return (
    <div {...statusProps(label)} className="skeleton-enter divide-y divide-border border-t border-border">
      {Array.from({ length: rows }, (_, i) => (
        <div key={i} className="flex items-center justify-between gap-4 px-4 py-4">
          <div className="grid flex-1 gap-2">
            <Skeleton className={cn("h-4", i % 2 ? "w-48" : "w-64", "max-w-full")} />
            <Skeleton className="h-3 w-40 max-w-full" />
          </div>
          <Skeleton className="h-6 w-11 rounded-full" />
        </div>
      ))}
    </div>
  );
}

/** What a page shows while its code chunk loads: a header and a table. */
export function PageSkeleton() {
  return (
    <div role="status" aria-label="Loading page">
      <PageHeaderSkeleton />
      <TableSkeleton />
    </div>
  );
}
