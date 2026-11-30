import { useState, type FormEvent } from "react";
import { useNavigate } from "react-router-dom";
import { toast } from "sonner";
import { apiErrorMessage } from "../api/client";
import { useCreateRegistry, useRegionsAndPlans } from "../api/queries";
import { Button } from "../components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "../components/ui/dialog";
import { Input } from "../components/ui/input";
import { SearchSelect } from "../components/ui/search-select";
import { Field } from "../components/ui/label";
import { Switch } from "../components/ui/switch";

export function CreateRegistryDialog({ pid, open, onOpenChange }: { pid: string; open: boolean; onOpenChange: (open: boolean) => void }) {
  const navigate = useNavigate();
  const { regions, plans } = useRegionsAndPlans(pid, open);
  const create = useCreateRegistry(pid);
  const [name, setName] = useState("");
  const [region, setRegion] = useState("");
  const [plan, setPlan] = useState("");
  const [isPublic, setPublic] = useState(false);
  const regionValue = region || regions.data?.[0]?.code || "";
  const planValue = plan || plans.data?.[0]?.id || "";
  const validName = /^[a-z0-9]+$/.test(name);

  async function submit(e: FormEvent) {
    e.preventDefault();
    try {
      const created = await create.mutateAsync({ name, region: regionValue, plan: planValue, public: isPublic });
      toast.success(`Registry ${created.name} created`);
      onOpenChange(false);
      navigate(`/providers/${pid}/registries/${created.id}`);
    } catch (err) {
      toast.error(apiErrorMessage(err, "Could not create the registry"));
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Create registry</DialogTitle>
          <DialogDescription>Vultr bills the plan monthly from the moment the registry exists.</DialogDescription>
        </DialogHeader>
        <form onSubmit={submit} className="grid gap-4">
          <Field label="Name" htmlFor="reg-name" hint="Lowercase letters and digits. It becomes part of every image name.">
            <Input
              id="reg-name"
              value={name}
              onChange={(e) => setName(e.target.value.toLowerCase())}
              aria-invalid={name.length > 0 && !validName}
              required
              autoComplete="off"
            />
          </Field>
          <Field label="Region" htmlFor="reg-region">
            <SearchSelect
              id="reg-region"
              value={regionValue}
              onValueChange={setRegion}
              disabled={!regions.data}
              placeholder="Select a region"
              searchPlaceholder="Search regions..."
              options={(regions.data ?? []).map((r) => ({
                value: r.code,
                label: `${r.label}${r.country ? ` (${r.country})` : ""} · ${r.code}`,
                keywords: r.country ?? undefined,
              }))}
            />
          </Field>
          <Field label="Plan" htmlFor="reg-plan">
            <SearchSelect
              id="reg-plan"
              value={planValue}
              onValueChange={setPlan}
              disabled={!plans.data}
              placeholder="Select a plan"
              searchPlaceholder="Search plans..."
              options={(plans.data ?? []).map((p) => ({
                value: p.id,
                label: `${p.name} · ${p.max_storage_mb >= 1000 ? `${p.max_storage_mb / 1000} GB` : `${p.max_storage_mb} MB`} · $${p.monthly_price}/mo`,
              }))}
            />
          </Field>
          <label className="flex items-center justify-between gap-4 text-sm">
            <span>
              <span className="font-medium">Public</span>
              <span className="block text-xs text-muted-foreground">Anyone can pull without logging in.</span>
            </span>
            <Switch checked={isPublic} onCheckedChange={setPublic} aria-label="Public registry" />
          </label>
          {regions.isError || plans.isError ? (
            <p role="alert" className="text-sm text-danger">
              {apiErrorMessage(regions.error ?? plans.error, "Could not load regions and plans")}
            </p>
          ) : null}
          <DialogFooter>
            <Button variant="outline" onClick={() => onOpenChange(false)}>
              Cancel
            </Button>
            <Button type="submit" disabled={!validName || !regionValue || !planValue || create.isPending}>
              {create.isPending ? "Creating…" : "Create registry"}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
