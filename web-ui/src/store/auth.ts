import { create } from "zustand";
import { clearToken, getToken, setToken } from "../api/client";
import type { Role } from "../api/types";

interface Claims {
  role: Role;
  username: string | null;
}

function decode(token: string | null): Claims | null {
  const payload = token?.split(".")[1];
  if (!payload) return null;
  try {
    const json = atob(payload.replace(/-/g, "+").replace(/_/g, "/").padEnd(Math.ceil(payload.length / 4) * 4, "="));
    const claims = JSON.parse(json) as { role?: string; username?: string };
    return { role: claims.role === "admin" ? "admin" : "user", username: claims.username ?? null };
  } catch {
    return null;
  }
}

interface AuthState {
  token: string | null;
  role: Role | null;
  username: string | null;
  signIn: (token: string) => void;
  signOut: () => void;
}

const initial = decode(getToken());

export const useAuth = create<AuthState>((set) => ({
  token: getToken(),
  role: initial?.role ?? null,
  username: initial?.username ?? null,
  signIn: (token) => {
    setToken(token);
    const claims = decode(token);
    set({ token, role: claims?.role ?? null, username: claims?.username ?? null });
  },
  signOut: () => {
    clearToken();
    set({ token: null, role: null, username: null });
  },
}));

/** Admins manage users and providers; the server enforces the same rule. */
export function useIsAdmin(): boolean {
  return useAuth((s) => s.role === "admin");
}
