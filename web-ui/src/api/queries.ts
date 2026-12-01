import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, seg } from "./client";
import type { Artifact, AuditFilter, AuditPage, DockerConfig, Grant, Me, NewRegistry, NewRetentionRule, Paged, Plan, Provider, ProviderInput, ProviderKindInfo, Region, Registry, Repository, RetentionExecution, RetentionRule, RetentionSchedule, Robot, Role, UserView } from "./types";

const get = async <T,>(url: string, params?: Record<string, unknown>): Promise<T> =>
  (await api.get<T>(url, { params })).data;

const reg = (pid: string, rid: string) => `/api/providers/${seg(pid)}/registries/${seg(rid)}`;

export const keys = {
  providers: ["providers"] as const,
  provider: (pid: string) => ["providers", pid] as const,
  registries: (pid: string) => ["providers", pid, "registries"] as const,
  registry: (pid: string, rid: string) => ["providers", pid, "registries", rid] as const,
};

export function useMe() {
  return useQuery({ queryKey: ["me"], queryFn: () => get<Me>("/api/me"), staleTime: 30_000 });
}

export function useUsers() {
  return useQuery({ queryKey: ["users"], queryFn: () => get<UserView[]>("/api/users") });
}

export function useCreateUser() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async (input: { username: string; password: string; role: Role }) =>
      (await api.post<UserView>("/api/users", input)).data,
    onSuccess: () => qc.invalidateQueries({ queryKey: ["users"] }),
  });
}

export function useUpdateUser() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async ({ id, ...input }: { id: string; role?: Role; password?: string }) =>
      (await api.put<UserView>(`/api/users/${seg(id)}`, input)).data,
    onSuccess: () => qc.invalidateQueries({ queryKey: ["users"] }),
  });
}

export function useDeleteUser() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => api.delete(`/api/users/${seg(id)}`),
    onSuccess: () => qc.invalidateQueries({ queryKey: ["users"] }),
  });
}

export function useUserGrants(id: string | null) {
  return useQuery({
    queryKey: ["users", id, "grants"],
    queryFn: () => get<Grant[]>(`/api/users/${seg(id ?? "")}/grants`),
    enabled: Boolean(id),
  });
}

export function useSetGrants(id: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async (grants: Grant[]) => (await api.put<Grant[]>(`/api/users/${seg(id)}/grants`, grants)).data,
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ["users"] });
    },
  });
}

export function useAudit(filter: AuditFilter, cursor: string | null) {
  // Empty filters are left out of the query string.
  const params = Object.fromEntries(Object.entries({ ...filter, cursor, limit: 50 }).filter(([, v]) => v !== "" && v != null));
  return useQuery({
    queryKey: ["audit", filter, cursor],
    queryFn: () => get<AuditPage>("/api/audit", params),
    placeholderData: (previous) => previous,
  });
}

/** Tell the server about an explicit sign-out, for the audit trail. */
export async function recordLogout(token: string | null): Promise<void> {
  if (!token) return;
  await api.post("/api/logout", null, { headers: { Authorization: `Bearer ${token}` } }).catch(() => {});
}

export function useHealth() {
  return useQuery({
    queryKey: ["health"],
    queryFn: () => get<{ status: string; version: string }>("/health"),
    staleTime: 5 * 60_000,
  });
}

export function useProviders() {
  return useQuery({ queryKey: keys.providers, queryFn: () => get<Provider[]>("/api/providers") });
}

export function useProvider(pid: string) {
  return useQuery({ queryKey: keys.provider(pid), queryFn: () => get<Provider>(`/api/providers/${seg(pid)}`) });
}

export function useSaveProvider() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async ({ id, input }: { id?: string; input: ProviderInput }) =>
      id
        ? (await api.put<Provider>(`/api/providers/${seg(id)}`, input)).data
        : (await api.post<Provider>("/api/providers", input)).data,
    onSuccess: () => qc.invalidateQueries({ queryKey: keys.providers }),
  });
}

export function useDeleteProvider() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => api.delete(`/api/providers/${seg(id)}`),
    onSuccess: () => qc.invalidateQueries({ queryKey: keys.providers }),
  });
}

