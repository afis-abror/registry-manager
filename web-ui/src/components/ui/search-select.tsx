import * as Popover from "@radix-ui/react-popover";
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from "cmdk";
import { Check, ChevronsUpDown } from "lucide-react";
import { useState } from "react";
import { cn } from "../../lib/utils";
import { Button } from "./button";

/** cmdk matches and highlights items by this trimmed string. */
function itemValue(option: SearchSelectOption): string {
  return `${option.value} ${option.label} ${option.keywords ?? ""}`.trim();
}

export interface SearchSelectOption {
  value: string;
  label: string;
  keywords?: string;
}

interface SearchSelectProps {
  value: string;
  onValueChange: (value: string) => void;
  options: SearchSelectOption[];
  placeholder?: string;
  searchPlaceholder?: string;
  emptyText?: string;
  disabled?: boolean;
  className?: string;
  id?: string;
  "aria-label"?: string;
}

/** A searchable select built from Radix Popover and cmdk. */
export function SearchSelect({
  value,
  onValueChange,
  options,
  placeholder = "Select...",
  searchPlaceholder = "Search...",
  emptyText = "No results.",
  disabled = false,
  className,
  id,
  "aria-label": ariaLabel,
}: SearchSelectProps) {
  const [open, setOpen] = useState(false);
  const selected = options.find((option) => option.value === value);

  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>
        <Button
          id={id}
          type="button"
          variant="outline"
          role="combobox"
          aria-expanded={open}
          aria-haspopup="listbox"
          aria-label={ariaLabel}
          disabled={disabled}
          className={cn("w-full justify-between px-3 font-normal", className)}
        >
          <span className={cn("truncate", !selected && "text-muted-foreground")}>
            {selected?.label ?? placeholder}
          </span>
          <ChevronsUpDown className="ml-2 size-4 shrink-0 opacity-50" aria-hidden="true" />
        </Button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          sideOffset={4}
          align="start"
          className="z-50 w-[var(--radix-popover-trigger-width)] overflow-hidden rounded-md border border-border bg-popover p-0 text-popover-foreground shadow-md"
        >
          {/* Start the highlight on the chosen option; cmdk scrolls it into
              view on mount, which happens on every open. */}
          <Command className="w-full" defaultValue={selected ? itemValue(selected) : undefined}>
            <CommandInput
              placeholder={searchPlaceholder}
              className="h-10 w-full border-b border-border bg-transparent px-3 text-sm outline-none focus-visible:ring-0 focus-visible:ring-offset-0"
            />
            <CommandList className="max-h-72 scroll-py-2 overflow-y-auto p-2">
              <CommandEmpty className="px-3 py-4 text-sm text-muted-foreground">
                {emptyText}
              </CommandEmpty>
              <CommandGroup className="[&_[cmdk-group-items]]:flex [&_[cmdk-group-items]]:flex-col [&_[cmdk-group-items]]:gap-0.5">
                {options.map((option) => (
                  <CommandItem
                    key={option.value}
                    value={itemValue(option)}
                    onSelect={() => {
                      onValueChange(option.value);
                      setOpen(false);
                    }}
                    className="flex cursor-pointer items-center gap-2 rounded-sm px-2 py-2 text-sm outline-none data-[selected=true]:bg-accent data-[selected=true]:text-accent-foreground"
                  >
                    <Check
                      className={cn(
                        "size-4 shrink-0",
                        value === option.value ? "opacity-100" : "opacity-0",
                      )}
                      aria-hidden="true"
                    />
                    <span className="truncate">{option.label}</span>
                  </CommandItem>
                ))}
              </CommandGroup>
            </CommandList>
          </Command>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
