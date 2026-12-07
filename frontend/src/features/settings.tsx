import { useId, useState, type FormEvent } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Download,
  Eye,
  EyeOff,
  KeyRound,
  Plus,
  Save,
  ShieldCheck,
  UserRound,
} from "lucide-react";
import { api, mutate, setCsrf } from "../services/api";
import type {
  Settings as AppSettings,
  Account,
  Audit,
  OperationJob,
  JsonValue,
  Capabilities,
} from "../types/api";
import { Allowed, useAllowed, useSession } from "../app/context";
import { useActions, Modal } from "../components/dialog";
import { Button } from "../components/ui/button";
import {
  Notice,
  DataTable,
  Loading,
  Failure,
  Badge,
} from "../components/common";
export function Settings() {
  const q = useQuery({
    queryKey: ["settings"],
    queryFn: () => api<AppSettings>("/settings"),
  });
  const caps = useQuery({
    queryKey: ["capabilities"],
    queryFn: () => api<Capabilities>("/capabilities"),
  });
  const { auth, refresh } = useSession(),
    { notify } = useActions();
  const client = useQueryClient();
  const passwordFormId = useId();
  const [error, setError] = useState(""),
    [busy, setBusy] = useState(false),
    [revoke, setRevoke] = useState(false),
    [pwOpen, setPwOpen] = useState(false),
    [pwError, setPwError] = useState(""),
    [showCurrent, setShowCurrent] = useState(false),
    [showNew, setShowNew] = useState(false);
  const canManage = useAllowed("settings.manage"),
    canExport = useAllowed("accounts.manage") && useAllowed("audit.read");
  const sessions = useQuery({
    queryKey: ["sessions"],
    queryFn: () =>
      api<{ created_at: number; expires_at: number; current: boolean }[]>(
        "/sessions",
      ),
  });
  if (q.isPending) return <Loading />;
  if (q.error) return <Failure error={q.error} />;
  async function save(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    setBusy(true);
    setError("");
    const f = new FormData(e.currentTarget);
    try {
      await mutate(
        "/settings",
        {
          sample_seconds: Number(f.get("sample")),
          retention_days: Number(f.get("retention")),
        },
        "PUT",
      );
      notify("Monitoring preferences saved.");
      await q.refetch();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }
  async function revokeAll() {
    setBusy(true);
    try {
      await api("/sessions", { method: "DELETE" });
      refresh();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }
  async function updatePassword(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    setBusy(true);
    setPwError("");
    const f = new FormData(e.currentTarget);
    try {
      const res = await mutate<{ csrf: string }>(
        "/auth/password",
        {
          current_password: String(f.get("current_password") ?? ""),
          new_password: String(f.get("new_password") ?? ""),
        },
        "PUT",
      );
      setCsrf(res.csrf);
      setPwOpen(false);
      setShowCurrent(false);
      setShowNew(false);
      notify("Password updated and previous sessions revoked.");
      await client.invalidateQueries({ queryKey: ["sessions"] });
      await client.invalidateQueries({ queryKey: ["me"] });
    } catch (err) {
      setPwError((err as Error).message);
    } finally {
      setBusy(false);
    }
  }
  return (
    <>
      {error && <Notice kind="error">{error}</Notice>}
      <div className="settings-grid">
        <section className="panel settings-panel">
          <h3>Monitoring preferences</h3>
          <p className="muted">
            One shared collector serves every connected browser.
          </p>
          <form onSubmit={save}>
            <label>
              Sampling interval (seconds)
              <input
                key={q.data.sample_seconds}
                type="number"
                name="sample"
                min={2}
                max={60}
                required
                defaultValue={q.data.sample_seconds}
                disabled={!canManage}
              />
            </label>
            <label>
              History retention (days)
              <input
                key={q.data.retention_days}
                type="number"
                name="retention"
                min={1}
                max={30}
                required
                defaultValue={q.data.retention_days}
                disabled={!canManage}
              />
            </label>
            <Button disabled={!canManage || busy}>
              <Save size={16} />
              Save preferences
            </Button>
          </form>
        </section>
        <section className="panel settings-panel">
          <h3>Application configuration</h3>
          <dl className="details-list">
            {Object.entries(q.data)
              .filter(
                ([k]) => !["sample_seconds", "retention_days"].includes(k),
              )
              .map(([k, v]) => (
                <div key={k}>
                  <dt>{k.replaceAll("_", " ")}</dt>
                  <dd>{String(v)}</dd>
                </div>
              ))}
          </dl>
          <p className="muted">
            Binding and file roots are changed in the server's TOML
            configuration and require a restart.
          </p>
          {canExport && (
            <a
              className="btn btn-outline btn-sm"
              href="/api/v1/settings/export"
              download="linuxpilot-config-export.json"
            >
              <Download size={15} />
              Export sanitized configuration
            </a>
          )}
        </section>
      </div>
      <section className="panel settings-panel">
        <h3>
          <UserRound size={17} />
          Your application identity
        </h3>
        <p>
          {auth.username} <Badge>{auth.role.replaceAll("_", " ")}</Badge>
        </p>
        <p className="muted">
          OS helper actor ID: <code>{auth.id}</code>
        </p>
        <p>
          {sessions.data
            ? `${sessions.data.length} active application session${sessions.data.length === 1 ? "" : "s"}${sessions.data.some((s) => s.current) ? " (including this browser)" : ""}`
            : "Session inventory unavailable"}
          . Sessions expire after 12 hours.
        </p>
        <div className="row-actions">
          <Button
            type="button"
            variant="outline"
            onClick={() => {
              setPwError("");
              setShowCurrent(false);
              setShowNew(false);
              setPwOpen(true);
            }}
          >
            <KeyRound size={15} />
            Change password
          </Button>
          <Button
            type="button"
            variant="outline"
            onClick={() => setRevoke(true)}
          >
            Revoke all my sessions
          </Button>
        </div>
      </section>
      <Allowed permission="accounts.manage">
        <Accounts />
      </Allowed>
      <section className="panel settings-panel">
        <h3>Capability status</h3>
        <p className="muted">{caps.data?.privileged_operations}</p>
        {caps.error ? (
          <Failure error={caps.error} />
        ) : (
          <dl className="details-list">
            {Object.entries(caps.data?.disabled ?? {}).map(([k, v]) => (
              <div key={k}>
                <dt>{k.replaceAll("_", " ")}</dt>
                <dd>{v}</dd>
              </div>
            ))}
          </dl>
        )}
      </section>
      <Modal
        open={pwOpen}
        onOpenChange={(open) => {
          if (!open && !busy) {
            setPwOpen(false);
            setPwError("");
          }
        }}
        title="Change application password"
        description="Verify your current password to set a new LinuxPilot password. All prior sessions are revoked."
      >
        <form onSubmit={updatePassword}>
          {pwError && <Notice kind="error">{pwError}</Notice>}
          <div className="field-group">
            <label htmlFor={`${passwordFormId}-current`}>
              Current password
            </label>
            <div className="password-row">
              <input
                id={`${passwordFormId}-current`}
                name="current_password"
                type={showCurrent ? "text" : "password"}
                required
                maxLength={256}
                autoComplete="current-password"
                enterKeyHint="next"
              />
              <Button
                type="button"
                variant="outline"
                size="sm"
                aria-pressed={showCurrent}
                aria-label={
                  showCurrent
                    ? "Hide current password"
                    : "Show current password"
                }
                onClick={() => setShowCurrent((v) => !v)}
              >
                {showCurrent ? <EyeOff size={15} /> : <Eye size={15} />}
              </Button>
            </div>
          </div>
          <div className="field-group">
            <label htmlFor={`${passwordFormId}-new`}>New password</label>
            <small id={`${passwordFormId}-hint`} className="muted">
              Use 12 to 256 bytes with a unique passphrase.
            </small>
            <div className="password-row">
              <input
                id={`${passwordFormId}-new`}
                name="new_password"
                type={showNew ? "text" : "password"}
                required
                minLength={12}
                maxLength={256}
                autoComplete="new-password"
                enterKeyHint="done"
                aria-describedby={`${passwordFormId}-hint`}
              />
              <Button
                type="button"
                variant="outline"
                size="sm"
                aria-pressed={showNew}
                aria-label={showNew ? "Hide new password" : "Show new password"}
                onClick={() => setShowNew((v) => !v)}
              >
                {showNew ? <EyeOff size={15} /> : <Eye size={15} />}
              </Button>
            </div>
          </div>
          <div className="form-actions">
            <Button
              type="button"
              variant="outline"
              disabled={busy}
              onClick={() => setPwOpen(false)}
            >
              Cancel
            </Button>
            <Button type="submit" disabled={busy}>
              <KeyRound size={15} />
              {busy ? "Updating…" : "Update password"}
            </Button>
          </div>
        </form>
      </Modal>
      <Modal
        open={revoke}
        onOpenChange={setRevoke}
        title="Revoke all sessions"
        description="This signs you out on every browser immediately. You will need your password to sign in again."
      >
        <Button
          variant="destructive"
          disabled={busy}
          onClick={() => void revokeAll()}
        >
          Revoke sessions and sign out
        </Button>
      </Modal>
    </>
  );
}
function Accounts() {
  const q = useQuery({
      queryKey: ["accounts"],
      queryFn: () => api<Account[]>("/accounts"),
    }),
    client = useQueryClient(),
    { notify } = useActions(),
    { auth } = useSession();
  const [open, setOpen] = useState(false),
    [edit, setEdit] = useState<Account | null>(null),
    [error, setError] = useState(""),
    [busy, setBusy] = useState(false);
  async function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const f = new FormData(e.currentTarget);
    setBusy(true);
    setError("");
    try {
      if (edit)
        await mutate(
          `/accounts/${encodeURIComponent(edit.id)}`,
          { role: f.get("role"), disabled: f.get("disabled") === "on" },
          "PUT",
        );
      else
        await mutate("/accounts", {
          username: f.get("username"),
          password: f.get("password"),
          role: f.get("role"),
        });
      setOpen(false);
      setEdit(null);
      notify(
        "Application account saved. Existing sessions for changed accounts were revoked.",
      );
      await client.invalidateQueries({ queryKey: ["accounts"] });
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }
  return (
    <section>
      <div className="section-toolbar">
        <div>
          <h3>Application accounts</h3>
          <p className="muted">
            These accounts sign in to LinuxPilot. They do not create Linux
            users.
          </p>
        </div>
        <Button
          onClick={() => {
            setOpen(true);
            setError("");
          }}
        >
          <Plus size={15} />
          Add account
        </Button>
      </div>
      {q.isPending ? (
        <Loading />
      ) : q.error ? (
        <Failure error={q.error} />
      ) : (
        <DataTable
          rows={q.data}
          label="application accounts"
          columns={[
            { key: "username", label: "Username" },
            { key: "role", label: "Role" },
            {
              key: "disabled",
              label: "Access",
              render: (u) => (
                <Badge tone={u.disabled ? "warn" : "good"}>
                  {u.disabled ? "Disabled" : "Active"}
                </Badge>
              ),
            },
            {
              key: "id",
              label: "OS helper actor ID",
              render: (u) => <code>{u.id}</code>,
            },
            {
              key: "actions",
              label: "Actions",
              render: (u) => (
                <Button
                  variant="outline"
                  size="sm"
                  disabled={u.id === auth.id}
                  onClick={() => {
                    setEdit(u);
                    setOpen(true);
                    setError("");
                  }}
                >
                  Edit access
                </Button>
              ),
            },
          ]}
        />
      )}
      <Modal
        open={open}
        onOpenChange={(v) => {
          if (!v && !busy) {
            setOpen(false);
            setEdit(null);
          }
        }}
        title={edit ? `Edit ${edit.username}` : "Add application account"}
        description={
          edit
            ? "Changing access revokes this account’s sessions. The last administrator is protected."
            : "Application roles never create OS helper grants."
        }
      >
        <form onSubmit={submit}>
          {error && <Notice kind="error">{error}</Notice>}
          {!edit && (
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
                Password
                <input
                  name="password"
                  type="password"
                  minLength={12}
                  maxLength={256}
                  required
                  autoComplete="new-password"
                />
              </label>
            </>
          )}
          <label>
            Role
            <select name="role" defaultValue={edit?.role ?? "viewer"}>
              <option value="viewer">Viewer</option>
              <option value="operator">Operator</option>
              <option value="user_manager">User Manager</option>
              <option value="administrator">Administrator</option>
            </select>
          </label>
          {edit && (
            <label className="checkbox">
              <input
                name="disabled"
                type="checkbox"
                defaultChecked={edit.disabled}
              />
              Disable application access
            </label>
          )}
          <Button disabled={busy}>{busy ? "Saving…" : "Save account"}</Button>
        </form>
      </Modal>
    </section>
  );
}
export function Security() {
  const q = useQuery({
    queryKey: ["security"],
    queryFn: () =>
      api<{
        findings: { title: string; reason: string; level: string }[];
        uid_zero_accounts: JsonValue[];
        secure_cookies: boolean;
        public_origin: string;
      }>("/security/overview"),
  });
  const showAudit = useAllowed("audit.read");
  const [selectedJobId, setSelectedJobId] = useState<string | null>(null);
  const audit = useQuery({
    queryKey: ["audit"],
    queryFn: () => api<Audit[]>("/audit"),
    enabled: showAudit,
  });
  const jobs = useQuery({
    queryKey: ["jobs"],
    queryFn: () => api<OperationJob[]>("/jobs"),
    enabled: showAudit,
    refetchInterval: (query) =>
      query.state.data?.some(
        (j) => j.status === "queued" || j.status === "running",
      )
        ? 2000
        : false,
  });
  const jobDetail = useQuery({
    queryKey: ["job-detail", selectedJobId],
    queryFn: () =>
      api<OperationJob>(`/jobs/${encodeURIComponent(selectedJobId!)}`),
    enabled: !!selectedJobId,
  });
  if (q.isPending) return <Loading />;
  if (q.error) return <Failure error={q.error} />;
  return (
    <>
      <Notice>
        These findings explain deterministic configuration checks and capability
        limits. They are not confirmed vulnerabilities.
      </Notice>
      <div className="security-findings">
        {q.data.findings.map((f) => (
          <section className="panel" key={f.title}>
            <ShieldCheck size={22} />
            <Badge>{f.level}</Badge>
            <h3>{f.title}</h3>
            <p className="muted">{f.reason}</p>
          </section>
        ))}
      </div>
      <section className="panel settings-panel">
        <h3>Access configuration</h3>
        <p>
          Public origin: <code>{q.data.public_origin}</code>
        </p>
        <p>
          Secure session cookies:{" "}
          <Badge tone={q.data.secure_cookies ? "good" : "warn"}>
            {q.data.secure_cookies ? "Required" : "Loopback HTTP mode"}
          </Badge>
        </p>
        <p>
          UID 0 accounts:{" "}
          {q.data.uid_zero_accounts
            .map((u) => (u as { name: string }).name)
            .join(", ")}
        </p>
      </section>
      {showAudit && (
        <>
          <h3>Privileged operation jobs</h3>
          {jobs.isPending ? (
            <Loading />
          ) : jobs.error ? (
            <Failure error={jobs.error} />
          ) : (
            <DataTable
              rows={jobs.data ?? []}
              label="operation jobs"
              columns={[
                {
                  key: "created_at",
                  label: "Created",
                  value: (j) => j.created_at,
                  render: (j) => new Date(j.created_at * 1000).toLocaleString(),
                },
                { key: "operation", label: "Operation" },
                {
                  key: "target",
                  label: "Target",
                  render: (j) => (
                    <button
                      type="button"
                      className="text-button"
                      onClick={() => setSelectedJobId(j.id)}
                    >
                      {j.target}
                    </button>
                  ),
                },
                {
                  key: "status",
                  label: "Status",
                  render: (j) => (
                    <Badge
                      tone={
                        j.status === "succeeded"
                          ? "good"
                          : j.status === "failed"
                            ? "warn"
                            : "neutral"
                      }
                    >
                      {j.status}
                    </Badge>
                  ),
                },
                {
                  key: "message",
                  label: "Details",
                  render: (j) => j.message ?? j.code ?? "—",
                },
              ]}
            />
          )}
          <h3>Audit events</h3>
          {audit.isPending ? (
            <Loading />
          ) : audit.error ? (
            <Failure error={audit.error} />
          ) : (
            <DataTable
              rows={audit.data ?? []}
              label="audit events"
              columns={[
                {
                  key: "timestamp",
                  label: "Time",
                  value: (a) => a.timestamp,
                  render: (a) => new Date(a.timestamp * 1000).toLocaleString(),
                },
                { key: "action", label: "Action" },
                { key: "target", label: "Target" },
                { key: "actor", label: "Application actor" },
                {
                  key: "outcome",
                  label: "Outcome",
                  render: (a) => (
                    <Badge
                      tone={
                        a.outcome === "success"
                          ? "good"
                          : a.outcome.includes("denied")
                            ? "warn"
                            : "neutral"
                      }
                    >
                      {a.outcome}
                    </Badge>
                  ),
                },
              ]}
            />
          )}
          <Modal
            open={selectedJobId !== null}
            onOpenChange={(v) => {
              if (!v) setSelectedJobId(null);
            }}
            title="Operation job details"
            description="Durable status tracked in SQLite without passwords or secrets."
          >
            {jobDetail.isPending ? (
              <Loading />
            ) : jobDetail.error ? (
              <Failure error={jobDetail.error} />
            ) : (
              <dl className="details-list">
                {Object.entries(jobDetail.data).map(([k, v]) => (
                  <div key={k}>
                    <dt>{k.replaceAll("_", " ")}</dt>
                    <dd>{v === null ? "—" : String(v)}</dd>
                  </div>
                ))}
              </dl>
            )}
          </Modal>
        </>
      )}
    </>
  );
}
