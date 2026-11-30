import { Button } from "./ui/button";

export function Pager({ page, total, hasNext, onPrev, onNext }: { page: number; total: number | null; hasNext: boolean; onPrev: () => void; onNext: () => void }) {
  if (page === 1 && !hasNext) return null;
  return (
    <div className="flex items-center justify-end gap-2 pt-3 text-sm text-muted-foreground">
      <span className="tnum">
        Page {page}
        {total != null ? ` · ${total} total` : ""}
      </span>
      <Button variant="outline" size="sm" disabled={page === 1} onClick={onPrev}>
        Previous
      </Button>
      <Button variant="outline" size="sm" disabled={!hasNext} onClick={onNext}>
        Next
      </Button>
    </div>
  );
}
