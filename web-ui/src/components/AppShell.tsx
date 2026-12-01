import { useQueryClient } from "@tanstack/react-query";
import { Boxes, Cloud, KeyRound, LogOut, Menu, Moon, ScrollText, Sun, Users } from "lucide-react";
import { Suspense, useEffect, useState } from "react";
import type { Provider } from "../api/types";
import { preloadPages } from "../pages/loaders";
import { NavLink, Outlet, useNavigate } from "react-router-dom";
import { recordLogout, useHealth, useProviders } from "../api/queries";
import { cn } from "../lib/utils";
import { useAuth, useIsAdmin } from "../store/auth";
import { useTheme } from "../store/theme";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "./ui/dropdown-menu";
import { Sheet, SheetContent, SheetTitle, SheetTrigger } from "./ui/sheet";
import { PageSkeleton } from "./ui/skeleton";

const navLink = ({ isActive }: { isActive: boolean }) =>
  cn(
    "flex min-h-11 items-center gap-3 rounded-md px-3 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring",
    isActive ? "bg-accent text-foreground" : "text-muted-foreground hover:bg-accent/60 hover:text-foreground",
  );

function Brand() {
  return (
    <div className="flex min-h-16 items-center gap-2 border-b border-border px-6">
      <Boxes className="size-5 text-primary" aria-hidden="true" />
      <span className="text-sm font-semibold text-foreground">Registry Manager</span>
    </div>
  );
}

/**
 * Where a provider's sidebar entry goes. A Docker Hub account with no
 * organizations has one namespace, and a self-hosted registry is one
 * registry, so those open straight on their repositories instead of a
 * one-row list.
 */
function providerHome(p: Provider): string {
  // A self-hosted registry is a single registry.
  if (p.kind === "oci" || p.kind === "zot") return `/providers/${p.id}/registries/default`;
  const orgs = p.namespaces.filter((n) => n !== p.account);
  if (p.kind === "docker_hub" && p.account && orgs.length === 0) return `/providers/${p.id}/registries/${encodeURIComponent(p.account)}`;
  return `/providers/${p.id}`;
}

function NavItems({ onNavigate }: { onNavigate?: () => void }) {
  const providers = useProviders();
  const admin = useIsAdmin();
  return (
    <nav aria-label="Main navigation" className="flex flex-1 flex-col gap-1.5 overflow-y-auto px-3 py-4">
      <NavLink to="/providers" end onClick={onNavigate} className={navLink}>
        {({ isActive }) => (
          <>
            <Cloud className={cn("size-4", isActive ? "text-primary" : "text-muted-foreground")} aria-hidden="true" />
            Providers
          </>
        )}
      </NavLink>
      {admin ? (
        <>
          <NavLink to="/users" onClick={onNavigate} className={navLink}>
            {({ isActive }) => (
              <>
                <Users className={cn("size-4", isActive ? "text-primary" : "text-muted-foreground")} aria-hidden="true" />
                Users
              </>
            )}
          </NavLink>
          <NavLink to="/audit" onClick={onNavigate} className={navLink}>
            {({ isActive }) => (
              <>
                <ScrollText className={cn("size-4", isActive ? "text-primary" : "text-muted-foreground")} aria-hidden="true" />
                Audit log
              </>
            )}
          </NavLink>
        </>
      ) : null}
      {providers.data?.length ? (
        <p className="mt-4 px-3 pb-1 text-xs font-medium uppercase tracking-wide text-muted-foreground">Registries</p>
      ) : null}
      {providers.data?.map((p) => (
        <NavLink key={p.id} to={providerHome(p)} onClick={onNavigate} className={navLink}>
          <span
            className={cn("size-2 shrink-0 rounded-full", p.connected ? "bg-ok" : "bg-warning")}
            title={p.connected ? "Connected" : "Not connected"}
          />
          <span className="truncate">{p.name}</span>
        </NavLink>
      ))}
    </nav>
  );
}

/** Server and web versions; they ship separately, so one number is not enough. */
function Footer() {
  const health = useHealth();
  const server = health.data?.version;
  return (
    <div className="flex min-h-14 items-center border-t border-border px-6">
      <span className="whitespace-nowrap font-mono text-xs text-muted-foreground tnum">
        {server ? `v${server} · web v${__WEB_VERSION__}` : `web v${__WEB_VERSION__}`}
      </span>
    </div>
  );
}

function Avatar({ name, className }: { name: string; className?: string }) {
  return (
    <span
      aria-hidden="true"
      className={cn(
        "flex size-8 items-center justify-center rounded-full bg-primary/10 text-sm font-semibold uppercase text-primary",
        className,
      )}
    >
      {name.slice(0, 2) || "?"}
    </span>
  );
}

