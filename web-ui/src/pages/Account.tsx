import { useState, type FormEvent } from "react";
import { toast } from "sonner";
import { api, apiErrorMessage } from "../api/client";
import { useMe } from "../api/queries";
import { PageHeader } from "../components/PageHeader";
import { Button } from "../components/ui/button";
import { Card } from "../components/ui/card";
import { Input } from "../components/ui/input";
import { Field } from "../components/ui/label";
import { useAuth } from "../store/auth";

export default function Account() {
  const { username, role } = useAuth();
  const me = useMe();
  const forced = me.data?.must_change_password === true;
  const [current, setCurrent] = useState("");
  const [next, setNext] = useState("");
  const [pending, setPending] = useState(false);

  async function submit(e: FormEvent) {
    e.preventDefault();
    setPending(true);
    try {
      await api.put("/api/me/password", { current_password: current, new_password: next });
      toast.success("Password changed");
      setCurrent("");
      setNext("");
      void me.refetch();
    } catch (err) {
      toast.error(apiErrorMessage(err, "Could not change the password"));
    } finally {
      setPending(false);
    }
  }

  return (
    <>
      <PageHeader title="Account" description={`Signed in as ${username ?? "?"} (${role ?? "?"})`} />
      <Card className="max-w-md p-6">
        <form onSubmit={submit} className="grid gap-4">
          <h2 className="font-medium">Change password</h2>
          {forced ? (
            <p role="alert" className="rounded border border-warning/40 bg-warning/10 p-3 text-sm">
              This account is still on the seeded default password. Set a new one before doing anything else.
            </p>
          ) : null}
          <Field label="Current password" htmlFor="current">
            <Input id="current" type="password" autoComplete="current-password" value={current} onChange={(e) => setCurrent(e.target.value)} required />
          </Field>
          <Field label="New password" htmlFor="new" hint="At least 8 characters.">
            <Input id="new" type="password" autoComplete="new-password" minLength={8} value={next} onChange={(e) => setNext(e.target.value)} required />
          </Field>
          <Button type="submit" disabled={pending} className="justify-self-start">
            Save
          </Button>
        </form>
      </Card>
    </>
  );
}