export function useTestProvider() {
  return useMutation({ mutationFn: (id: string) => api.post(`/api/providers/${seg(id)}/test`) });
}

export function useProviderKinds(enabled: boolean) {
  return useQuery({
    queryKey: ["provider-kinds"],
    queryFn: () => get<ProviderKindInfo[]>("/api/provider-kinds"),
    enabled,
    staleTime: 60_000,
  });
}

/** OAuth2 setup as seen from this domain; `redirect_uri` is null when the domain is not a listed callback. */
export function useOAuthConfig(enabled: boolean) {
  const origin = window.location.origin;
  return useQuery({
    queryKey: ["oauth-config", origin],
    queryFn: () => get<{ enabled: boolean; redirect_uri: string | null; redirect_uris: string[] }>("/api/oauth/config", { origin }),
    enabled,
    staleTime: Infinity,
  });
}

export function useStartOAuth() {
  return useMutation({
    mutationFn: async (id: string) =>
      (await api.post<{ authorize_url: string }>(`/api/providers/${seg(id)}/oauth/start`)).data.authorize_url,
  });
}

export function useRegistries(pid: string, cursor: string | null, enabled = true) {
  return useQuery({
    queryKey: [...keys.registries(pid), cursor],
    queryFn: () => get<Paged<Registry>>(`/api/providers/${seg(pid)}/registries`, { cursor, per_page: 50 }),
    enabled,
  });
}

/**
 * The first item matching `id` in any cached page under `prefix`. Lets a
 * detail page show what the list already knows while its own fetch runs.
 */
function fromCachedLists<T extends { id: string }>(
  qc: ReturnType<typeof useQueryClient>,
  prefix: readonly unknown[],
  id: string,
  isItem: (item: object) => boolean,
): T | undefined {
  for (const [, data] of qc.getQueriesData<Paged<T>>({ queryKey: prefix })) {
    const items = Array.isArray(data?.items) ? data.items : [];
    const hit = items.find((i) => isItem(i) && i.id === id);
    if (hit) return hit;
  }
  return undefined;
}

export function useRegistry(pid: string, rid: string) {
  const qc = useQueryClient();
  return useQuery({
    queryKey: keys.registry(pid, rid),
    queryFn: () => get<Registry>(reg(pid, rid)),
    placeholderData: () => fromCachedLists<Registry>(qc, keys.registries(pid), rid, (i) => "urn" in i),
  });
}

export function useRegionsAndPlans(pid: string, enabled: boolean) {
  const regions = useQuery({
    queryKey: ["providers", pid, "regions"],
    queryFn: () => get<Region[]>(`/api/providers/${seg(pid)}/regions`),
    enabled,
    staleTime: 60 * 60_000,
  });
  const plans = useQuery({
    queryKey: ["providers", pid, "plans"],
    queryFn: () => get<Plan[]>(`/api/providers/${seg(pid)}/plans`),
    enabled,
    staleTime: 60 * 60_000,
  });
  return { regions, plans };
}

export function useCreateRegistry(pid: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async (input: NewRegistry) =>
      (await api.post<Registry>(`/api/providers/${seg(pid)}/registries`, input)).data,
    onSuccess: () => qc.invalidateQueries({ queryKey: keys.registries(pid) }),
  });
}

export function useDeleteRegistry(pid: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (rid: string) => api.delete(reg(pid, rid)),
    onSuccess: () => qc.invalidateQueries({ queryKey: keys.registries(pid) }),
  });
}

export function useRepositories(pid: string, rid: string, cursor: string | null) {
  return useQuery({
    queryKey: [...keys.registry(pid, rid), "repositories", cursor],
    queryFn: () => get<Paged<Repository>>(`${reg(pid, rid)}/repositories`, { cursor, per_page: 50 }),
  });
}

export function useRepository(pid: string, rid: string, image: string) {
  const qc = useQueryClient();
  return useQuery({
    queryKey: [...keys.registry(pid, rid), "repository", image],
    queryFn: () => get<Repository>(`${reg(pid, rid)}/repositories/${seg(image)}`),
    placeholderData: () =>
      fromCachedLists<Repository>(qc, [...keys.registry(pid, rid), "repositories"], image, (i) => "pull_count" in i),
  });
}

