import { useState, type FormEvent } from "react";
import { useQuery } from "@tanstack/react-query";
import {
  Plus,
  LockKeyhole,
  Unlock,
  RotateCw,
  Play,
  Square,
  KeyRound,
  Info,
} from "lucide-react";
import { api } from "../services/api";
import type {
  Process,
  LinuxUser,
  Group,
  Service,
  JsonValue,
} from "../types/api";
import { useAllowed, Allowed } from "../app/context";
import { useActions, Modal } from "../components/dialog";
import { Button } from "../components/ui/button";
import {
  DataTable,
  Loading,
  Failure,
  bytes,
  Badge,
  Notice,
} from "../components/common";
export function Processes() {
  const query = useQuery({
    queryKey: ["processes"],
    queryFn: () => api<Process[]>("/processes"),
    refetchInterval: 5000,
  });
  const { confirm } = useActions();
  const allowed = useAllowed("processes.manage");
  const [detail, setDetail] = useState<Process | null>(null);
  if (query.isPending) return <Loading />;
  if (query.error) return <Failure error={query.error} />;
  return (
    <>
      <Notice>
        CPU is measured per logical core. Signals require an OS grant and a
        matching process start time; PID 1, root, system, and LinuxPilot
        processes are protected.
      </Notice>
      <DataTable
        rows={query.data}
        label="processes"
        columns={[
          { key: "pid", label: "PID", value: (p) => p.pid },
          {
            key: "name",
            label: "Name",
            render: (p) => (
              <button className="text-button" onClick={() => setDetail(p)}>
                {p.name}
              </button>
            ),
          },
          { key: "user", label: "UID" },
          {
            key: "cpu",
            label: "CPU",
            value: (p) => p.cpu,
            render: (p) => `${p.cpu.toFixed(1)}%`,
          },
          {
            key: "memory",
            label: "Memory",
            value: (p) => p.memory,
            render: (p) => bytes(p.memory),
          },
          {
            key: "status",
            label: "State",
            render: (p) => <Badge>{p.status}</Badge>,
          },
          {
            key: "actions",
            label: "Actions",
            render: (p) => (
              <div className="row-actions">
                <Button
                  size="sm"
                  variant="outline"
                  disabled={!allowed || p.pid <= 1 || Number(p.user) < 1000}
                  onClick={() =>
                    confirm({
                      operation: {
                        operation: "signal",
                        pid: p.pid,
                        start_time: p.start_time,
                        signal: "terminate",
                      },
                      title: "Terminate process",
                      target: String(p.pid),
                      consequences: `Send SIGTERM to ${p.name}. Unsaved work or active requests may be lost.`,
                    })
                  }
                >
                  Terminate
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={!allowed || p.pid <= 1 || Number(p.user) < 1000}
                  onClick={() =>
                    confirm({
                      operation: {
                        operation: "signal",
                        pid: p.pid,
                        start_time: p.start_time,
                        signal: "kill",
                      },
                      title: "Force terminate process",
                      target: String(p.pid),
                      consequences: `Send SIGKILL to ${p.name}. The process cannot clean up; data may be lost.`,
                    })
                  }
                >
                  Kill
                </Button>
              </div>
            ),
          },
        ]}
      />
      <Modal
        open={!!detail}
        onOpenChange={(o) => {
          if (!o) setDetail(null);
        }}
        title={detail?.name ?? "Process"}
        description="Process details from the shared collector."
      >
        {detail && (
          <dl className="details-list">
            {Object.entries(detail).map(([k, v]) => (
              <div key={k}>
                <dt>{k.replaceAll("_", " ")}</dt>
                <dd>{v ?? "Unavailable"}</dd>
              </div>
            ))}
          </dl>
        )}
      </Modal>
    </>
  );
}
export function Users() {
  const q = useQuery({
    queryKey: ["users"],
    queryFn: () => api<LinuxUser[]>("/users"),
  });
  const { confirm } = useActions();
  const [create, setCreate] = useState(false),
    [password, setPassword] = useState<string | null>(null);
  const canModify = useAllowed("users.modify");
  if (q.isPending) return <Loading />;
  if (q.error) return <Failure error={q.error} />;
  function createUser(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const username = String(new FormData(e.currentTarget).get("name"));
    setCreate(false);
    confirm({
      operation: { operation: "create_user", username },
      title: "Create Linux user",
      target: username,
      consequences:
        "Create a regular account and home directory with the nologin shell. This does not create a LinuxPilot application account.",
    });
  }
  function reset(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const value = String(new FormData(e.currentTarget).get("password"));
    const username = password!;
    setPassword(null);
    confirm({
      operation: { operation: "set_password", username, password: value },
      title: "Reset Linux password",
      target: username,
      consequences:
        "Replace the OS account password. Existing authenticated sessions are not terminated.",
    });
  }
  return (
    <>
      <div className="section-toolbar">
        <Notice>
          Application accounts are managed in Settings. Password hashes are
          never read or returned.
        </Notice>
        <Allowed permission="users.create">
          <Button onClick={() => setCreate(true)}>
            <Plus size={16} />
            Create user
          </Button>
        </Allowed>
      </div>
      <DataTable
        rows={q.data}
        label="users"
        columns={[
          {
            key: "name",
            label: "Account",
            render: (u) => (
              <div className="name-cell">
                <span className="avatar">
                  {u.name.slice(0, 2).toUpperCase()}
                </span>
                <div>
                  <strong>{u.name}</strong>
                  <small>{u.description || "—"}</small>
                </div>
              </div>
            ),
          },
          { key: "uid", label: "UID", value: (u) => u.uid },
          { key: "gid", label: "GID", value: (u) => u.gid },
          {
            key: "system",
            label: "Type",
            render: (u) => (
              <Badge tone={u.system ? "neutral" : "good"}>
                {u.system ? "System" : "Regular"}
              </Badge>
            ),
          },
          { key: "shell", label: "Shell" },
          { key: "home", label: "Home directory" },
          {
            key: "actions",
            label: "Actions",
            render: (u) => (
              <div className="row-actions">
                <Button
                  title="Lock password login; keys and existing sessions remain active"
                  aria-label={`Lock ${u.name}`}
                  variant="ghost"
                  size="sm"
                  disabled={!canModify || u.system}
                  onClick={() =>
                    confirm({
                      operation: {
                        operation: "lock_user",
                        username: u.name,
                        locked: true,
                      },
                      title: "Lock password login",
                      target: u.name,
                      consequences:
                        "Lock the account password. SSH keys and existing sessions remain usable; this is not a full account suspension.",
                    })
                  }
                >
                  <LockKeyhole size={15} />
                </Button>
                <Button
                  aria-label={`Unlock ${u.name}`}
                  title="Unlock account password"
                  variant="ghost"
                  size="sm"
                  disabled={!canModify || u.system}
                  onClick={() =>
                    confirm({
                      operation: {
                        operation: "lock_user",
                        username: u.name,
                        locked: false,
                      },
                      title: "Unlock password login",
                      target: u.name,
                      consequences:
                        "Unlock the existing password hash when supported by usermod. The OS may reject an account without a password.",
                    })
                  }
                >
                  <Unlock size={15} />
                </Button>
                <Button
                  aria-label={`Reset password for ${u.name}`}
                  title="Reset password"
                  variant="ghost"
                  size="sm"
                  disabled={!canModify || u.system}
                  onClick={() => setPassword(u.name)}
                >
                  <KeyRound size={15} />
                </Button>
              </div>
            ),
          },
        ]}
      />
      <Modal
        open={create}
        onOpenChange={setCreate}
        title="Create Linux user"
        description="The helper creates a regular account with a home directory and no interactive login shell."
      >
        <form onSubmit={createUser}>
          <label>
            Username
            <input
              name="name"
              required
              pattern="[a-z][a-z0-9_\-]{0,31}"
              maxLength={32}
            />
          </label>
          <Button>Review change</Button>
        </form>
      </Modal>
      <Modal
        open={password !== null}
        onOpenChange={(v) => {
          if (!v) setPassword(null);
        }}
        title="Reset account password"
        description={`Set a new OS password for ${password ?? ""}. It is sent only to the helper and never stored in SQLite.`}
      >
        <form onSubmit={reset}>
          <label>
            New password
            <input
              name="password"
              type="password"
              minLength={12}
              maxLength={256}
              required
              autoComplete="new-password"
            />
          </label>
          <Button>Review change</Button>
        </form>
      </Modal>
    </>
  );
}
export function Groups() {
  const q = useQuery({
    queryKey: ["groups"],
    queryFn: () => api<Group[]>("/groups"),
  });
  const { confirm } = useActions();
  const [create, setCreate] = useState(false),
    [group, setGroup] = useState<Group | null>(null);
  if (q.isPending) return <Loading />;
  if (q.error) return <Failure error={q.error} />;
  function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const f = new FormData(e.currentTarget);
    if (group) {
      const target = group.name;
      const username = String(f.get("username"));
      setGroup(null);
      confirm({
        operation: {
          operation: "group_member",
          group: target,
          username,
          add: f.get("action") === "add",
        },
        title: "Change group membership",
        target,
        consequences: `Change supplementary membership for ${username}. Access may change after the user signs in again. Privileged groups are protected.`,
      });
    } else {
      const name = String(f.get("name"));
      setCreate(false);
      confirm({
        operation: { operation: "create_group", name },
        title: "Create Linux group",
        target: name,
        consequences: "Create a regular Linux group using groupadd.",
      });
    }
  }
  return (
    <>
      <div className="section-toolbar">
        <Notice>
          Members shown here are supplementary memberships from /etc/group.
          Primary groups are shown on the Users page.
        </Notice>
        <Allowed permission="groups.manage">
          <Button onClick={() => setCreate(true)}>
            <Plus size={16} />
            Create group
          </Button>
        </Allowed>
      </div>
      <DataTable
        rows={q.data}
        label="groups"
        columns={[
          {
            key: "name",
            label: "Group",
            render: (g) => <strong>{g.name}</strong>,
          },
          { key: "gid", label: "GID", value: (g) => g.gid },
          {
            key: "members",
            label: "Supplementary members",
            render: (g) => g.members.join(", ") || "No supplementary members",
          },
          {
            key: "actions",
            label: "Actions",
            render: (g) => (
              <Allowed permission="groups.manage">
                <Button
                  size="sm"
                  variant="outline"
                  disabled={g.gid < 1000 || g.gid >= 65534}
                  onClick={() => setGroup(g)}
                >
                  Membership
                </Button>
              </Allowed>
            ),
          },
        ]}
      />
      <Modal
        open={create || group !== null}
        onOpenChange={(v) => {
          if (!v) {
            setCreate(false);
            setGroup(null);
          }
        }}
        title={group ? "Group membership" : "Create group"}
        description="A root-owned helper policy must authorize this operation."
      >
        <form onSubmit={submit}>
          {group ? (
            <>
              <label>
                Username
                <input
                  name="username"
                  required
                  pattern="[a-z][a-z0-9_\-]{0,31}"
                />
              </label>
              <label>
                Change
                <select name="action">
                  <option value="add">Add supplementary member</option>
                  <option value="remove">Remove supplementary member</option>
                </select>
              </label>
            </>
          ) : (
            <label>
              Group name
              <input name="name" required pattern="[a-z][a-z0-9_\-]{0,31}" />
            </label>
          )}
          <Button>Review change</Button>
        </form>
      </Modal>
    </>
  );
}
export function Services() {
  const q = useQuery({
    queryKey: ["services"],
    queryFn: () => api<Service[]>("/services"),
    refetchInterval: 15000,
  });
  const { confirm } = useActions();
  const canManage = useAllowed("services.manage");
  const [unit, setUnit] = useState("");
  const details = useQuery({
    queryKey: ["service", unit],
    queryFn: () => api<JsonValue>(`/services/${encodeURIComponent(unit)}`),
    enabled: !!unit,
  });
  if (q.isPending) return <Loading />;
  if (q.error)
    return <Failure error={q.error} retry={() => void q.refetch()} />;
  return (
    <>
      <Notice>
        Only services explicitly allowed in the root-owned helper policy can be
        changed. Stopping SSH or networking can disconnect remote access.
      </Notice>
      <DataTable
        rows={q.data.filter((u) => u.name.endsWith(".service"))}
        label="services"
        columns={[
          {
            key: "name",
            label: "Service",
            render: (s) => (
              <button className="text-button" onClick={() => setUnit(s.name)}>
                {s.name}
              </button>
            ),
          },
          { key: "description", label: "Description" },
          {
            key: "active",
            label: "State",
            render: (s) => (
              <Badge
                tone={
                  s.active === "active"
                    ? "good"
                    : s.active === "failed"
                      ? "warn"
                      : "neutral"
                }
              >
                {s.active}
              </Badge>
            ),
          },
          { key: "sub", label: "Substate" },
          {
            key: "actions",
            label: "Actions",
            render: (s) => (
              <div className="row-actions">
                {(["start", "stop", "restart"] as const).map((action, i) => (
                  <Button
                    key={action}
                    title={action}
                    aria-label={`${action} ${s.name}`}
                    size="sm"
                    variant="ghost"
                    disabled={!canManage}
                    onClick={() =>
                      confirm({
                        operation: {
                          operation: "service",
                          name: s.name,
                          action,
                        },
                        title: `${action[0].toUpperCase() + action.slice(1)} service`,
                        target: s.name,
                        consequences: `${action} ${s.name}. This may interrupt active requests and remote access. The root policy must allow this unit.`,
                      })
                    }
                  >
                    {i === 0 ? (
                      <Play size={15} />
                    ) : i === 1 ? (
                      <Square size={15} />
                    ) : (
                      <RotateCw size={15} />
                    )}
                  </Button>
                ))}
              </div>
            ),
          },
        ]}
      />
      <Modal
        open={!!unit}
        onOpenChange={(v) => {
          if (!v) setUnit("");
        }}
        title={unit}
        description="Dependencies and unit file properties via system D-Bus."
      >
        {details.isPending ? (
          <Loading />
        ) : details.error ? (
          <Failure error={details.error} />
        ) : (
          <pre>{JSON.stringify(details.data, null, 2)}</pre>
        )}
        {unit && canManage && (
          <div className="row-actions">
            {(["reload", "enable", "disable"] as const).map((action) => (
              <Button
                key={action}
                variant="outline"
                size="sm"
                onClick={() => {
                  setUnit("");
                  confirm({
                    operation: { operation: "service", name: unit, action },
                    title: `${action} service`,
                    target: unit,
                    consequences: `${action} this service. Boot behavior or service configuration may change.`,
                  });
                }}
              >
                {action}
              </Button>
            ))}
          </div>
        )}
      </Modal>
    </>
  );
}
export function Unsupported({ reason }: { reason: string }) {
  return (
    <div className="panel unsupported">
      <Info size={32} />
      <h2>Capability not enabled</h2>
      <p>{reason}</p>
      <p className="muted">
        This operation remains disabled until its OS authorization and recovery
        safeguards are implemented.
      </p>
    </div>
  );
}
