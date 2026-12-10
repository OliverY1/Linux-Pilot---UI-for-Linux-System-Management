import { useEffect, useRef, useState, type FormEvent } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  ArrowUpCircle,
  Download,
  RefreshCw,
  Search,
  Trash2,
  Wrench,
} from "lucide-react";
import { api, mutate } from "../services/api";
import type {
  OperationJob,
  PackageAction,
  PackagePreview,
  PackageUpdates,
  RecordValue,
} from "../types/api";
import { useAllowed } from "../app/context";
import {
  Badge,
  DataTable,
  Failure,
  Loading,
  Notice,
} from "../components/common";
import { Modal } from "../components/dialog";
import { Button } from "../components/ui/button";

/** A transaction the administrator asked for, before it is confirmed. */
export interface TransactionRequest {
  action: PackageAction;
  packages: string[];
}
const PREVIEWED: PackageAction[] = ["upgrade", "install", "remove", "purge"];
const FINISHED = ["succeeded", "failed"];

function display(v: unknown) {
  return v === null || v === undefined || v === "" ? "—" : String(v);
}
function when(seconds: number | null | undefined) {
  return seconds
    ? new Date(seconds * 1000).toLocaleString(undefined, {
        dateStyle: "medium",
        timeStyle: "short",
      })
    : "never";
}
/** Package names typed by the administrator: separated by spaces or commas. */
export function parseNames(text: string) {
  return [
    ...new Set(
      text
        .split(/[\s,]+/)
        .map((n) => n.trim())
        .filter(Boolean),
    ),
  ];
}
export function describe(request: TransactionRequest) {
  const names = request.packages.join(", ");
  switch (request.action) {
    case "refresh":
      return {
        title: "Refresh package lists",
        description:
          "Downloads current package lists from the APT sources configured on the server (apt-get update). No packages change.",
        verb: "Refresh",
      };
    case "upgrade":
      return {
        title: "Upgrade installed packages",
        description:
          "Installs newer versions of installed packages (apt-get upgrade). It never removes packages and never installs new ones.",
        verb: "Upgrade",
      };
    case "install":
      return {
        title: `Install ${names}`,
        description:
          "Installs the packages, or upgrades them if they are installed, with their dependencies.",
        verb: "Install",
      };
    case "remove":
      return {
        title: `Remove ${names}`,
        description:
          "Removes the packages. Their configuration files stay on the server.",
        verb: "Remove",
      };
    case "purge":
      return {
        title: `Purge ${names}`,
        description:
          "Removes the packages and their configuration files. This cannot be undone.",
        verb: "Purge",
      };
    case "repair":
      return {
        title: "Finish the interrupted package installation",
        description:
          "Runs dpkg --configure -a to finish configuring packages after a run that stopped early.",
        verb: "Repair",
      };
  }
}

