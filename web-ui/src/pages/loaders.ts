/** Code-split pages, loaded on first visit or ahead of it by `preloadPages`. */
export const pageLoaders = {
  Providers: () => import("./Providers"),
  Registries: () => import("./Registries"),
  RegistryDetail: () => import("./RegistryDetail"),
  RepositoryDetail: () => import("./RepositoryDetail"),
  OAuthCallback: () => import("./OAuthCallback"),
  Account: () => import("./Account"),
  Users: () => import("./Users"),
  Audit: () => import("./Audit"),
};

/**
 * Fetch every page's chunk once the shell is idle. React Router runs a
 * navigation as a transition, so a page whose chunk is still downloading
 * keeps the previous page on screen under the new URL until it arrives.
 */
export function preloadPages(): () => void {
  const load = () => {
    for (const loader of Object.values(pageLoaders)) void loader().catch(() => {});
  };
  if (typeof window.requestIdleCallback === "function") {
    const id = window.requestIdleCallback(load, { timeout: 2000 });
    return () => window.cancelIdleCallback(id);
  }
  const id = window.setTimeout(load, 300);
  return () => window.clearTimeout(id);
}
