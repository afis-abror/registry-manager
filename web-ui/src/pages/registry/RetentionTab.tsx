import { PauseCircle, Play, PlayCircle, Plus, Trash2 } from "lucide-react";
import { useState, type FormEvent } from "react";
import { toast } from "sonner";
import { apiErrorMessage } from "../../api/client";
import { useRetentionMutations, useRetentionRules } from "../../api/queries";
import type { RetentionExecution, RetentionRule, Selector } from "../../api/types";
import { ActionItem, ActionSeparator, ActionsMenu } from "../../components/ActionsMenu";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Empty, ErrorState } from "../../components/States";
import { ListRowsSkeleton } from "../../components/ui/skeleton";
import { Badge } from "../../components/ui/badge";
import { Button } from "../../components/ui/button";
import { Card } from "../../components/ui/card";
import { Input } from "../../components/ui/input";
import { SearchSelect } from "../../components/ui/search-select";
import { Field } from "../../components/ui/label";
import { Switch } from "../../components/ui/switch";
import { describeTemplate, formatTime } from "../../lib/format";
import { useCan } from "../../hooks/useCan";

// Harbor's rule templates, which Vultr's registry is built on.
const TEMPLATES = [
  { value: "latestPushedK", label: "Keep the N most recently pushed", needsCount: true },
  { value: "latestPulledN", label: "Keep the N most recently pulled", needsCount: true },
  { value: "nDaysSinceLastPush", label: "Keep anything pushed in the last N days", needsCount: true },
  { value: "nDaysSinceLastPull", label: "Keep anything pulled in the last N days", needsCount: true },
  { value: "always", label: "Keep everything that matches", needsCount: false },
];

function selectorText(list: Selector[], fallback: string): string {
  if (list.length === 0) return fallback;
  return list.map((s) => `${s.decoration.toLowerCase().includes("exclude") ? "not " : ""}${s.pattern}`).join(", ");
}

function RuleRow({ rule, pid, rid }: { rule: RetentionRule; pid: string; rid: string }) {
  const { toggle, remove } = useRetentionMutations(pid, rid);
  const can = useCan(pid, rid);
  const [deleting, setDeleting] = useState(false);
  return (
    <li className="flex flex-wrap items-center gap-3 px-4 py-3">
      <div className="min-w-0 flex-1">
        <p className="font-medium">{describeTemplate(rule.template, rule.param)}</p>
        <p className="text-xs text-muted-foreground">
          Repositories: <code className="font-mono">{selectorText(rule.repositories, "**")}</code> · Tags:{" "}
          <code className="font-mono">{selectorText(rule.tags, "**")}</code>
        </p>
      </div>
      {rule.disabled ? <Badge tone="neutral">Paused</Badge> : <Badge tone="ok">Active</Badge>}
      <ActionsMenu label="Rule actions">
        <ActionItem
          icon={rule.disabled ? <PlayCircle /> : <PauseCircle />}
          allowed={can.write}
          disabled={toggle.isPending}
          onSelect={() =>
            toggle.mutate(
              { id: rule.id, disabled: !rule.disabled },
              {
                onSuccess: () => toast.success(rule.disabled ? "Rule resumed" : "Rule paused"),
                onError: (err) => toast.error(apiErrorMessage(err, "Could not update the rule")),
              },
            )
          }
        >
          {rule.disabled ? "Resume" : "Pause"}
        </ActionItem>
        <ActionSeparator />
        <ActionItem icon={<Trash2 />} allowed={can.delete} destructive onSelect={() => setDeleting(true)}>
          Delete
        </ActionItem>
      </ActionsMenu>
      <ConfirmDialog
        open={deleting}
        onOpenChange={setDeleting}
        title="Delete retention rule?"
        description={<p>{describeTemplate(rule.template, rule.param)}. Images it protected may be removed by the next run.</p>}
        confirmLabel="Delete rule"
        pending={remove.isPending}
        onConfirm={() =>
          remove.mutate(rule.id, {
            onSuccess: () => setDeleting(false),
            onError: (err) => toast.error(apiErrorMessage(err, "Could not delete the rule")),
          })
        }
      />
    </li>
  );
}

function AddRule({ pid, rid, onDone }: { pid: string; rid: string; onDone: () => void }) {
  const { create } = useRetentionMutations(pid, rid);
  const [template, setTemplate] = useState(TEMPLATES[0].value);
  const [count, setCount] = useState(10);
  const [repoMatch, setRepoMatch] = useState("**");
  const [tagMatch, setTagMatch] = useState("**");
  const [untagged, setUntagged] = useState(true);
  const needsCount = TEMPLATES.find((t) => t.value === template)?.needsCount ?? false;

  async function submit(e: FormEvent) {
    e.preventDefault();
    try {
      await create.mutateAsync({
        rule_type: template,
        count: needsCount ? count : undefined,
        repository_action: "matches",
        repository_match: repoMatch,
        tag_action: "matches",
        tag_match: tagMatch,
        untagged,
      });
      toast.success("Rule added");
      onDone();
    } catch (err) {
      toast.error(apiErrorMessage(err, "Could not add the rule"));
    }
  }

  return (
    <form onSubmit={submit} className="grid gap-4 border-t border-border p-4 sm:grid-cols-2">
      <Field label="Rule" htmlFor="rule-template">
        <SearchSelect
          id="rule-template"
          value={template}
          onValueChange={setTemplate}
          searchPlaceholder="Search rules..."
          options={TEMPLATES.map((t) => ({ value: t.value, label: t.label }))}
        />
      </Field>
      {needsCount ? (
        <Field label="N" htmlFor="rule-count">
          <Input id="rule-count" type="number" min={1} value={count} onChange={(e) => setCount(Number(e.target.value))} required />
        </Field>
      ) : (
        <div />
      )}
      <Field label="Repositories" htmlFor="rule-repo" hint="Glob; ** matches all.">
        <Input id="rule-repo" value={repoMatch} onChange={(e) => setRepoMatch(e.target.value)} required className="font-mono" />
      </Field>
      <Field label="Tags" htmlFor="rule-tag" hint="Glob, such as v* or release-*.">
        <Input id="rule-tag" value={tagMatch} onChange={(e) => setTagMatch(e.target.value)} required className="font-mono" />
      </Field>
      <label className="flex items-center gap-3 text-sm sm:col-span-2">
        <Switch checked={untagged} onCheckedChange={setUntagged} aria-label="Include untagged artifacts" />
        Include untagged artifacts
      </label>
      <div className="flex gap-2 sm:col-span-2">
        <Button type="submit" disabled={create.isPending}>
          Add rule
        </Button>
        <Button variant="outline" onClick={onDone}>
          Cancel
        </Button>
      </div>
    </form>
  );
}

