import { MoreHorizontal } from "lucide-react";
import type { ReactNode } from "react";
import { ADMIN_ONLY } from "../lib/actions";
import { NO_ACCESS } from "../lib/permissions";
import { cn } from "../lib/utils";
import { useIsAdmin } from "../store/auth";
import { Button } from "./ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "./ui/dropdown-menu";

/** The "..." menu at the end of a row or card. */
export function ActionsMenu({ label, children }: { label: string; children: ReactNode }) {
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button variant="ghost" size="icon" aria-label={label} title={label}>
          <MoreHorizontal className="size-4" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="min-w-48">
        {children}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

export const ActionSeparator = DropdownMenuSeparator;

/**
 * One menu entry. Entries the user may not use stay in place, disabled, so
 * the menu has the same shape for everyone.
 */
export function ActionItem({
  icon,
  children,
  onSelect,
  adminOnly = false,
  allowed = true,
  destructive = false,
  disabled = false,
  reason,
}: {
  icon: ReactNode;
  children: ReactNode;
  onSelect: () => void;
  adminOnly?: boolean;
  /** False when the user's grants do not cover this action. */
  allowed?: boolean;
  destructive?: boolean;
  disabled?: boolean;
  /** Why the entry is disabled, shown on hover. */
  reason?: string;
}) {
  const admin = useIsAdmin();
  const blocked = (adminOnly && !admin) || !allowed;
  return (
    <DropdownMenuItem
      disabled={blocked || disabled}
      title={blocked ? (adminOnly && !admin ? ADMIN_ONLY : NO_ACCESS) : disabled ? reason : undefined}
      onSelect={onSelect}
      className={cn("[&>svg]:size-4 [&>svg]:text-muted-foreground", destructive && "text-danger focus:bg-danger/10 focus:text-danger [&>svg]:text-danger")}
    >
      {icon}
      {children}
    </DropdownMenuItem>
  );
}
