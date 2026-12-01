import { lazy, Suspense, type ReactNode } from "react";
import { Navigate, Route, Routes } from "react-router-dom";
import { AppShell } from "./components/AppShell";
import { RequireAuth } from "./components/RequireAuth";
import Login from "./pages/Login";
import { pageLoaders } from "./pages/loaders";
import { useIsAdmin } from "./store/auth";

const Providers = lazy(pageLoaders.Providers);
const Registries = lazy(pageLoaders.Registries);
const RegistryDetail = lazy(pageLoaders.RegistryDetail);
const RepositoryDetail = lazy(pageLoaders.RepositoryDetail);
const OAuthCallback = lazy(pageLoaders.OAuthCallback);
const Account = lazy(pageLoaders.Account);
const Users = lazy(pageLoaders.Users);
const Audit = lazy(pageLoaders.Audit);

/** The server refuses these routes to users anyway; send them home instead. */
function AdminOnly({ children }: { children: ReactNode }) {
  return useIsAdmin() ? children : <Navigate to="/providers" replace />;
}

export default function App() {
  return (
    // Pages suspend inside the shell, which has its own skeleton fallback.
    <Suspense fallback={null}>
      <Routes>
        <Route path="/login" element={<Login />} />
        <Route element={<RequireAuth />}>
          <Route element={<AppShell />}>
            <Route index element={<Navigate to="/providers" replace />} />
            <Route path="/providers" element={<Providers />} />
            <Route path="/providers/:pid" element={<Registries />} />
            <Route path="/providers/:pid/registries/:rid" element={<RegistryDetail />} />
            <Route path="/providers/:pid/registries/:rid/repositories/:image" element={<RepositoryDetail />} />
            <Route path="/oauth/callback" element={<OAuthCallback />} />
            <Route path="/account" element={<Account />} />
            <Route path="/users" element={<AdminOnly><Users /></AdminOnly>} />
            <Route path="/audit" element={<AdminOnly><Audit /></AdminOnly>} />
            <Route path="*" element={<Navigate to="/providers" replace />} />
          </Route>
        </Route>
      </Routes>
    </Suspense>
  );
}
