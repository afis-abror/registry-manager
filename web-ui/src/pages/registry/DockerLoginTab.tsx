import { Eye, EyeOff, KeyRound } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { apiErrorMessage } from "../../api/client";
import { useDockerCredentials } from "../../api/queries";
import { CopyButton } from "../../components/CopyButton";
import { Button } from "../../components/ui/button";
import { Card } from "../../components/ui/card";
import { SearchSelect } from "../../components/ui/search-select";
import { Field } from "../../components/ui/label";
import { Switch } from "../../components/ui/switch";
import { loginFromConfig, shellQuote, type Login } from "../../lib/docker";
import { useCan } from "../../hooks/useCan";

const EXPIRY = [
  { label: "1 hour", seconds: 3600 },
  { label: "1 day", seconds: 86_400 },
  { label: "7 days", seconds: 604_800 },
  { label: "30 days", seconds: 2_592_000 },
];

export function DockerLoginTab({ pid, rid }: { pid: string; rid: string }) {
  const can = useCan(pid, rid);
  const issue = useDockerCredentials(pid, rid);
  const [expiry, setExpiry] = useState(EXPIRY[1].seconds);
  const [readWrite, setReadWrite] = useState(false);
  const [login, setLogin] = useState<Login | null>(null);
  const [reveal, setReveal] = useState(false);

  if (!can.write) return <p className="text-sm text-muted-foreground">Issuing registry credentials needs write access to this registry.</p>;

  const command = login ? `echo ${shellQuote(login.password)} | docker login ${login.host} -u ${shellQuote(login.username)} --password-stdin` : "";
  const shown = login ? command.replace(shellQuote(login.password), reveal ? shellQuote(login.password) : "'••••••••'") : "";

  return (
    <Card className="grid max-w-2xl gap-4 p-5">
      <div>
        <h2 className="font-medium">Docker login credentials</h2>
        <p className="text-sm text-muted-foreground">Short-lived credentials for CI or a workstation. They are shown once and not stored here.</p>
      </div>
      <div className="grid gap-4 sm:grid-cols-2">
        <Field label="Expires after" htmlFor="docker-expiry">
          <SearchSelect
            id="docker-expiry"
            value={String(expiry)}
            onValueChange={(v) => setExpiry(Number(v))}
            searchPlaceholder="Search..."
            options={EXPIRY.map((o) => ({ value: String(o.seconds), label: o.label }))}
          />
        </Field>
        <label className="flex items-center gap-3 self-end pb-2 text-sm">
          <Switch checked={readWrite} onCheckedChange={setReadWrite} aria-label="Allow push" />
          Allow push (read and write)
        </label>
      </div>
      <Button
        className="justify-self-start"
        disabled={issue.isPending}
        onClick={() =>
          issue.mutate(
            { expiry_seconds: expiry, read_write: readWrite },
            {
              onSuccess: (config) => {
                const parsed = loginFromConfig(config);
                setReveal(false);
                setLogin(parsed);
                if (!parsed) toast.error("Vultr returned credentials in an unexpected format");
              },
              onError: (err) => toast.error(apiErrorMessage(err, "Could not issue credentials")),
            },
          )
        }
      >
        <KeyRound /> Generate
      </Button>
      {login ? (
        <div className="grid gap-2">
          <div className="flex items-start gap-1 rounded-md bg-muted p-3">
            <code className="min-w-0 flex-1 break-all font-mono text-xs">{shown}</code>
            <Button variant="ghost" size="icon" aria-label={reveal ? "Hide password" : "Show password"} onClick={() => setReveal((r) => !r)}>
              {reveal ? <EyeOff /> : <Eye />}
            </Button>
            <CopyButton value={command} label="Copy login command" />
          </div>
          <p className="text-xs text-muted-foreground">
            User <code className="font-mono">{login.username}</code> on <code className="font-mono">{login.host}</code>,{" "}
            {readWrite ? "pull and push" : "pull only"}.
          </p>
        </div>
      ) : null}
    </Card>
  );
}
