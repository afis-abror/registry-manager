import { KeyRound, Plus, ShieldCheck, ShieldOff, SlidersHorizontal, Trash2 } from "lucide-react";
import { useState, type FormEvent } from "react";
import { toast } from "sonner";
import { apiErrorMessage } from "../api/client";
import { useCreateUser, useDeleteUser, useUpdateUser, useUsers } from "../api/queries";
import type { Role, UserView } from "../api/types";
import { ActionItem, ActionSeparator, ActionsMenu } from "../components/ActionsMenu";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { PageHeader } from "../components/PageHeader";
import { Empty, ErrorState } from "../components/States";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Card } from "../components/ui/card";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "../components/ui/dialog";
import { Input } from "../components/ui/input";
import { Field } from "../components/ui/label";
import { Segmented } from "../components/ui/segmented";
import { TableSkeleton } from "../components/ui/skeleton";
import { Table, Td, Th, Tr } from "../components/ui/table";
import { useAuth } from "../store/auth";
import { AccessDialog } from "./users/AccessDialog";

const ROLES = [
  { value: "user" as const, label: "User" },
  { value: "admin" as const, label: "Admin" },
];

function AddUserDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
  const create = useCreateUser();
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [role, setRole] = useState<Role>("user");

  async function submit(e: FormEvent) {
    e.preventDefault();
    try {
      await create.mutateAsync({ username, password, role });
      toast.success(role === "user" ? `${username} added; give them access next` : `${username} added`);
      onOpenChange(false);
    } catch (err) {
      toast.error(apiErrorMessage(err, "Could not add the user"));
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Add user</DialogTitle>
          <DialogDescription>A new user sees nothing until you give them access.</DialogDescription>
        </DialogHeader>
        <form onSubmit={submit} className="grid gap-4">
          <Field label="Username" htmlFor="new-username">
            <Input id="new-username" value={username} onChange={(e) => setUsername(e.target.value)} autoComplete="off" required />
          </Field>
          <Field label="Password" htmlFor="new-password" hint="At least 8 characters. They can change it on the Account page.">
            <Input id="new-password" type="password" minLength={8} value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="new-password" required />
          </Field>
          <Field label="Role" htmlFor="new-role">
            <Segmented id="new-role" aria-label="Role" value={role} onValueChange={setRole} options={ROLES} />
          </Field>
          <DialogFooter>
            <Button variant="outline" onClick={() => onOpenChange(false)}>
              Cancel
            </Button>
            <Button type="submit" disabled={create.isPending}>
              {create.isPending ? "Adding…" : "Add user"}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function ResetPasswordDialog({ user, onOpenChange }: { user: UserView | null; onOpenChange: (open: boolean) => void }) {
  const update = useUpdateUser();
  const [password, setPassword] = useState("");

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (!user) return;
    try {
      await update.mutateAsync({ id: user.id, password });
      toast.success(`Password for ${user.username} reset`);
      setPassword("");
      onOpenChange(false);
    } catch (err) {
      toast.error(apiErrorMessage(err, "Could not reset the password"));
    }
  }

  return (
    <Dialog open={user != null} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Reset password for {user?.username}</DialogTitle>
          <DialogDescription>Tell them the new password; they can change it on the Account page.</DialogDescription>
        </DialogHeader>
        <form onSubmit={submit} className="grid gap-4">
          <Field label="New password" htmlFor="reset-password" hint="At least 8 characters.">
            <Input id="reset-password" type="password" minLength={8} value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="new-password" required />
          </Field>
          <DialogFooter>
            <Button variant="outline" onClick={() => onOpenChange(false)}>
              Cancel
            </Button>
            <Button type="submit" disabled={update.isPending}>
              Reset password
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function accessText(u: UserView): string {
  if (u.role === "admin") return "Everything";
  if (u.grants === 0) return "No access";
  return `${u.grants} ${u.grants === 1 ? "grant" : "grants"}`;
}

export default function Users() {
  const users = useUsers();
  const me = useAuth((s) => s.username);
  const update = useUpdateUser();
  const remove = useDeleteUser();
  const [adding, setAdding] = useState(false);
  const [access, setAccess] = useState<UserView | null>(null);
  const [resetting, setResetting] = useState<UserView | null>(null);
  const [deleting, setDeleting] = useState<UserView | null>(null);

  const setRole = (u: UserView, role: Role) =>
    update.mutate(
      { id: u.id, role },
      {
        onSuccess: () => toast.success(`${u.username} is now ${role === "admin" ? "an admin" : "a user"}`),
        onError: (err) => toast.error(apiErrorMessage(err, "Could not change the role")),
      },
    );

  return (
    <>
      <PageHeader
        title="Users"
        description="Admins can do everything. Users see only the providers and registries you give them access to."
        actions={
          <Button onClick={() => setAdding(true)}>
            <Plus /> Add user
          </Button>
        }
      />
      {users.isPending ? <TableSkeleton rows={3} columns={4} label="Loading users" /> : null}
      {users.isError ? <ErrorState error={users.error} retry={() => users.refetch()} /> : null}
      {users.data?.length === 0 ? <Empty title="No users" /> : null}
      {users.data?.length ? (
        <Card>
          <Table>
            <thead>
              <tr>
                <Th>User</Th>
                <Th>Role</Th>
                <Th className="hidden sm:table-cell">Access</Th>
                <Th className="hidden md:table-cell">Added</Th>
                <Th className="w-0">
                  <span className="sr-only">Actions</span>
                </Th>
              </tr>
            </thead>
            <tbody>
              {users.data.map((u) => {
                const self = u.username === me;
                return (
                  <Tr key={u.id}>
                    <Td className="font-medium">
                      {u.username}
                      {self ? <span className="ml-2 text-xs font-normal text-muted-foreground">(you)</span> : null}
                    </Td>
                    <Td>{u.role === "admin" ? <Badge tone="ok">Admin</Badge> : <Badge tone="neutral">User</Badge>}</Td>
                    <Td className="hidden text-muted-foreground sm:table-cell">{accessText(u)}</Td>
                    <Td className="hidden whitespace-nowrap text-muted-foreground md:table-cell">
                      {new Date(u.created_at).toLocaleDateString(undefined, { dateStyle: "medium" })}
                    </Td>
                    <Td className="py-1">
                      <ActionsMenu label={`Actions for ${u.username}`}>
                        <ActionItem
                          icon={<SlidersHorizontal />}
                          disabled={u.role === "admin"}
                          reason="Admins already have access to everything"
                          onSelect={() => setAccess(u)}
                        >
                          Edit access
                        </ActionItem>
                        {u.role === "admin" ? (
                          <ActionItem icon={<ShieldOff />} disabled={self} reason="You cannot demote yourself" onSelect={() => setRole(u, "user")}>
                            Make user
                          </ActionItem>
                        ) : (
                          <ActionItem icon={<ShieldCheck />} onSelect={() => setRole(u, "admin")}>
                            Make admin
                          </ActionItem>
                        )}
                        <ActionItem icon={<KeyRound />} onSelect={() => setResetting(u)}>
                          Reset password
                        </ActionItem>
                        <ActionSeparator />
                        <ActionItem icon={<Trash2 />} destructive disabled={self} reason="You cannot delete your own account" onSelect={() => setDeleting(u)}>
                          Delete
                        </ActionItem>
                      </ActionsMenu>
                    </Td>
                  </Tr>
                );
              })}
            </tbody>
          </Table>
        </Card>
      ) : null}
      {adding ? <AddUserDialog open onOpenChange={setAdding} /> : null}
      <AccessDialog user={access} onOpenChange={(open) => !open && setAccess(null)} />
      <ResetPasswordDialog user={resetting} onOpenChange={(open) => !open && setResetting(null)} />
      <ConfirmDialog
        open={deleting != null}
        onOpenChange={(open) => !open && setDeleting(null)}
        title={`Delete ${deleting?.username ?? ""}?`}
        description={<p>They can no longer sign in, and their access is removed. Providers and registries are not touched.</p>}
        confirmLabel="Delete user"
        pending={remove.isPending}
        onConfirm={() =>
          deleting &&
          remove.mutate(deleting.id, {
            onSuccess: () => {
              toast.success(`${deleting.username} deleted`);
              setDeleting(null);
            },
            onError: (err) => toast.error(apiErrorMessage(err, "Could not delete the user")),
          })
        }
      />
    </>
  );
}
