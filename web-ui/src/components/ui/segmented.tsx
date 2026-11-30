import { useRef, type KeyboardEvent } from "react";
import { cn } from "../../lib/utils";

export interface SegmentedOption<T extends string> {
  value: T;
  label: string;
  disabled?: boolean;
  /** Shown on hover, for example why the option is disabled. */
  title?: string;
}

/**
 * A row of mutually exclusive buttons, for a short choice inside a form. It is
 * a radio group: arrow keys move between enabled options.
 */
export function Segmented<T extends string>({
  value,
  onValueChange,
  options,
  "aria-label": ariaLabel,
  id,
}: {
  value: T;
  onValueChange: (value: T) => void;
  options: SegmentedOption<T>[];
  "aria-label"?: string;
  id?: string;
}) {
  const refs = useRef<(HTMLButtonElement | null)[]>([]);
  const enabled = options.map((o, i) => (o.disabled ? -1 : i)).filter((i) => i >= 0);

  function onKeyDown(e: KeyboardEvent, index: number) {
    const step = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
    if (!step || enabled.length === 0) return;
    e.preventDefault();
    const at = enabled.indexOf(index);
    const next = enabled[(at + step + enabled.length) % enabled.length];
    onValueChange(options[next].value);
    refs.current[next]?.focus();
  }

  return (
    <div id={id} role="radiogroup" aria-label={ariaLabel} className="flex w-full rounded-md border border-border bg-muted/40 p-1 sm:w-fit">
      {options.map((o, i) => {
        const checked = o.value === value;
        return (
          <button
            key={o.value}
            ref={(el) => {
              refs.current[i] = el;
            }}
            type="button"
            role="radio"
            aria-checked={checked}
            disabled={o.disabled}
            title={o.title}
            tabIndex={checked ? 0 : -1}
            onClick={() => onValueChange(o.value)}
            onKeyDown={(e) => onKeyDown(e, i)}
            className={cn(
              "min-h-11 flex-1 rounded px-4 text-sm font-medium transition-colors focus-visible:ring-offset-0 sm:min-h-9 sm:flex-none",
              checked ? "bg-background text-foreground shadow-sm" : "text-muted-foreground hover:text-foreground",
              "disabled:cursor-not-allowed disabled:opacity-50 disabled:hover:text-muted-foreground",
            )}
          >
            {o.label}
          </button>
        );
      })}
    </div>
  );
}
