import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { Link, useNavigate, useSearchParams } from "react-router-dom";
import { api, apiErrorMessage } from "../api/client";
import { keys } from "../api/queries";
import type { Provider } from "../api/types";
import { Loading } from "../components/States";
import { Card } from "../components/ui/card";

/** Problems visible in the callback URL itself, before calling the server. */
function urlError(params: URLSearchParams): string | null {
  const denied = params.get("error");
  if (denied) return params.get("error_description") ?? `Vultr returned "${denied}"`;
  if (!params.get("code") || !params.get("state")) return "The callback URL has no code or state.";
  return null;
}

export default function OAuthCallback() {
  const [params] = useSearchParams();
  const navigate = useNavigate();
  const qc = useQueryClient();
  const [serverError, setServerError] = useState<string | null>(null);
  const sent = useRef(false);
  const error = urlError(params) ?? serverError;

  useEffect(() => {
    // StrictMode runs effects twice; the state is single use on the server.
    if (sent.current || urlError(params)) return;
    sent.current = true;
    api
      .post<Provider>("/api/oauth/callback", { code: params.get("code"), state: params.get("state") })
      .then(({ data }) => {
        void qc.invalidateQueries({ queryKey: keys.providers });
        navigate(`/providers/${data.id}`, { replace: true });
      })
      .catch((err) => setServerError(apiErrorMessage(err, "Could not finish the OAuth2 login")));
  }, [params, navigate, qc]);

  return (
    <div className="grid min-h-[60dvh] place-items-center">
      <Card className="w-full max-w-md p-6">
        {error ? (
          <div role="alert" className="grid gap-3">
            <h1 className="font-semibold">OAuth2 login failed</h1>
            <p className="text-sm text-muted-foreground">{error}</p>
            <Link to="/providers" className="text-sm text-primary hover:underline">
              Back to providers
            </Link>
          </div>
        ) : (
          <Loading label="Finishing the Vultr login" />
        )}
      </Card>
    </div>
  );
}