function UserMenu() {
  const navigate = useNavigate();
  const { token, username, role, signOut } = useAuth();
  const qc = useQueryClient();
  const { theme, toggle } = useTheme();
  const name = username ?? "User";
  const next = theme === "dark" ? "light" : "dark";

  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button
          variant="ghost"
          size="icon"
          className="rounded-full p-0 hover:ring-2 hover:ring-border data-[state=open]:ring-2 data-[state=open]:ring-primary/60"
          aria-label={`Account menu for ${name}`}
        >
          <Avatar name={name} />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" sideOffset={8} className="w-72 max-w-[calc(100vw-2rem)] rounded-xl p-2">
        <div className="flex flex-col items-center rounded-lg bg-muted px-4 pb-4 pt-5 text-center">
          <Avatar name={name} className="size-14 text-lg ring-4 ring-popover" />
          <p className="mt-3 max-w-full truncate text-base font-semibold text-foreground">{name}</p>
          {role ? (
            <Badge tone={role === "admin" ? "ok" : "neutral"} className="mt-2 capitalize">
              {role}
            </Badge>
          ) : null}
        </div>
        <div className="mt-2 flex flex-col gap-0.5">
          {role === "admin" ? (
            <DropdownMenuItem onSelect={() => navigate("/users")}>
              <Users className="size-4 text-muted-foreground" aria-hidden="true" />
              Manage users
            </DropdownMenuItem>
          ) : null}
          {role === "admin" ? (
            <DropdownMenuItem onSelect={() => navigate("/audit")}>
              <ScrollText className="size-4 text-muted-foreground" aria-hidden="true" />
              Audit log
            </DropdownMenuItem>
          ) : null}
          <DropdownMenuItem onSelect={() => navigate("/account")}>
            <KeyRound className="size-4 text-muted-foreground" aria-hidden="true" />
            Change password
          </DropdownMenuItem>
          <DropdownMenuItem
            // Stay open so the new theme shows in place.
            onSelect={(event) => {
              event.preventDefault();
              toggle();
            }}
          >
            {next === "light" ? (
              <Sun className="size-4 text-muted-foreground" aria-hidden="true" />
            ) : (
              <Moon className="size-4 text-muted-foreground" aria-hidden="true" />
            )}
            Switch to {next} theme
          </DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuItem
            onSelect={() => {
              // The token is passed along because signOut drops it at once.
              void recordLogout(token);
              qc.clear();
              signOut();
              navigate("/login");
            }}
            className="text-danger focus:bg-danger/10 focus:text-danger"
          >
            <LogOut className="size-4" aria-hidden="true" />
            Log out
          </DropdownMenuItem>
        </div>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/** Sidebar from `lg` up, a slide-in sheet below it; the account lives in the header. */
export function AppShell() {
  const [menuOpen, setMenuOpen] = useState(false);
  useEffect(preloadPages, []);

  return (
    <div className="min-h-dvh bg-background">
      <a
        href="#main"
        className="sr-only focus:not-sr-only focus:absolute focus:left-4 focus:top-4 focus:z-50 focus:rounded focus:bg-primary focus:px-3 focus:py-2 focus:text-primary-foreground"
      >
        Skip to content
      </a>

      <aside className="fixed inset-y-0 left-0 z-40 hidden w-64 flex-col border-r border-border bg-card lg:flex">
        <Brand />
        <NavItems />
        <Footer />
      </aside>

      <div className="lg:pl-64">
        <header className="sticky top-0 z-30 flex min-h-[calc(4rem+env(safe-area-inset-top))] items-center justify-between gap-3 border-b border-border bg-background px-4 pt-[env(safe-area-inset-top)] sm:px-6">
          <div className="flex items-center gap-2">
            <Sheet open={menuOpen} onOpenChange={setMenuOpen}>
              <SheetTrigger asChild>
                <Button variant="ghost" size="icon" className="lg:hidden" aria-label="Open menu">
                  <Menu className="size-5" />
                </Button>
              </SheetTrigger>
              <SheetContent>
                <SheetTitle className="sr-only">Navigation</SheetTitle>
                <Brand />
                <NavItems onNavigate={() => setMenuOpen(false)} />
                <Footer />
              </SheetContent>
            </Sheet>
            <span className="text-sm font-semibold text-foreground lg:hidden">Registry Manager</span>
          </div>
          <UserMenu />
        </header>

        <main id="main" className="mx-auto w-full max-w-7xl px-4 py-6 sm:px-6 lg:px-8">
          <Suspense fallback={<PageSkeleton />}>
            <Outlet />
          </Suspense>
        </main>
      </div>
    </div>
  );
}