export function Packages() {
  const canManage = useAllowed("packages.manage");
  const [search, setSearch] = useState(""),
    [applied, setApplied] = useState(""),
    [detail, setDetail] = useState<string | null>(null),
    [install, setInstall] = useState(""),
    [request, setRequest] = useState<TransactionRequest | null>(null);
  const installed = useQuery({
    queryKey: ["packages", applied],
    queryFn: () =>
      api<{ packages: RecordValue[]; total: number; limit: number }>(
        `/packages?q=${encodeURIComponent(applied)}`,
      ),
    retry: false,
  });
  const status = useQuery({
    queryKey: ["package-updates"],
    queryFn: () => api<PackageUpdates>("/packages/updates"),
    retry: false,
  });
  const info = useQuery({
    queryKey: ["package-detail", detail],
    queryFn: () => api<RecordValue>(`/packages/${encodeURIComponent(detail!)}`),
    enabled: !!detail,
    retry: false,
  });
  const managed = status.data?.management === true;
  const writable = canManage && managed;
  function start(action: PackageAction, packages: string[] = []) {
    setRequest({ action, packages });
  }

  return (
    <>
      <section className="panel settings-panel">
        <div className="section-toolbar">
          <h3>Updates</h3>
          <div className="row-actions">
            <Button
              variant="outline"
              size="sm"
              disabled={!writable}
              onClick={() => start("refresh")}
            >
              <RefreshCw size={15} />
              Refresh package lists
            </Button>
            <Button
              size="sm"
              disabled={!writable || !status.data?.total}
              onClick={() => start("upgrade")}
            >
              <ArrowUpCircle size={15} />
              Upgrade all…
            </Button>
          </div>
        </div>
        {!canManage && (
          <p className="muted">
            Turn on administrative access to install, upgrade or remove
            packages.
          </p>
        )}
        {canManage && status.data && !managed && (
          <Notice>
            Package changes are turned off on this server (
            <code>package_management</code> in the helper policy), or the helper
            is not running.
          </Notice>
        )}
        {status.isPending ? (
          <p className="muted">Checking the package lists…</p>
        ) : status.error ? (
          <Failure error={status.error} retry={() => void status.refetch()} />
        ) : (
          <>
            {status.data.interrupted && (
              <Notice kind="error">
                An earlier package installation stopped before it finished. APT
                refuses further changes until it is completed.{" "}
                {writable && (
                  <Button
                    size="sm"
                    variant="outline"
                    onClick={() => start("repair")}
                  >
                    <Wrench size={14} />
                    Finish it now
                  </Button>
                )}
              </Notice>
            )}
            {status.data.reboot_required && (
              <Notice>
                <strong>Restart required.</strong> Updated packages take effect
                after the server restarts
                {status.data.reboot_packages.length > 0 &&
                  ` (${status.data.reboot_packages.join(", ")})`}
                .
              </Notice>
            )}
            {status.data.error && (
              <Notice kind="error">{status.data.error}</Notice>
            )}
            <p>
              <strong>{status.data.total}</strong> upgradable{" "}
              {status.data.total === 1 ? "package" : "packages"}, of which{" "}
              <strong>{status.data.security_count}</strong> security. Package
              lists refreshed: {when(status.data.lists_updated)}.
            </p>
            {status.data.updates.length > 0 && (
              <DataTable
                rows={status.data.updates}
                label="pending updates"
                columns={[
                  {
                    key: "name",
                    label: "Package",
                    render: (r) => <strong>{r.name}</strong>,
                  },
                  { key: "current", label: "Installed" },
                  { key: "candidate", label: "Available" },
                  {
                    key: "security",
                    label: "Class",
                    render: (r) => (
                      <Badge tone={r.security ? "warn" : "neutral"}>
                        {r.security ? "Security" : "Standard"}
                      </Badge>
                    ),
                  },
                  { key: "origin", label: "Origin" },
                ]}
              />
            )}
          </>
        )}
      </section>

      {writable && (
        <form
          className="package-search"
          onSubmit={(e: FormEvent) => {
            e.preventDefault();
            const names = parseNames(install);
            if (names.length) start("install", names);
          }}
        >
          <label className="search">
            <Download size={16} />
            <input
              aria-label="Packages to install"
              placeholder="Packages to install, for example htop"
              value={install}
              onChange={(e) => setInstall(e.target.value)}
              maxLength={600}
            />
          </label>
          <Button disabled={!parseNames(install).length}>
            Preview install
          </Button>
        </form>
      )}

      <form
        className="package-search"
        onSubmit={(e) => {
          e.preventDefault();
          setApplied(search);
        }}
      >
        <label className="search">
          <Search size={16} />
          <input
            aria-label="Search the package database"
            placeholder="Search the package database"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            maxLength={128}
          />
        </label>
        <Button variant="outline">Search</Button>
      </form>
      {installed.isPending ? (
        <Loading />
      ) : installed.error ? (
        <Failure
          error={installed.error}
          retry={() => void installed.refetch()}
        />
      ) : (
        <>
          <p className="muted">
            {installed.data.total} installed packages match. Showing up to{" "}
            {installed.data.limit}.
          </p>
          <DataTable
            rows={installed.data.packages}
            label="installed packages"
            columns={[
              {
                key: "name",
                label: "Package",
                render: (r) => (
                  <button
                    type="button"
                    className="text-button"
                    onClick={() => setDetail(display(r.name))}
                  >
                    <strong>{display(r.name)}</strong>
                  </button>
                ),
              },
              { key: "version", label: "Installed version" },
            ]}
          />
        </>
      )}

      <Modal
        open={detail !== null}
        onOpenChange={(open) => !open && setDetail(null)}
        title={detail ?? "Package"}
        description="Package metadata from dpkg."
      >
        {info.isPending ? (
          <Loading />
        ) : info.error ? (
          <Failure error={info.error} />
        ) : (
          <>
            <dl className="details-list">
              {Object.entries(info.data).map(([k, v]) => (
                <div key={k}>
                  <dt>{k.replaceAll("_", " ")}</dt>
                  <dd>{display(v)}</dd>
                </div>
              ))}
            </dl>
            {writable && detail && (
              <div className="row-actions">
                <Button
                  variant="outline"
                  onClick={() => {
                    setDetail(null);
                    start("install", [detail]);
                  }}
                >
                  <ArrowUpCircle size={15} />
                  Upgrade…
                </Button>
                <Button
                  variant="outline"
                  onClick={() => {
                    setDetail(null);
                    start("remove", [detail]);
                  }}
                >
                  <Trash2 size={15} />
                  Remove…
                </Button>
                <Button
                  variant="destructive"
                  onClick={() => {
                    setDetail(null);
                    start("purge", [detail]);
                  }}
                >
                  Purge…
                </Button>
              </div>
            )}
          </>
        )}
      </Modal>
      <TransactionDialog request={request} onClose={() => setRequest(null)} />
    </>
  );
}

/**
 * Preview, confirmation and progress of one package transaction. The server
 * plans it again before it runs and refuses it if it would remove anything
 * that is not in this preview.
 */
