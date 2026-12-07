import { useEffect, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { useSearchParams } from "react-router-dom";
import { Download, Search, RefreshCw } from "lucide-react";
import { api, mutate } from "../services/api";
import type { JsonValue, LogEntry, Logs, Service } from "../types/api";
import {
  DataTable,
  Notice,
  Loading,
  Failure,
  Badge,
  bytes,
} from "../components/common";
import { Modal } from "../components/dialog";
import { Button } from "../components/ui/button";
type RecordValue = Record<string, JsonValue>;
function object(v: JsonValue | undefined): RecordValue {
  return v && typeof v === "object" && !Array.isArray(v) ? v : {};
}
function array(v: JsonValue | undefined): RecordValue[] {
  return Array.isArray(v) ? v.map(object) : [];
}
function display(v: JsonValue | undefined) {
  return typeof v === "object" ? JSON.stringify(v) : String(v ?? "—");
}
export function Inventory({
  kind,
}: {
  kind:
    | "network"
    | "firewall"
    | "storage"
    | "packages"
    | "ssh"
    | "docker"
    | "scheduler";
}) {
  const [search, setSearch] = useState(""),
    [applied, setApplied] = useState(""),
    [pkgName, setPkgName] = useState<string | null>(null),
    [preview, setPreview] = useState<RecordValue | null>(null),
    [previewBusy, setPreviewBusy] = useState(false),
    [previewError, setPreviewError] = useState("");
  const q = useQuery({
    queryKey: [kind, applied],
    queryFn: () =>
      api<RecordValue>(
        `/${kind}${kind === "packages" ? `?q=${encodeURIComponent(applied)}` : ""}`,
      ),
    retry: false,
  });
  const updates = useQuery({
    queryKey: ["package-updates"],
    queryFn: () => api<RecordValue>("/packages/updates"),
    enabled: kind === "packages",
    retry: false,
  });
  const pkgDetail = useQuery({
    queryKey: ["package-detail", pkgName],
    queryFn: () =>
      api<RecordValue>(`/packages/${encodeURIComponent(pkgName!)}`),
    enabled: kind === "packages" && !!pkgName,
    retry: false,
  });
  async function runPreview(action: "upgrade" | "install", packages: string[]) {
    setPreviewBusy(true);
    setPreviewError("");
    setPreview(null);
    try {
      setPreview(
        await mutate<RecordValue>("/packages/preview", { action, packages }),
      );
    } catch (e) {
      setPreviewError((e as Error).message);
    } finally {
      setPreviewBusy(false);
    }
  }
  if (q.isPending) return <Loading />;
  if (q.error)
    return <Failure error={q.error} retry={() => void q.refetch()} />;
  const d = q.data;
  return (
    <>
      <div className="section-toolbar">
        <span className="muted">Live operating system inventory</span>
        <Button
          variant="outline"
          onClick={() => void q.refetch()}
          disabled={q.isFetching}
        >
          <RefreshCw size={15} />
          Refresh
        </Button>
      </div>
      {d.mutation && <Notice>{display(object(d.mutation).reason)}</Notice>}
      {kind === "network" && (
        <>
          <DataTable
            rows={array(d.interfaces)}
            label="interfaces"
            columns={[
              { key: "ifname", label: "Interface" },
              {
                key: "operstate",
                label: "State",
                render: (r) => (
                  <Badge tone={r.operstate === "UP" ? "good" : "neutral"}>
                    {display(r.operstate)}
                  </Badge>
                ),
              },
              { key: "address", label: "MAC address" },
              {
                key: "addr_info",
                label: "Addresses",
                render: (r) =>
                  array(r.addr_info)
                    .map((a) => `${display(a.local)}/${display(a.prefixlen)}`)
                    .join(", "),
              },
            ]}
          />
          <section className="panel">
            <div className="panel-heading">
              <h3>DNS configuration</h3>
            </div>
            <pre>{display(d.dns)}</pre>
          </section>
          <section className="panel">
            <div className="panel-heading">
              <h3>Listening sockets</h3>
            </div>
            <pre>{display(d.listeners)}</pre>
          </section>
          <details className="panel raw-details">
            <summary>Routing tables</summary>
            <pre>{JSON.stringify(d.routes, null, 2)}</pre>
          </details>
          <Notice>
            Network configuration is disabled until a tested connection rollback
            adapter is available.
          </Notice>
        </>
      )}
      {kind === "storage" && (
        <>
          <DataTable
            rows={array(object(d.devices).blockdevices)}
            label="block devices"
            columns={[
              { key: "name", label: "Device" },
              { key: "model", label: "Model" },
              { key: "type", label: "Type" },
              {
                key: "size",
                label: "Capacity",
                value: (r) => Number(r.size),
                render: (r) => bytes(Number(r.size)),
              },
              { key: "fstype", label: "Filesystem" },
              {
                key: "mountpoints",
                label: "Mount points",
                render: (r) => display(r.mountpoints),
              },
              { key: "ro", label: "Read only" },
            ]}
          />
          <details className="panel raw-details">
            <summary>Partitions and filesystem tree</summary>
            <pre>{JSON.stringify(d.devices, null, 2)}</pre>
          </details>
          <section className="panel">
            <div className="panel-heading">
              <h3>Swap & RAID information</h3>
            </div>
            <pre>
              {display(d.swap)}
              {"\n"}
              {display(d.raid)}
            </pre>
          </section>
        </>
      )}
      {kind === "packages" && (
        <>
          <section className="panel settings-panel">
            <div className="section-toolbar">
              <h3>Pending APT simulation updates</h3>
              <Button
                type="button"
                variant="outline"
                size="sm"
                disabled={previewBusy}
                onClick={() => void runPreview("upgrade", [])}
              >
                {previewBusy ? "Simulating…" : "Preview upgrade transaction"}
              </Button>
            </div>
            {previewError && <Notice kind="error">{previewError}</Notice>}
            {updates.isPending ? (
              <p className="muted">Checking cached APT lists…</p>
            ) : updates.error ? (
              <p className="muted">{updates.error.message}</p>
            ) : (
              <>
                <p>
                  <strong>{display(updates.data.total)}</strong> upgradable{" "}
                  {Number(updates.data.total) === 1 ? "package" : "packages"} (
                  <strong>{display(updates.data.security_count)}</strong>{" "}
                  security) from {display(updates.data.source)}.
                </p>
                {array(updates.data.updates).length > 0 && (
                  <DataTable
                    rows={array(updates.data.updates)}
                    label="pending updates"
                    columns={[
                      {
                        key: "name",
                        label: "Package",
                        render: (r) => <strong>{display(r.name)}</strong>,
                      },
                      { key: "current", label: "Current" },
                      { key: "candidate", label: "Candidate" },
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
                aria-label="Search installed package database"
                placeholder="Search installed package database"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                maxLength={128}
              />
            </label>
            <Button>Search server</Button>
          </form>
          <p className="muted">
            {display(d.total)} matching packages. Showing up to{" "}
            {display(d.limit)} results.
          </p>
          <DataTable
            rows={array(d.packages)}
            label="packages"
            columns={[
              {
                key: "name",
                label: "Package",
                render: (r) => (
                  <button
                    type="button"
                    className="text-button"
                    onClick={() => setPkgName(display(r.name))}
                  >
                    <strong>{display(r.name)}</strong>
                  </button>
                ),
              },
              { key: "version", label: "Installed version" },
              {
                key: "status",
                label: "Status",
                render: (r) => <Badge tone="good">{display(r.status)}</Badge>,
              },
            ]}
          />
          <Modal
            open={pkgName !== null}
            onOpenChange={(v) => {
              if (!v) setPkgName(null);
            }}
            title={pkgName ?? "Package"}
            description="Metadata from dpkg-query -s."
          >
            {pkgDetail.isPending ? (
              <Loading />
            ) : pkgDetail.error ? (
              <Failure error={pkgDetail.error} />
            ) : (
              <>
                <dl className="details-list">
                  {Object.entries(pkgDetail.data).map(([k, v]) => (
                    <div key={k}>
                      <dt>{k.replaceAll("_", " ")}</dt>
                      <dd>{display(v)}</dd>
                    </div>
                  ))}
                </dl>
                {pkgName && (
                  <Button
                    type="button"
                    variant="outline"
                    disabled={previewBusy}
                    onClick={() => {
                      const targetPkg = pkgName;
                      setPkgName(null);
                      void runPreview("install", [targetPkg]);
                    }}
                  >
                    Simulate APT install/upgrade preview
                  </Button>
                )}
              </>
            )}
          </Modal>
          <Modal
            open={preview !== null}
            onOpenChange={(v) => {
              if (!v) setPreview(null);
            }}
            title="APT transaction preview (simulation only)"
            description="Read-only dry run via apt-get -s. No packages were modified."
          >
            {preview && (
              <>
                <Notice>{display(object(preview.mutation).reason)}</Notice>
                <dl className="details-list">
                  <dt>Action</dt>
                  <dd>{display(preview.action)}</dd>
                  <dt>Summary</dt>
                  <dd>{display(preview.summary) || "No changes calculated"}</dd>
                  <dt>Packages to install or upgrade</dt>
                  <dd>{array(preview.install_or_upgrade).length}</dd>
                  <dt>Packages to remove</dt>
                  <dd>{array(preview.remove).length}</dd>
                </dl>
                <details className="panel raw-details">
                  <summary>Simulation output</summary>
                  <pre>{display(preview.output)}</pre>
                </details>
              </>
            )}
          </Modal>
        </>
      )}
      {kind === "firewall" && (
        <section className="panel">
          <div className="panel-heading">
            <h3>{display(d.backend)} status</h3>
          </div>
          <pre>{display(d.status)}</pre>
        </section>
      )}
      {kind === "ssh" && (
        <>
          <Notice>{display(d.warning)}</Notice>
          <section className="panel">
            <div className="panel-heading">
              <h3>{display(d.source)}</h3>
            </div>
            <pre>
              {Array.isArray(d.directives) ? d.directives.join("\n") : ""}
            </pre>
          </section>
        </>
      )}
      {kind === "docker" && (
        <DataTable
          rows={array(d.containers)}
          label="containers"
          columns={[
            { key: "Names", label: "Name" },
            { key: "ID", label: "Container ID" },
            { key: "Image", label: "Image" },
            { key: "Status", label: "Status" },
            { key: "Ports", label: "Ports" },
          ]}
        />
      )}
      {kind === "scheduler" && (
        <DataTable
          rows={array(d.timers)}
          label="timers"
          columns={[
            { key: "name", label: "Timer" },
            { key: "description", label: "Description" },
            { key: "active", label: "State" },
            { key: "sub", label: "Substate" },
          ]}
        />
      )}
    </>
  );
}
export function LogViewer() {
  const [searchParams] = useSearchParams();
  const [unit, setUnit] = useState(() => searchParams.get("unit") ?? ""),
    [priority, setPriority] = useState(""),
    [since, setSince] = useState(""),
    [boot, setBoot] = useState(false),
    [search, setSearch] = useState(""),
    [follow, setFollow] = useState(false),
    [wsLive, setWsLive] = useState(false),
    [liveEntries, setLiveEntries] = useState<LogEntry[]>([]),
    [olderEntries, setOlderEntries] = useState<LogEntry[]>([]),
    [nextCursor, setNextCursor] = useState<string | null>(null),
    [hasMore, setHasMore] = useState(false),
    [loadingMore, setLoadingMore] = useState(false),
    [moreError, setMoreError] = useState("");
  const params = new URLSearchParams();
  if (unit) params.set("unit", unit);
  if (priority) params.set("priority", priority);
  if (since) params.set("since", since.replace("T", " "));
  if (boot) params.set("boot", "true");
  const q = useQuery({
    queryKey: ["logs", unit, priority, since, boot],
    queryFn: () => api<Logs>(`/logs?${params}`),
    refetchInterval: follow && !wsLive ? 5000 : false,
    retry: false,
  });
  useEffect(() => {
    setOlderEntries([]);
    setLiveEntries([]);
    setMoreError("");
    setNextCursor(q.data?.next_cursor ?? null);
    setHasMore(!!q.data?.has_more);
  }, [q.data]);
  useEffect(() => {
    setOlderEntries([]);
    setLiveEntries([]);
    setNextCursor(null);
    setHasMore(false);
    setMoreError("");
  }, [unit, priority, since, boot]);
  useEffect(() => {
    if (!follow) {
      setWsLive(false);
      return;
    }
    let stopped = false,
      socket: WebSocket | undefined,
      timer: ReturnType<typeof setTimeout>;
    const wsParams = new URLSearchParams();
    if (unit) wsParams.set("unit", unit);
    if (priority) wsParams.set("priority", priority);
    if (boot) wsParams.set("boot", "true");
    function connect() {
      if (stopped) return;
      const query = wsParams.toString();
      socket = new WebSocket(
        `${location.protocol === "https:" ? "wss:" : "ws:"}//${location.host}/api/v1/ws/logs${query ? `?${query}` : ""}`,
      );
      socket.onopen = () => setWsLive(true);
      socket.onmessage = (e) => {
        try {
          const entry = JSON.parse(e.data as string) as LogEntry;
          setLiveEntries((prev) => {
            if (
              entry.cursor &&
              prev.some((existing) => existing.cursor === entry.cursor)
            ) {
              return prev;
            }
            return [entry, ...prev].slice(0, 200);
          });
        } catch {
          /* Ignore malformed log frames. */
        }
      };
      socket.onclose = () => {
        setWsLive(false);
        if (!stopped) timer = setTimeout(connect, 5000);
      };
      socket.onerror = () => socket?.close();
    }
    connect();
    return () => {
      stopped = true;
      clearTimeout(timer);
      socket?.close();
      setWsLive(false);
    };
  }, [follow, unit, priority, boot]);
  const services = useQuery({
    queryKey: ["services"],
    queryFn: () => api<Service[]>("/services"),
    retry: false,
  });
  async function loadOlder() {
    if (!nextCursor || loadingMore) return;
    setLoadingMore(true);
    setMoreError("");
    try {
      const pageParams = new URLSearchParams(params);
      pageParams.set("cursor", nextCursor);
      const page = await api<Logs>(`/logs?${pageParams}`);
      setOlderEntries((prev) => {
        const seen = new Set(prev.map((e) => e.cursor).filter(Boolean));
        const extra = page.entries.filter(
          (e) => !e.cursor || !seen.has(e.cursor),
        );
        return [...prev, ...extra];
      });
      setNextCursor(page.next_cursor ?? null);
      setHasMore(!!page.has_more);
    } catch (e) {
      setMoreError((e as Error).message);
    } finally {
      setLoadingMore(false);
    }
  }
  const combined = (() => {
    const seen = new Set<string>();
    const all: LogEntry[] = [];
    for (const entry of [
      ...liveEntries,
      ...(q.data?.entries ?? []),
      ...olderEntries,
    ]) {
      if (entry.cursor) {
        if (seen.has(entry.cursor)) continue;
        seen.add(entry.cursor);
      }
      all.push(entry);
    }
    return all;
  })();
  const rows = combined.filter((r) =>
    display(r.message).toLowerCase().includes(search.toLowerCase()),
  );
  function download() {
    const u = URL.createObjectURL(
      new Blob([JSON.stringify(rows, null, 2)], { type: "application/json" }),
    );
    const a = document.createElement("a");
    a.href = u;
    a.download = "linuxpilot-journal.json";
    a.click();
    URL.revokeObjectURL(u);
  }
  return (
    <>
      <div className="panel log-filters">
        <label>
          Service
          <select value={unit} onChange={(e) => setUnit(e.target.value)}>
            <option value="">All visible services</option>
            {services.data
              ?.filter((v) => v.name.endsWith(".service"))
              .map((v) => (
                <option key={v.name}>{v.name}</option>
              ))}
          </select>
        </label>
        <label>
          Severity
          <select
            value={priority}
            onChange={(e) => setPriority(e.target.value)}
          >
            <option value="">All priorities</option>
            <option value="3">Errors and above</option>
            <option value="4">Warnings and above</option>
            <option value="6">Information and above</option>
          </select>
        </label>
        <label>
          Since
          <input
            type="datetime-local"
            value={since}
            onChange={(e) => setSince(e.target.value)}
          />
        </label>
        <label className="checkbox">
          <input
            type="checkbox"
            checked={boot}
            onChange={(e) => setBoot(e.target.checked)}
          />
          Current boot
        </label>
        <label className="checkbox">
          <input
            type="checkbox"
            checked={follow}
            onChange={(e) => setFollow(e.target.checked)}
          />
          {follow && wsLive ? "Live stream (WebSocket)" : "Live stream"}
        </label>
        <Button variant="outline" disabled={!rows.length} onClick={download}>
          <Download size={15} />
          Export
        </Button>
      </div>
      <label className="search log-search">
        <Search size={16} />
        <input
          aria-label="Search log messages"
          placeholder="Search the loaded messages…"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
        />
      </label>
      {q.isPending ? (
        <Loading />
      ) : q.error ? (
        <Failure error={q.error} />
      ) : (
        <>
          <Notice>
            {q.data.scope}. Showing {rows.length} loaded{" "}
            {rows.length === 1 ? "entry" : "entries"} (page limit {q.data.limit}
            ); exports include only loaded, filtered entries.
          </Notice>
          {moreError && <Notice kind="error">{moreError}</Notice>}
          <DataTable
            rows={rows}
            label="log entries"
            columns={[
              {
                key: "timestamp",
                label: "Time",
                render: (r) =>
                  new Date(Number(r.timestamp) / 1000).toLocaleString(),
              },
              {
                key: "priority",
                label: "Priority",
                render: (r) => (
                  <Badge tone={Number(r.priority) <= 4 ? "warn" : "neutral"}>
                    {r.priority}
                  </Badge>
                ),
              },
              { key: "unit", label: "Service" },
              {
                key: "message",
                label: "Message",
                render: (r) => (
                  <span className="log-message">{display(r.message)}</span>
                ),
              },
            ]}
          />
          {hasMore && nextCursor && (
            <div className="section-toolbar">
              <span className="muted">
                More journal entries are available before the oldest loaded
                entry.
              </span>
              <Button
                variant="outline"
                disabled={loadingMore}
                onClick={() => void loadOlder()}
              >
                {loadingMore ? "Loading older…" : "Load older entries"}
              </Button>
            </div>
          )}
        </>
      )}
    </>
  );
}
