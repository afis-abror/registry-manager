import { Copy, PauseCircle, PlayCircle, Trash2 } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { apiErrorMessage } from "../../api/client";
import { useDeleteRobot, useRobots, useUpdateRobot } from "../../api/queries";
import type { Robot } from "../../api/types";
import { ActionItem, ActionSeparator, ActionsMenu } from "../../components/ActionsMenu";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Empty, ErrorState } from "../../components/States";
import { TableSkeleton } from "../../components/ui/skeleton";
import { Badge } from "../../components/ui/badge";
import { Card } from "../../components/ui/card";
import { Table, Td, Th, Tr } from "../../components/ui/table";
import { useCan } from "../../hooks/useCan";
import { copyToClipboard } from "../../lib/actions";
import { formatTime } from "../../lib/format";

function lifetime(days: number): string {
  if (days < 0) return "Never expires";
  return `${days} day${days === 1 ? "" : "s"}`;
}

export function RobotsTab({ pid, rid }: { pid: string; rid: string }) {
  const can = useCan(pid, rid);
  const robots = useRobots(pid, rid);
  const update = useUpdateRobot(pid, rid);
  const remove = useDeleteRobot(pid, rid);
  const [target, setTarget] = useState<Robot | null>(null);

  if (robots.isPending) return <TableSkeleton rows={3} columns={5} label="Loading robot accounts" />;
  if (robots.isError) return <ErrorState error={robots.error} retry={() => robots.refetch()} providerId={pid} />;
  if (robots.data.items.length === 0)
    return <Empty title="No robot accounts">Vultr creates robot accounts from its own portal; they show up here to review, pause, or remove.</Empty>;

  return (
    <>
      <Card>
        <Table>
          <thead>
            <tr>
              <Th>Robot</Th>
              <Th className="hidden md:table-cell">Access</Th>
              <Th className="hidden sm:table-cell">Lifetime</Th>
              <Th className="hidden lg:table-cell">Created</Th>
              <Th>Status</Th>
              <Th className="w-0">
                <span className="sr-only">Actions</span>
              </Th>
            </tr>
          </thead>
          <tbody>
            {robots.data.items.map((r) => (
              <Tr key={r.name}>
                <Td>
                  <code className="font-mono text-xs">{r.name}</code>
                  {r.description ? <p className="mt-0.5 text-xs text-muted-foreground">{r.description}</p> : null}
                </Td>
                <Td className="hidden md:table-cell">
                  <div className="flex flex-wrap gap-1">
                    {r.permissions.flatMap((p) => p.access).map((a) => (
                      <Badge key={a} tone="outline">
                        {a}
                      </Badge>
                    ))}
                  </div>
                </Td>
                <Td className="hidden whitespace-nowrap sm:table-cell">{lifetime(r.duration)}</Td>
                <Td className="hidden whitespace-nowrap text-muted-foreground lg:table-cell">{formatTime(r.created_at)}</Td>
                <Td>{r.disabled ? <Badge tone="neutral">Disabled</Badge> : <Badge tone="ok">Enabled</Badge>}</Td>
                <Td className="py-1">
                  <ActionsMenu label={`Actions for ${r.name}`}>
                    <ActionItem icon={<Copy />} onSelect={() => copyToClipboard(r.name, "Robot name")}>
                      Copy name
                    </ActionItem>
                    <ActionItem
                      icon={r.disabled ? <PlayCircle /> : <PauseCircle />}
                      allowed={can.write}
                      disabled={update.isPending}
                      onSelect={() =>
                        update.mutate(
                          { name: r.name, disabled: !r.disabled },
                          {
                            onSuccess: () => toast.success(r.disabled ? "Robot enabled" : "Robot disabled"),
                            onError: (err) => toast.error(apiErrorMessage(err, "Could not update the robot")),
                          },
                        )
                      }
                    >
                      {r.disabled ? "Enable" : "Disable"}
                    </ActionItem>
                    <ActionSeparator />
                    <ActionItem icon={<Trash2 />} allowed={can.delete} destructive onSelect={() => setTarget(r)}>
                      Delete
                    </ActionItem>
                  </ActionsMenu>
                </Td>
              </Tr>
            ))}
          </tbody>
        </Table>
      </Card>
      <ConfirmDialog
        open={target != null}
        onOpenChange={(open) => !open && setTarget(null)}
        title="Delete robot account?"
        description={<p>Anything that logs in as <code className="font-mono">{target?.name}</code> stops working right away.</p>}
        confirmLabel="Delete robot"
        pending={remove.isPending}
        onConfirm={() =>
          target &&
          remove.mutate(target.name, {
            onSuccess: () => {
              toast.success("Robot deleted");
              setTarget(null);
            },
            onError: (err) => toast.error(apiErrorMessage(err, "Could not delete the robot")),
          })
        }
      />
    </>
  );
}