export function RetentionTab({ pid, rid }: { pid: string; rid: string }) {
  const can = useCan(pid, rid);
  const rules = useRetentionRules(pid, rid);
  const { schedule, run } = useRetentionMutations(pid, rid);
  const [adding, setAdding] = useState(false);
  const [cron, setCron] = useState("");
  const [nextRun, setNextRun] = useState<string | null>(null);
  const [lastRun, setLastRun] = useState<RetentionExecution | null>(null);
  const [confirmReal, setConfirmReal] = useState(false);

  const execute = (dryRun: boolean) =>
    run.mutate(dryRun, {
      onSuccess: (exec) => {
        setLastRun(exec);
        setConfirmReal(false);
        toast.success(dryRun ? "Dry run started" : "Retention run started");
      },
      onError: (err) => toast.error(apiErrorMessage(err, "Could not start the run")),
    });

  return (
    <div className="grid gap-6">
      <Card>
        <div className="flex items-center justify-between gap-2 px-4 py-3">
          <div>
            <h2 className="font-medium">Rules</h2>
            <p className="text-xs text-muted-foreground">An artifact is kept when any rule keeps it; the rest are deleted on each run.</p>
          </div>
          {can.write && !adding ? (
            <Button size="sm" onClick={() => setAdding(true)}>
              <Plus /> Add rule
            </Button>
          ) : null}
        </div>
        {rules.isPending ? <ListRowsSkeleton label="Loading retention rules" /> : null}
        {rules.isError ? (
          <div className="p-4">
            <ErrorState error={rules.error} retry={() => rules.refetch()} providerId={pid} />
          </div>
        ) : null}
        {rules.data?.items.length === 0 && !adding ? (
          <div className="p-4">
            <Empty title="No retention rules">Without rules, retention runs delete nothing.</Empty>
          </div>
        ) : null}
        {rules.data?.items.length ? (
          <ul className="divide-y divide-border border-t border-border">
            {rules.data.items.map((r) => (
              <RuleRow key={r.id} rule={r} pid={pid} rid={rid} />
            ))}
          </ul>
        ) : null}
        {adding ? <AddRule pid={pid} rid={rid} onDone={() => setAdding(false)} /> : null}
      </Card>

      {can.write ? (
        <div className="grid gap-4 md:grid-cols-2">
          <Card className="grid content-start gap-3 p-4">
            <h2 className="font-medium">Schedule</h2>
            <form
              className="flex gap-2"
              onSubmit={(e) => {
                e.preventDefault();
                schedule.mutate(cron, {
                  onSuccess: (s) => {
                    setNextRun(s.next_scheduled_time);
                    toast.success("Schedule saved");
                  },
                  onError: (err) => toast.error(apiErrorMessage(err, "Could not save the schedule")),
                });
              }}
            >
              <Input value={cron} onChange={(e) => setCron(e.target.value)} placeholder="0 0 3 * * *" className="font-mono" aria-label="Cron expression" required />
              <Button type="submit" variant="outline" disabled={schedule.isPending}>
                Save
              </Button>
            </form>
            <p className="text-xs text-muted-foreground">
              Six-field cron with seconds first; <code className="font-mono">0 0 3 * * *</code> runs daily at 03:00 UTC.
              {nextRun ? ` Next run: ${formatTime(nextRun)}.` : ""}
            </p>
          </Card>
          <Card className="grid content-start gap-3 p-4">
            <h2 className="font-medium">Run now</h2>
            <p className="text-xs text-muted-foreground">A dry run reports what would be deleted without deleting it.</p>
            <div className="flex flex-wrap gap-2">
              <Button variant="outline" disabled={run.isPending} onClick={() => execute(true)}>
                <Play /> Dry run
              </Button>
              <Button
                variant="destructive"
                disabled={run.isPending || !can.delete}
                title={can.delete ? undefined : "Needs delete access"}
                onClick={() => setConfirmReal(true)}
              >
                Run and delete
              </Button>
            </div>
            {lastRun ? (
              <p className="text-xs text-muted-foreground">
                {lastRun.dry_run ? "Dry run" : "Run"} started {formatTime(lastRun.start_time)}
                {lastRun.trigger ? ` (${lastRun.trigger.toLowerCase()})` : ""}. Results appear in the Vultr portal.
              </p>
            ) : null}
          </Card>
        </div>
      ) : null}
      <ConfirmDialog
        open={confirmReal}
        onOpenChange={setConfirmReal}
        title="Run retention now?"
        description={<p>Artifacts that no rule keeps are deleted. Run a dry run first if you have not checked the rules.</p>}
        confirmLabel="Run and delete"
        pending={run.isPending}
        onConfirm={() => execute(false)}
      />
    </div>
  );
}
