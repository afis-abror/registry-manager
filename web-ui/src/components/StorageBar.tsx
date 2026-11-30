import { formatBytes } from "../lib/format";
import { cn } from "../lib/utils";

export function StorageBar({ used, allowed }: { used: number | null; allowed: number | null }) {
  if (used == null) return <span className="text-muted-foreground">n/a</span>;
  const ratio = allowed ? Math.min(used / allowed, 1) : 0;
  return (
    <div className="grid min-w-32 gap-1">
      <span className="text-xs tnum">
        {formatBytes(used)}
        {allowed ? <span className="text-muted-foreground"> / {formatBytes(allowed)}</span> : null}
      </span>
      {allowed ? (
        <div className="h-1.5 rounded-full bg-muted" aria-hidden="true">
          <div
            className={cn("h-full rounded-full", ratio > 0.9 ? "bg-danger" : ratio > 0.75 ? "bg-warning" : "bg-primary")}
            style={{ width: `${Math.max(ratio * 100, 2)}%` }}
          />
        </div>
      ) : null}
    </div>
  );
}
