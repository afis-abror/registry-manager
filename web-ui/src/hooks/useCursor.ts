import { useCallback, useState } from "react";

/** Cursor pagination state: a stack of cursors for the pages already visited. */
export function useCursor() {
  const [stack, setStack] = useState<(string | null)[]>([null]);
  const next = useCallback((cursor: string) => setStack((s) => [...s, cursor]), []);
  const prev = useCallback(() => setStack((s) => (s.length > 1 ? s.slice(0, -1) : s)), []);
  // Same array when already on the first page, so nothing re-renders.
  const reset = useCallback(() => setStack((s) => (s.length === 1 && s[0] === null ? s : [null])), []);
  return { cursor: stack[stack.length - 1], page: stack.length, next, prev, reset };
}