export function TransactionDialog({
  request,
  onClose,
}: {
  request: TransactionRequest | null;
  onClose: () => void;
}) {
  const client = useQueryClient();
  const [jobId, setJobId] = useState<string | null>(null),
    [busy, setBusy] = useState(false),
    [error, setError] = useState("");
  const output = useRef<HTMLPreElement>(null);
  const previewed = !!request && PREVIEWED.includes(request.action);
  const preview = useQuery({
    queryKey: ["package-preview", request],
    queryFn: () =>
      mutate<PackagePreview>("/packages/preview", {
        action: request!.action,
        packages: request!.packages,
      }),
    enabled: previewed && !jobId,
    retry: false,
    gcTime: 0,
  });
  const job = useQuery({
    queryKey: ["job", jobId],
    queryFn: () => api<OperationJob>(`/jobs/${encodeURIComponent(jobId!)}`),
    enabled: !!jobId,
    refetchInterval: (q) =>
      FINISHED.includes(q.state.data?.status ?? "") ? false : 1500,
  });
  const finished = FINISHED.includes(job.data?.status ?? "");
  useEffect(() => {
    if (!request) {
      setJobId(null);
      setError("");
      setBusy(false);
    }
  }, [request]);
  useEffect(() => {
    if (finished)
      for (const key of ["packages", "package-updates", "package-detail"])
        void client.invalidateQueries({ queryKey: [key] });
  }, [finished, client]);
  useEffect(() => {
    const el = output.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [job.data?.output]);

  if (!request) return null;
  const text = describe(request);
  const plan = preview.data;
  const removals = plan?.remove.map((r) => r.name) ?? [];
  const nothing =
    !!plan && plan.install_or_upgrade.length === 0 && removals.length === 0;
  const blocked =
    (previewed && (!plan || nothing || plan.protected.length > 0)) || busy;

  async function apply() {
    if (!request) return;
    setBusy(true);
    setError("");
    try {
      const started = await mutate<{ job_id: string }>("/operations/async", {
        operation: {
          operation: "packages",
          action: request.action,
          packages: request.packages,
          allow_removals: removals,
        },
        confirmed: true,
      });
      setJobId(started.job_id);
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal
      wide
      open
      onOpenChange={(open) => !open && onClose()}
      title={text.title}
      description={text.description}
    >
      {error && <Notice kind="error">{error}</Notice>}
      {!jobId && previewed && (
        <>
          {preview.isPending ? (
            <p className="muted">Planning the transaction…</p>
          ) : preview.error ? (
            <Failure error={preview.error} />
          ) : (
            plan && (
              <div className="package-plan">
                {plan.protected.length > 0 && (
                  <Notice kind="error">
                    This would remove {plan.protected.join(", ")}, which
                    LinuxPilot never removes: the server needs it for sign-in,
                    package management or remote access.
                  </Notice>
                )}
                {nothing && <Notice>Nothing to do: no package changes.</Notice>}
                {plan.install_or_upgrade.length > 0 && (
                  <>
                    <h4>
                      Install or upgrade ({plan.install_or_upgrade.length})
                    </h4>
                    <ul className="package-list">
                      {plan.install_or_upgrade.map((p) => (
                        <li key={p.name}>
                          <strong>{p.name}</strong>{" "}
                          <span className="muted">
                            {p.current ? `${p.current} → ` : "new, "}
                            {p.candidate}
                          </span>
                          {p.security && <Badge tone="warn">Security</Badge>}
                        </li>
                      ))}
                    </ul>
                  </>
                )}
                {removals.length > 0 && (
                  <>
                    <h4>Remove ({removals.length})</h4>
                    <ul className="package-list danger">
                      {plan.remove.map((p) => (
                        <li key={p.name}>
                          <strong>{p.name}</strong>{" "}
                          <span className="muted">{p.current}</span>
                        </li>
                      ))}
                    </ul>
                  </>
                )}
                {plan.summary && <p className="muted">{plan.summary}</p>}
                <details className="panel raw-details">
                  <summary>APT simulation</summary>
                  <pre>{plan.output}</pre>
                </details>
              </div>
            )
          )}
        </>
      )}
      {jobId && (
        <div className="package-progress">
          <p>
            <Badge
              tone={
                job.data?.status === "succeeded"
                  ? "good"
                  : job.data?.status === "failed"
                    ? "warn"
                    : "neutral"
              }
            >
              {job.data?.status ?? "queued"}
            </Badge>{" "}
            {job.data?.message ?? "Waiting for the transaction to start…"}
          </p>
          {!finished && (
            <p className="muted">
              The transaction runs on the server. Closing this window does not
              stop it; its result stays in the list of privileged operation
              jobs.
            </p>
          )}
          <pre ref={output} className="package-output" aria-label="Output">
            {job.data?.output || " "}
          </pre>
        </div>
      )}
      <div className="form-actions">
        <Button variant="outline" onClick={onClose}>
          {jobId ? "Close" : "Cancel"}
        </Button>
        {!jobId && (
          <Button
            variant={
              request.action === "purge" || removals.length > 0
                ? "destructive"
                : "default"
            }
            disabled={blocked}
            onClick={() => void apply()}
          >
            {busy ? "Starting…" : text.verb}
          </Button>
        )}
      </div>
    </Modal>
  );
}
