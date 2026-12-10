import { useState, type FormEvent } from "react";
import { useQuery } from "@tanstack/react-query";
import { Download, Save } from "lucide-react";
import { api, mutate } from "../services/api";
import type {
  Settings as AppSettings,
  Audit,
  OperationJob,
  JsonValue,
  Capabilities,
} from "../types/api";
import { useAllowed, useSession } from "../app/context";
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
  const [error, setError] = useState(""),
    [busy, setBusy] = useState(false),
    [revoke, setRevoke] = useState(false);
  const canManage = useAllowed("settings.manage"),
    canExport = canManage && useAllowed("audit.read");
  const sessions = useQuery({
    queryKey: ["sessions"],
    queryFn: () =>
      api<
        {
          created_at: number;
          expires_at: number;
          current: boolean;
          administrative: boolean;
        }[]
      >("/sessions"),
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
        <h3>Your Linux account</h3>
        <p>
          {auth.username}{" "}
          <Badge tone={auth.administrator ? "good" : "neutral"}>
            {auth.administrator ? "Administrative access" : "Limited access"}
          </Badge>
        </p>
        <p className="muted">
          UID {auth.uid}.{" "}
          {auth.can_administer
            ? "This account is a server administrator (a member of the sudo group). Turn administrative access on or off from the top bar."
            : "This account is not a server administrator. An administrator can grant that on the Users page."}{" "}
          Change your password with <code>passwd</code> over SSH or on the
          console; LinuxPilot uses the operating system&apos;s accounts.
        </p>
        <p>
          {sessions.data
            ? `${sessions.data.length} active session${sessions.data.length === 1 ? "" : "s"} for ${auth.username}${sessions.data.some((s) => s.current) ? " (including this browser)" : ""}`
            : "Session inventory unavailable"}
          . Sessions expire after 12 hours.
        </p>
        <div className="row-actions">
          <Button
            type="button"
            variant="outline"
            onClick={() => setRevoke(true)}
          >
            Sign out everywhere
          </Button>
        </div>
      </section>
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
        open={revoke}
        onOpenChange={setRevoke}
        title="Sign out everywhere"
        description="This ends every LinuxPilot session of your Linux account, including administrative access, on every browser."
      >
        <Button
          variant="destructive"
          disabled={busy}
          onClick={() => void revokeAll()}
        >
          Sign out everywhere
        </Button>
      </Modal>
    </>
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
      <section className="panel">
        <div className="panel-heading">
          <h3>Checks</h3>
        </div>
        <ul className="findings">
          {q.data.findings.map((f) => (
            <li key={f.title}>
              <Badge>{f.level}</Badge>
              <strong>{f.title}</strong>
              <p className="muted">{f.reason}</p>
            </li>
          ))}
        </ul>
      </section>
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
