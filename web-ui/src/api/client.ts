import axios, { type AxiosInstance } from "axios";

const TOKEN_KEY = "registry.token";

export function getToken(): string | null {
  return localStorage.getItem(TOKEN_KEY);
}

export function setToken(token: string): void {
  localStorage.setItem(TOKEN_KEY, token);
}

export function clearToken(): void {
  localStorage.removeItem(TOKEN_KEY);
}

/** The server's `{ "error": ... }` message, or `fallback`. */
export function apiErrorMessage(error: unknown, fallback: string): string {
  const body = (error as { response?: { data?: { error?: unknown } } })?.response?.data;
  return typeof body?.error === "string" && body.error ? body.error : fallback;
}

/** The server's error `code`, such as `provider_unauthorized`. */
export function apiErrorCode(error: unknown): string | null {
  const body = (error as { response?: { data?: { code?: unknown } } })?.response?.data;
  return typeof body?.code === "string" ? body.code : null;
}

/** Path segment for an image name: `team/app` becomes `team%2Fapp`. */
export function seg(value: string): string {
  return encodeURIComponent(value);
}

export const api: AxiosInstance = axios.create();

api.interceptors.request.use((cfg) => {
  const token = getToken();
  if (token) cfg.headers.Authorization = `Bearer ${token}`;
  return cfg;
});

// Only our own session errors log out. A provider rejecting its stored key
// comes back as 502 `provider_unauthorized` and stays on the page.
api.interceptors.response.use(
  (res) => res,
  (error) => {
    if (error?.response?.status === 401 && !String(error.config?.url ?? "").startsWith("/auth/login")) {
      clearToken();
      if (window.location.pathname !== "/login") window.location.assign("/login");
    }
    return Promise.reject(error);
  },
);
