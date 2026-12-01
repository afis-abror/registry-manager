import { useQueryClient } from "@tanstack/react-query";
import { Boxes } from "lucide-react";
import { useState, type FormEvent } from "react";
import { Navigate, useLocation, useNavigate } from "react-router-dom";
import { api, apiErrorMessage } from "../api/client";
import { Button } from "../components/ui/button";
import { Card } from "../components/ui/card";
import { Input } from "../components/ui/input";
import { Field } from "../components/ui/label";
import { useAuth } from "../store/auth";

export default function Login() {
  const { token, signIn } = useAuth();
  const qc = useQueryClient();
  const navigate = useNavigate();
  const from = (useLocation().state as { from?: string } | null)?.from ?? "/providers";
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [pending, setPending] = useState(false);

  if (token) return <Navigate to={from} replace />;

  async function submit(e: FormEvent) {
    e.preventDefault();
    setPending(true);
    setError(null);
    try {
      const { data } = await api.post<{ token: string; must_change_password?: boolean }>("/auth/login", { username, password });
      // Nothing cached for a previous account may show for this one.
      qc.clear();
      signIn(data.token);
      navigate(data.must_change_password ? "/account" : from, { replace: true });
    } catch (err) {
      setError(apiErrorMessage(err, "Sign-in failed"));
    } finally {
      setPending(false);
    }
  }

  return (
    <div className="grid min-h-dvh place-items-center p-4">
      <Card className="w-full max-w-sm p-6">
        <div className="mb-6 flex items-center gap-2">
          <Boxes className="size-6 text-primary" />
          <h1 className="text-lg font-semibold">Registry Manager</h1>
        </div>
        <form onSubmit={submit} className="grid gap-4">
          <Field label="Username" htmlFor="username">
            <Input id="username" autoComplete="username" value={username} onChange={(e) => setUsername(e.target.value)} required />
          </Field>
          <Field label="Password" htmlFor="password">
            <Input id="password" type="password" autoComplete="current-password" value={password} onChange={(e) => setPassword(e.target.value)} required />
          </Field>
          {error ? (
            <p role="alert" className="text-sm text-danger">
              {error}
            </p>
          ) : null}
          <Button type="submit" disabled={pending}>
            {pending ? "Signing in…" : "Sign in"}
          </Button>
        </form>
      </Card>
    </div>
  );
}