export function useUpdateDescription(pid: string, rid: string, image: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (description: string) => api.put(`${reg(pid, rid)}/repositories/${seg(image)}`, { description }),
    onSuccess: () => qc.invalidateQueries({ queryKey: [...keys.registry(pid, rid), "repository", image] }),
  });
}

export function useDeleteRepository(pid: string, rid: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (image: string) => api.delete(`${reg(pid, rid)}/repositories/${seg(image)}`),
    onSuccess: () => qc.invalidateQueries({ queryKey: [...keys.registry(pid, rid), "repositories"] }),
  });
}

export function useArtifacts(pid: string, rid: string, image: string, cursor: string | null) {
  return useQuery({
    queryKey: [...keys.registry(pid, rid), "artifacts", image, cursor],
    queryFn: () =>
      get<Paged<Artifact>>(`${reg(pid, rid)}/repositories/${seg(image)}/artifacts`, { cursor, per_page: 50 }),
  });
}

export function useDeleteArtifact(pid: string, rid: string, image: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (digest: string) =>
      api.delete(`${reg(pid, rid)}/repositories/${seg(image)}/artifacts/${seg(digest)}`),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: [...keys.registry(pid, rid), "artifacts", image] });
      void qc.invalidateQueries({ queryKey: [...keys.registry(pid, rid), "repository", image] });
    },
  });
}

export function useDockerCredentials(pid: string, rid: string) {
  return useMutation({
    mutationFn: async (body: { expiry_seconds?: number; read_write: boolean }) =>
      (await api.post<DockerConfig>(`${reg(pid, rid)}/docker-credentials`, body)).data,
  });
}

export function useRobots(pid: string, rid: string) {
  return useQuery({
    queryKey: [...keys.registry(pid, rid), "robots"],
    queryFn: () => get<Paged<Robot>>(`${reg(pid, rid)}/robots`, { per_page: 100 }),
  });
}

export function useUpdateRobot(pid: string, rid: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ name, disabled }: { name: string; disabled: boolean }) =>
      api.put(`${reg(pid, rid)}/robots/${seg(name)}`, { disabled }),
    onSuccess: () => qc.invalidateQueries({ queryKey: [...keys.registry(pid, rid), "robots"] }),
  });
}

export function useDeleteRobot(pid: string, rid: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (name: string) => api.delete(`${reg(pid, rid)}/robots/${seg(name)}`),
    onSuccess: () => qc.invalidateQueries({ queryKey: [...keys.registry(pid, rid), "robots"] }),
  });
}

export function useRetentionRules(pid: string, rid: string) {
  return useQuery({
    queryKey: [...keys.registry(pid, rid), "retention"],
    queryFn: () => get<Paged<RetentionRule>>(`${reg(pid, rid)}/retention/rules`, { per_page: 100 }),
  });
}

export function useRetentionMutations(pid: string, rid: string) {
  const qc = useQueryClient();
  const refresh = () => qc.invalidateQueries({ queryKey: [...keys.registry(pid, rid), "retention"] });
  const base = `${reg(pid, rid)}/retention`;
  return {
    create: useMutation({
      mutationFn: (rule: NewRetentionRule) => api.post<RetentionRule>(`${base}/rules`, rule),
      onSuccess: refresh,
    }),
    toggle: useMutation({
      mutationFn: ({ id, disabled }: { id: number; disabled: boolean }) =>
        api.put<RetentionRule>(`${base}/rules/${id}`, { disabled }),
      onSuccess: refresh,
    }),
    remove: useMutation({ mutationFn: (id: number) => api.delete(`${base}/rules/${id}`), onSuccess: refresh }),
    schedule: useMutation({
      mutationFn: async (cron: string) => (await api.put<RetentionSchedule>(`${base}/schedule`, { cron })).data,
    }),
    run: useMutation({
      mutationFn: async (dry_run: boolean) =>
        (await api.post<RetentionExecution>(`${base}/executions`, { dry_run })).data,
    }),
  };
}
