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
  AptSource,
  AptSourcesResponse,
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

export interface AptRepoDiagnostic {
  url: string;
  reason: string;
  keyId?: string;
  source?: AptSource;
}

function normalizeRepoUri(uri: string) {
  return uri.trim().replace(/\/+$/, "").toLowerCase();
}

function matchAptSource(
  url: string,
  sources: AptSource[],
): AptSource | undefined {
  const target = normalizeRepoUri(url);
  return sources.find((s) =>
    s.uris.some((u) => {
      const candidate = normalizeRepoUri(u);
      return (
        candidate.length > 0 &&
        (target === candidate ||
          target.startsWith(`${candidate}/`) ||
          candidate.startsWith(`${target}/`))
      );
    }),
  );
}

/**
 * Extracts structured repository errors (missing/expired GPG keys, unsigned
 * InRelease metadata, missing Release files) from `apt-get update` output.
 */
export function diagnoseAptOutput(
  output: string,
  sources: AptSource[] = [],
): AptRepoDiagnostic[] {
  if (!output) return [];
  const byUrl = new Map<string, AptRepoDiagnostic>();
  const record = (url: string, reason: string, keyId?: string) => {
    const cleanUrl = url.trim().replace(/\/+$/, "");
    if (!cleanUrl) return;
    const existing = byUrl.get(cleanUrl);
    // Keep the more specific GPG key diagnostic over a generic "is not signed" follow-up line.
    if (existing?.keyId && !keyId) return;
    byUrl.set(cleanUrl, {
      url: cleanUrl,
      reason,
      keyId: keyId ?? existing?.keyId,
      source: matchAptSource(cleanUrl, sources),
    });
  };

  let lastErrUrl: string | null = null;
  for (const raw of output.split("\n")) {
    const line = raw.trim();
    const errMatch = line.match(/^Err:\d+\s+(\S+)/);
    if (errMatch) {
      lastErrUrl = errMatch[1];
      continue;
    }
    const gpgMatch = line.match(
      /^W:\s+GPG error:\s+(\S+)\s+\S+\s+\S+:\s+(.+)$/,
    );
    if (gpgMatch) {
      const [, url, detail] = gpgMatch;
      const noPub = detail.match(/NO_PUBKEY\s+([0-9A-F]{8,40})/i);
      const expKey = detail.match(/EXPKEYSIG\s+([0-9A-F]{8,40})/i);
      if (noPub) {
        record(
          url,
          `Missing GPG public key (${noPub[1]}). The repository vendor rotated or has not installed its signing key on this server.`,
          noPub[1],
        );
      } else if (expKey) {
        record(
          url,
          `Expired GPG signing key (${expKey[1]}). Install the vendor's updated signing key before trusting updates from this repository.`,
          expKey[1],
        );
      } else {
        record(url, `GPG signature verification failed: ${detail}`);
      }
      continue;
    }
    if (lastErrUrl) {
      const noPub = line.match(/NO_PUBKEY\s+([0-9A-F]{8,40})/i);
      const expKey = line.match(/EXPKEYSIG\s+([0-9A-F]{8,40})/i);
      if (noPub) {
        record(
          lastErrUrl,
          `Missing GPG public key (${noPub[1]}). The repository vendor rotated or has not installed its signing key on this server.`,
          noPub[1],
        );
      } else if (expKey) {
        record(
          lastErrUrl,
          `Expired GPG signing key (${expKey[1]}). Install the vendor's updated signing key before trusting updates from this repository.`,
          expKey[1],
        );
      }
    }
    const unsignedMatch = line.match(
      /^E:\s+The repository '(\S+)\s+[^']*' is not signed\.$/,
    );
    if (unsignedMatch) {
      record(
        unsignedMatch[1],
        "Repository metadata could not be verified with a trusted GPG key, so APT refused it.",
      );
      continue;
    }
    const noReleaseMatch = line.match(
      /^E:\s+The repository '(\S+)\s+[^']*' does not have a Release file\.$/,
    );
    if (noReleaseMatch) {
      record(
        noReleaseMatch[1],
        "Repository does not publish a Release file for this Debian/Ubuntu suite (404 or unsupported distribution codename).",
      );
    }
  }
  return [...byUrl.values()];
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
  const client = useQueryClient();
  const [search, setSearch] = useState(""),
    [applied, setApplied] = useState(""),
    [detail, setDetail] = useState<string | null>(null),
    [install, setInstall] = useState(""),
    [request, setRequest] = useState<TransactionRequest | null>(null),
    [sourceToggle, setSourceToggle] = useState<{
      source: AptSource;
      enabled: boolean;
    } | null>(null),
    [sourceBusy, setSourceBusy] = useState(false),
    [sourceError, setSourceError] = useState("");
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
  const sources = useQuery({
    queryKey: ["package-sources"],
    queryFn: () => api<AptSourcesResponse>("/packages/sources"),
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
  async function applySourceToggle() {
    if (!sourceToggle) return;
    setSourceBusy(true);
    setSourceError("");
    try {
      await mutate("/operations", {
        operation: {
          operation: "set_apt_source",
          file: sourceToggle.source.file,
          enabled: sourceToggle.enabled,
        },
        confirmed: true,
      });
      await client.invalidateQueries({ queryKey: ["package-sources"] });
      setSourceToggle(null);
    } catch (e) {
      setSourceError((e as Error).message);
    } finally {
      setSourceBusy(false);
    }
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

      {sources.data && sources.data.sources.length > 0 && (
        <section className="panel settings-panel">
          <div className="section-toolbar">
            <h3>APT repositories</h3>
            <span className="muted">
              {sources.data.sources.filter((s) => s.enabled).length} of{" "}
              {sources.data.sources.length} enabled
            </span>
          </div>
          <DataTable
            rows={sources.data.sources}
            label="APT repositories"
            columns={[
              {
                key: "file",
                label: "Source",
                render: (s) => (
                  <>
                    <strong>{s.file}</strong>{" "}
                    {s.protected && <Badge tone="neutral">System</Badge>}
                  </>
                ),
              },
              {
                key: "uris",
                label: "Repository",
                render: (s) => (
                  <div>
                    <div>{s.uris.join(", ")}</div>
                    <span className="muted">
                      {[s.suites.join(", "), s.components.join(" ")]
                        .filter(Boolean)
                        .join(" · ")}
                    </span>
                  </div>
                ),
              },
              {
                key: "signed_by",
                label: "Signing key",
                render: (s) =>
                  s.keyring_exists === false ? (
                    <Badge tone="warn">Missing keyring</Badge>
                  ) : (
                    <span className="muted">
                      {s.signed_by ?? "System keyring"}
                    </span>
                  ),
              },
              {
                key: "enabled",
                label: "State",
                render: (s) => (
                  <Badge tone={s.enabled ? "good" : "neutral"}>
                    {s.enabled ? "Enabled" : "Disabled"}
                  </Badge>
                ),
              },
              ...(writable
                ? [
                    {
                      key: "actions",
                      label: "",
                      render: (s: AptSource) =>
                        s.protected ? (
                          <span className="muted">Protected</span>
                        ) : (
                          <Button
                            size="sm"
                            variant="outline"
                            onClick={() => {
                              setSourceError("");
                              setSourceToggle({
                                source: s,
                                enabled: !s.enabled,
                              });
                            }}
                          >
                            {s.enabled ? "Disable…" : "Enable…"}
                          </Button>
                        ),
                    },
                  ]
                : []),
            ]}
          />
        </section>
      )}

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
      <TransactionDialog
        request={request}
        sources={sources.data?.sources ?? []}
        writable={writable}
        onClose={() => setRequest(null)}
      />
      <Modal
        open={sourceToggle !== null}
        onOpenChange={(open) => !open && !sourceBusy && setSourceToggle(null)}
        title={
          sourceToggle
            ? `${sourceToggle.enabled ? "Enable" : "Disable"} ${sourceToggle.source.file}`
            : "APT repository"
        }
        description={
          sourceToggle
            ? sourceToggle.enabled
              ? `Re-enables ${sourceToggle.source.uris.join(", ")} in /etc/apt/sources.list.d/${sourceToggle.source.file}. Run Refresh package lists afterwards to download its package index.`
              : `Comments out or sets Enabled: no in /etc/apt/sources.list.d/${sourceToggle.source.file} (${sourceToggle.source.uris.join(", ")}) so broken third-party repositories do not block apt-get update. You can re-enable it here once its GPG key or URL is fixed.`
            : ""
        }
      >
        {sourceError && <Notice kind="error">{sourceError}</Notice>}
        <div className="form-actions">
          <Button
            variant="outline"
            disabled={sourceBusy}
            onClick={() => setSourceToggle(null)}
          >
            Cancel
          </Button>
          <Button
            variant={sourceToggle?.enabled ? "default" : "destructive"}
            disabled={sourceBusy}
            onClick={() => void applySourceToggle()}
          >
            {sourceBusy
              ? "Applying…"
              : sourceToggle?.enabled
                ? "Enable repository"
                : "Disable repository"}
          </Button>
        </div>
      </Modal>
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
  sources = [],
  writable = false,
  onClose,
}: {
  request: TransactionRequest | null;
  sources?: AptSource[];
  writable?: boolean;
  onClose: () => void;
}) {
  const client = useQueryClient();
  const [jobId, setJobId] = useState<string | null>(null),
    [busy, setBusy] = useState(false),
    [disablingFile, setDisablingFile] = useState<string | null>(null),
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
  const [wsLive, setWsLive] = useState(false);
  const job = useQuery({
    queryKey: ["job", jobId],
    queryFn: () => api<OperationJob>(`/jobs/${encodeURIComponent(jobId!)}`),
    enabled: !!jobId,
    refetchInterval: (q) =>
      wsLive || FINISHED.includes(q.state.data?.status ?? "") ? false : 1500,
  });
  const finished = FINISHED.includes(job.data?.status ?? "");
  useEffect(() => {
    if (!jobId || finished || typeof WebSocket === "undefined") {
      setWsLive(false);
      return;
    }
    let stopped = false;
    let socket: WebSocket | undefined;
    try {
      socket = new WebSocket(
        `${location.protocol === "https:" ? "wss:" : "ws:"}//${location.host}/api/v1/ws/jobs?job_id=${encodeURIComponent(jobId)}`,
      );
      socket.onopen = () => {
        if (!stopped) setWsLive(true);
      };
      socket.onmessage = (event) => {
        try {
          const msg = JSON.parse(String(event.data)) as {
            type?: string;
            job?: OperationJob;
          };
          if (msg.type === "job" && msg.job) {
            client.setQueryData<OperationJob>(["job", jobId], msg.job);
          }
        } catch {
          /* Ignore malformed frames and keep polling fallback. */
        }
      };
      socket.onclose = () => {
        if (!stopped) setWsLive(false);
      };
      socket.onerror = () => socket?.close();
    } catch {
      setWsLive(false);
    }
    return () => {
      stopped = true;
      socket?.close();
      setWsLive(false);
    };
  }, [jobId, finished, client]);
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

  async function disableSourceAndRetry(file: string) {
    if (!request) return;
    setDisablingFile(file);
    setError("");
    try {
      await mutate("/operations", {
        operation: {
          operation: "set_apt_source",
          file,
          enabled: false,
        },
        confirmed: true,
      });
      await client.invalidateQueries({ queryKey: ["package-sources"] });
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
      setDisablingFile(null);
    }
  }

  const diagnostics =
    job.data?.status === "failed"
      ? diagnoseAptOutput(job.data.output ?? "", sources)
      : [];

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
          {diagnostics.length > 0 && (
            <Notice kind="error">
              <strong>
                APT rejected{" "}
                {diagnostics.length === 1
                  ? "a configured repository"
                  : `${diagnostics.length} configured repositories`}
                .
              </strong>{" "}
              Other signed repositories were still checked, but APT exits with
              status 100 rather than trusting unverified metadata:
              <ul className="package-list">
                {diagnostics.map((d) => (
                  <li key={d.url}>
                    <div>
                      <strong>{d.source ? d.source.file : d.url}</strong>{" "}
                      {d.source && <span className="muted">({d.url})</span>} —{" "}
                      {d.reason}
                    </div>
                    {writable &&
                      d.source &&
                      !d.source.protected &&
                      d.source.enabled && (
                        <div className="row-actions" style={{ marginTop: 6 }}>
                          <Button
                            size="sm"
                            variant="outline"
                            disabled={disablingFile !== null}
                            onClick={() =>
                              void disableSourceAndRetry(d.source!.file)
                            }
                          >
                            {disablingFile === d.source.file
                              ? "Disabling and retrying…"
                              : `Disable ${d.source.file} and retry refresh`}
                          </Button>
                        </div>
                      )}
                  </li>
                ))}
              </ul>
            </Notice>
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
