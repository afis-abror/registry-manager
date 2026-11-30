import { AlertTriangle, Loader2 } from "lucide-react";
import type { ReactNode } from "react";
import { Link } from "react-router-dom";
import { apiErrorCode, apiErrorMessage } from "../api/client";
import { Button } from "./ui/button";

export function Loading({ label = "Loading" }: { label?: string }) {
  return (
    <div className="flex items-center gap-2 py-10 text-sm text-muted-foreground" role="status">
      <Loader2 className="size-4 animate-spin" /> {label}
    </div>
  );
}

export function ErrorState({ error, retry, providerId }: { error: unknown; retry?: () => void; providerId?: string }) {
  const code = apiErrorCode(error);
  return (
    <div role="alert" className="content-enter flex flex-col items-start gap-3 rounded-lg border border-danger/40 bg-danger/5 p-4 text-sm">
      <div className="flex items-center gap-2 font-medium text-danger">
        <AlertTriangle className="size-4" /> {apiErrorMessage(error, "Request failed")}
      </div>
      {code === "provider_unauthorized" ? (
        <p className="text-muted-foreground">
          The provider rejected the stored credentials.{" "}
          {providerId ? (
            <Link to="/providers" className="text-primary hover:underline">
              Update them on the Providers page.
            </Link>
          ) : null}
        </p>
      ) : null}
      {code === "conflict" && providerId ? (
        <Link to="/providers" className="text-primary hover:underline">
          Go to Providers to connect it.
        </Link>
      ) : null}
      {retry ? (
        <Button variant="outline" size="sm" onClick={retry}>
          Try again
        </Button>
      ) : null}
    </div>
  );
}

export function Empty({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="content-enter grid place-items-center gap-2 rounded-lg border border-dashed border-border px-6 py-12 text-center">
      <p className="font-medium">{title}</p>
      {children ? <div className="max-w-md text-sm text-muted-foreground">{children}</div> : null}
    </div>
  );
}
