import { lazy, Suspense, type ReactNode } from "react";
import { Navigate, Route, Routes } from "react-router-dom";
import { AppShell } from "./components/AppShell";
import { RequireAuth } from "./components/RequireAuth";
import Login from "./pages/Login";
import { useIsAdmin } from "./store/auth";

const Providers = lazy(() => import("./pages/Providers"));
const Registries = lazy(() => import("./pages/Registries"));
const RegistryDetail = lazy(() => import("./pages/RegistryDetail"));
const RepositoryDetail = lazy(() => import("./pages/RepositoryDetail"));
const OAuthCallback = lazy(() => import("./pages/OAuthCallback"));
const Account = lazy(() => import("./pages/Account"));
const Users = lazy(() => import("./pages/Users"));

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
            <Route path="*" element={<Navigate to="/providers" replace />} />
          </Route>
        </Route>
      </Routes>
    </Suspense>
  );
}
