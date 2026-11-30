import { toast } from "sonner";

export const ADMIN_ONLY = "Only an admin can do this";

/** Copy `value` and say so; for "Copy ..." menu entries, which close the menu. */
export function copyToClipboard(value: string, what: string) {
  navigator.clipboard.writeText(value).then(
    () => toast.success(`${what} copied`),
    () => toast.error("Clipboard is not available"),
  );
}
