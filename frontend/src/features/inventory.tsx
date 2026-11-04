import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Download, Search, RefreshCw } from "lucide-react";
import { api } from "../services/api";
import type { JsonValue, Logs, Service } from "../types/api";
import {
  DataTable,
  Notice,
  Loading,
  Failure,
  Badge,
  bytes,
} from "../components/common";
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
    [applied, setApplied] = useState("");
  const q = useQuery({
    queryKey: [kind, applied],
    queryFn: () =>
      api<RecordValue>(
        `/${kind}${kind === "packages" ? `?q=${encodeURIComponent(applied)}` : ""}`,
      ),
    retry: false,
  });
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
                render: (r) => <strong>{display(r.name)}</strong>,
              },
              { key: "version", label: "Installed version" },
              {
                key: "status",
                label: "Status",
                render: (r) => <Badge tone="good">{display(r.status)}</Badge>,
              },
            ]}
          />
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
  const [unit, setUnit] = useState(""),
    [priority, setPriority] = useState(""),
    [since, setSince] = useState(""),
    [boot, setBoot] = useState(false),
    [search, setSearch] = useState(""),
    [follow, setFollow] = useState(false);
  const params = new URLSearchParams();
  if (unit) params.set("unit", unit);
  if (priority) params.set("priority", priority);
  if (since) params.set("since", since.replace("T", " "));
  if (boot) params.set("boot", "true");
  const q = useQuery({
    queryKey: ["logs", unit, priority, since, boot],
    queryFn: () => api<Logs>(`/logs?${params}`),
    refetchInterval: follow ? 5000 : false,
    retry: false,
  });
  const services = useQuery({
    queryKey: ["services"],
    queryFn: () => api<Service[]>("/services"),
    retry: false,
  });
  const rows = (q.data?.entries ?? []).filter((r) =>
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
          Refresh every 5s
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
            {q.data.scope}. Latest {q.data.limit} entries; exports include only
            loaded, filtered entries.
          </Notice>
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
        </>
      )}
    </>
  );
}
