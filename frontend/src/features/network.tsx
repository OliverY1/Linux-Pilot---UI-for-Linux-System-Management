import { useCallback, useId, useState, type FormEvent } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Network as NetworkIcon,
  Plus,
  Power,
  RefreshCw,
  Route,
  SlidersHorizontal,
  Trash2,
  X,
} from "lucide-react";
import { api, mutate } from "../services/api";
import type {
  NetworkChange,
  NetworkInterface,
  NetworkRoute,
  NetworkStatus,
} from "../types/api";
import { useAllowed } from "../app/context";
import {
  Badge,
  DataTable,
  Failure,
  Loading,
  Notice,
} from "../components/common";
import { Modal, useActions } from "../components/dialog";
import { RollbackBanner } from "../components/rollback";
import { Button } from "../components/ui/button";

const ROLLBACK_OPTIONS = [30, 60, 120, 180, 300] as const;

function backendLabel(backend?: string): string {
  switch (backend) {
    case "netplan":
      return "netplan";
    case "networkmanager":
      return "NetworkManager";
    case "systemd-networkd":
      return "systemd-networkd";
    case "ifupdown":
      return "ifupdown";
    default:
      return "Unidentified";
  }
}

export function Network() {
  const canManage = useAllowed("network.manage");
  const { notify } = useActions();
  const client = useQueryClient();

  const q = useQuery({
    queryKey: ["network"],
    queryFn: () => api<NetworkStatus>("/network"),
    retry: false,
  });

  const [rollbackSeconds, setRollbackSeconds] = useState(60);
  const [addIpTarget, setAddIpTarget] = useState<string | null>(null);
  const [cidrInput, setCidrInput] = useState("");
  const [cidrError, setCidrError] = useState("");

  const [mtuTarget, setMtuTarget] = useState<NetworkInterface | null>(null);
  const [mtuInput, setMtuInput] = useState("1500");
  const [mtuError, setMtuError] = useState("");

  const [routeModalOpen, setRouteModalOpen] = useState(false);
  const [routeDst, setRouteDst] = useState("");
  const [routeGateway, setRouteGateway] = useState("");
  const [routeDev, setRouteDev] = useState("");
  const [routeMetric, setRouteMetric] = useState("");
  const [routeError, setRouteError] = useState("");

  const [confirming, setConfirming] = useState<{
    change: NetworkChange;
    title: string;
    description: string;
    warning?: string;
  } | null>(null);
  const [busy, setBusy] = useState(false);
  const [modalError, setModalError] = useState("");

  const timeoutId = useId();
  const cidrId = useId();
  const cidrHelpId = useId();
  const mtuId = useId();
  const mtuHelpId = useId();
  const routeDstId = useId();
  const routeDstHelpId = useId();
  const routeGwId = useId();
  const routeDevId = useId();
  const routeMetricId = useId();

  const handleSettled = useCallback(
    (message: string) => {
      notify(message);
      void client.invalidateQueries({ queryKey: ["network"] });
    },
    [client, notify],
  );

  if (q.isPending) return <Loading />;
  if (q.error)
    return <Failure error={q.error} retry={() => void q.refetch()} />;

  const status = q.data;
  const pending = status.pending_rollback;
  const writable =
    canManage && status.installed === true && status.management && !pending;
  const editableIfaces = status.interfaces.filter((i) => !i.protected);

  async function applyChange() {
    if (!confirming) return;
    setBusy(true);
    setModalError("");
    try {
      await mutate("/operations", {
        operation: {
          operation: "network",
          change: confirming.change,
          rollback_seconds: rollbackSeconds,
        },
        confirmed: true,
      });
      setConfirming(null);
      notify(
        `Network change applied. Confirm within ${rollbackSeconds}s to keep it.`,
      );
      await client.invalidateQueries({ queryKey: ["network"] });
    } catch (e) {
      setModalError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }

  function submitAddIp(e: FormEvent) {
    e.preventDefault();
    if (!addIpTarget) return;
    const cidr = cidrInput.trim();
    if (!cidr || !cidr.includes("/")) {
      setCidrError(
        "Enter an IPv4 or IPv6 address with prefix length (e.g. 192.168.1.50/24).",
      );
      return;
    }
    const iface = addIpTarget;
    setAddIpTarget(null);
    setCidrInput("");
    setCidrError("");
    setModalError("");
    setConfirming({
      change: { action: "add_address", interface: iface, cidr },
      title: `Add IP address to ${iface}`,
      description: `Assign ${cidr} to interface ${iface} via iproute2.`,
    });
  }

  function submitMtu(e: FormEvent) {
    e.preventDefault();
    if (!mtuTarget) return;
    const parsed = Number(mtuInput.trim());
    if (!Number.isInteger(parsed) || parsed < 576 || parsed > 9000) {
      setMtuError("MTU must be a whole number between 576 and 9000 bytes.");
      return;
    }
    const iface = mtuTarget.ifname;
    setMtuTarget(null);
    setMtuError("");
    setModalError("");
    setConfirming({
      change: { action: "set_mtu", interface: iface, mtu: parsed },
      title: `Change MTU on ${iface}`,
      description: `Set MTU on ${iface} to ${parsed} bytes.`,
      warning:
        parsed > 1500
          ? "Jumbo frames (>1500 bytes) can break connections if your switch or router does not support them."
          : undefined,
    });
  }

  function submitAddRoute(e: FormEvent) {
    e.preventDefault();
    const destination = routeDst.trim();
    const gateway = routeGateway.trim();
    const iface = routeDev || editableIfaces[0]?.ifname || "";
    const metricRaw = routeMetric.trim();
    if (!destination) {
      setRouteError(
        "Enter 'default' or a CIDR destination (e.g. 10.20.0.0/16).",
      );
      return;
    }
    if (!iface) {
      setRouteError("Select a non-loopback network interface.");
      return;
    }
    let metric: number | undefined;
    if (metricRaw) {
      const m = Number(metricRaw);
      if (!Number.isInteger(m) || m < 1) {
        setRouteError("Metric must be a positive integer.");
        return;
      }
      metric = m;
    }
    setRouteModalOpen(false);
    setRouteDst("");
    setRouteGateway("");
    setRouteMetric("");
    setRouteError("");
    setModalError("");
    setConfirming({
      change: {
        action: "add_route",
        destination,
        interface: iface,
        ...(gateway ? { gateway } : {}),
        ...(metric !== undefined ? { metric } : {}),
      },
      title: "Add static route",
      description: `Install route ${destination}${gateway ? ` via ${gateway}` : ""} on ${iface}${metric ? ` (metric ${metric})` : ""}.`,
      warning:
        destination === "default"
          ? "Replacing the default route can immediately redirect or drop your management session if the gateway is unreachable."
          : undefined,
    });
  }

  function requestLinkToggle(iface: NetworkInterface) {
    const bringUp = !(iface.admin_up ?? iface.operstate === "UP");
    setModalError("");
    setConfirming({
      change: {
        action: "set_link_state",
        interface: iface.ifname,
        up: bringUp,
      },
      title: bringUp
        ? `Bring ${iface.ifname} up`
        : `Bring ${iface.ifname} down`,
      description: bringUp
        ? `Administratively enable interface ${iface.ifname}.`
        : `Administratively disable interface ${iface.ifname}.`,
      warning: !bringUp
        ? `Taking ${iface.ifname} down will drop all active SSH and HTTP connections using this interface until confirmed or automatically rolled back.`
        : undefined,
    });
  }

  function requestDeleteRoute(route: NetworkRoute) {
    setModalError("");
    setConfirming({
      change: {
        action: "delete_route",
        destination: route.dst,
        interface: route.dev,
        ...(route.gateway ? { gateway: route.gateway } : {}),
        ...(route.metric ? { metric: route.metric } : {}),
      },
      title: "Delete route",
      description: `Remove route ${route.dst}${route.gateway ? ` via ${route.gateway}` : ""} on ${route.dev}.`,
      warning:
        route.dst === "default"
          ? "Deleting the default route may sever remote access until the rollback timer restores it."
          : undefined,
    });
  }

  return (
    <>
      {pending && (
        <RollbackBanner
          pending={pending}
          canManage={canManage && status.management}
          onSettled={handleSettled}
        />
      )}

      <div className="section-toolbar">
        <div className="row-actions">
          <Badge tone={status.installed ? "good" : "warn"}>
            {status.installed ? "iproute2 available" : "iproute2 missing"}
          </Badge>
          {status.persistence_backend && (
            <Badge tone="neutral">
              Persistence: {backendLabel(status.persistence_backend)}
            </Badge>
          )}
          <label htmlFor={timeoutId} className="inline-label">
            Rollback timer
            <select
              id={timeoutId}
              value={rollbackSeconds}
              onChange={(e) => setRollbackSeconds(Number(e.target.value))}
              disabled={!writable}
            >
              {ROLLBACK_OPTIONS.map((sec) => (
                <option key={sec} value={sec}>
                  {sec}s
                </option>
              ))}
            </select>
          </label>
        </div>
        <div className="row-actions">
          <Button
            type="button"
            variant="outline"
            onClick={() => {
              setRouteDev(editableIfaces[0]?.ifname ?? "");
              setRouteError("");
              setRouteModalOpen(true);
            }}
            disabled={!writable || editableIfaces.length === 0}
          >
            <Plus size={15} />
            Add route
          </Button>
          <Button
            type="button"
            variant="outline"
            onClick={() => void q.refetch()}
            disabled={q.isFetching}
          >
            <RefreshCw size={15} />
            Refresh
          </Button>
        </div>
      </div>

      {status.reason && <Notice kind="warning">{status.reason}</Notice>}
      {status.installed && status.runtime_only_note && (
        <Notice>{status.runtime_only_note}</Notice>
      )}
      {status.installed && !canManage && (
        <Notice>
          Turn on administrative access in the top bar to modify interfaces,
          addresses, or routes.
        </Notice>
      )}
      {status.installed &&
        canManage &&
        !status.management &&
        status.helper_available !== false && (
          <Notice kind="warning">
            Network changes are disabled in /etc/linuxpilot/helper.toml
            (network_management = false).
          </Notice>
        )}

      <section className="panel">
        <div className="panel-heading">
          <h3>
            <NetworkIcon size={16} aria-hidden="true" /> Interfaces
          </h3>
        </div>
        <DataTable
          rows={status.interfaces}
          label="network interfaces"
          columns={[
            {
              key: "ifname",
              label: "Interface",
              render: (iface) => (
                <div className="row-actions">
                  <strong>{iface.ifname}</strong>
                  {iface.protected && <Badge tone="neutral">Protected</Badge>}
                </div>
              ),
            },
            {
              key: "operstate",
              label: "State",
              render: (iface) => (
                <Badge
                  tone={
                    iface.operstate === "UP"
                      ? "good"
                      : iface.operstate === "DOWN"
                        ? "warn"
                        : "neutral"
                  }
                >
                  {iface.operstate}
                </Badge>
              ),
            },
            {
              key: "mtu",
              label: "MTU",
              value: (iface) => iface.mtu ?? 0,
              render: (iface) => (iface.mtu ? String(iface.mtu) : "—"),
            },
            {
              key: "address",
              label: "MAC address",
              render: (iface) => <code>{iface.address || "—"}</code>,
            },
            {
              key: "addr_info",
              label: "Addresses",
              render: (iface) =>
                iface.addr_info.length === 0 ? (
                  <span className="muted">None</span>
                ) : (
                  <div className="row-actions">
                    {iface.addr_info.map((addr) => (
                      <span key={addr.cidr} className="row-actions">
                        <code>{addr.cidr}</code>
                        {addr.removable && writable && (
                          <Button
                            type="button"
                            size="sm"
                            variant="ghost"
                            aria-label={`Remove ${addr.cidr} from ${iface.ifname}`}
                            onClick={() => {
                              setModalError("");
                              setConfirming({
                                change: {
                                  action: "delete_address",
                                  interface: iface.ifname,
                                  cidr: addr.cidr,
                                },
                                title: `Remove ${addr.cidr}`,
                                description: `Delete IP address ${addr.cidr} from ${iface.ifname}.`,
                                warning:
                                  "Removing the address you are currently connected to will interrupt access until confirmed or rolled back.",
                              });
                            }}
                          >
                            <X size={13} aria-hidden="true" />
                          </Button>
                        )}
                      </span>
                    ))}
                  </div>
                ),
            },
            {
              key: "actions",
              label: "Actions",
              render: (iface) => {
                if (iface.protected) {
                  return <span className="muted">Loopback protected</span>;
                }
                const isUp = iface.admin_up ?? iface.operstate === "UP";
                return (
                  <div className="row-actions">
                    <Button
                      type="button"
                      size="sm"
                      variant="outline"
                      disabled={!writable}
                      aria-label={
                        isUp
                          ? `Bring ${iface.ifname} down`
                          : `Bring ${iface.ifname} up`
                      }
                      onClick={() => requestLinkToggle(iface)}
                    >
                      <Power size={14} aria-hidden="true" />
                      {isUp ? "Down" : "Up"}
                    </Button>
                    <Button
                      type="button"
                      size="sm"
                      variant="outline"
                      disabled={!writable}
                      aria-label={`Add IP address to ${iface.ifname}`}
                      onClick={() => {
                        setCidrInput("");
                        setCidrError("");
                        setAddIpTarget(iface.ifname);
                      }}
                    >
                      <Plus size={14} aria-hidden="true" />
                      Add IP
                    </Button>
                    <Button
                      type="button"
                      size="sm"
                      variant="ghost"
                      disabled={!writable}
                      aria-label={`Set MTU for ${iface.ifname}`}
                      onClick={() => {
                        setMtuInput(String(iface.mtu ?? 1500));
                        setMtuError("");
                        setMtuTarget(iface);
                      }}
                    >
                      <SlidersHorizontal size={14} aria-hidden="true" />
                      MTU
                    </Button>
                  </div>
                );
              },
            },
          ]}
        />
      </section>

      <section className="panel">
        <div className="panel-heading">
          <h3>
            <Route size={16} aria-hidden="true" /> Routing table
          </h3>
        </div>
        <DataTable
          rows={status.routes}
          label="network routes"
          columns={[
            {
              key: "family",
              label: "Family",
              render: (r) => (
                <Badge tone="neutral">
                  {r.family === "inet6" ? "IPv6" : "IPv4"}
                </Badge>
              ),
            },
            {
              key: "dst",
              label: "Destination",
              render: (r) => <code>{r.dst}</code>,
            },
            {
              key: "gateway",
              label: "Gateway",
              render: (r) => <code>{r.gateway || "Direct"}</code>,
            },
            { key: "dev", label: "Interface" },
            {
              key: "protocol",
              label: "Protocol",
              render: (r) => <Badge tone="neutral">{r.protocol || "—"}</Badge>,
            },
            {
              key: "metric",
              label: "Metric",
              value: (r) => r.metric ?? 0,
              render: (r) => (r.metric != null ? String(r.metric) : "—"),
            },
            {
              key: "actions",
              label: "Actions",
              render: (r) =>
                r.removable ? (
                  <Button
                    type="button"
                    size="sm"
                    variant="ghost"
                    disabled={!writable}
                    aria-label={`Delete route ${r.dst} on ${r.dev}`}
                    onClick={() => requestDeleteRoute(r)}
                  >
                    <Trash2 size={14} aria-hidden="true" />
                    Delete
                  </Button>
                ) : (
                  <span className="muted">Kernel</span>
                ),
            },
          ]}
        />
      </section>

      <section className="panel">
        <div className="panel-heading">
          <h3>DNS configuration</h3>
        </div>
        <div className="row-actions">
          <span className="muted">Nameservers:</span>
          {status.dns.nameservers.length > 0 ? (
            status.dns.nameservers.map((ns) => <code key={ns}>{ns}</code>)
          ) : (
            <span className="muted">None listed in /etc/resolv.conf</span>
          )}
        </div>
        {status.dns.search.length > 0 && (
          <p className="muted">
            Search domains: <code>{status.dns.search.join(", ")}</code>
          </p>
        )}
        <details className="raw-details">
          <summary>Raw /etc/resolv.conf</summary>
          <pre>{status.dns.raw || "Empty"}</pre>
        </details>
      </section>

      <section className="panel">
        <div className="panel-heading">
          <h3>Listening sockets</h3>
        </div>
        <pre>
          {status.listeners || "No listening TCP/UDP sockets reported."}
        </pre>
      </section>

      <Modal
        open={addIpTarget !== null}
        onOpenChange={(o) => {
          if (!o) setAddIpTarget(null);
        }}
        title={
          addIpTarget ? `Add IP address to ${addIpTarget}` : "Add IP address"
        }
        description="Assign an IPv4 or IPv6 CIDR address. Loopback and fe80:: link-local ranges are refused."
      >
        <form className="stack" onSubmit={submitAddIp} noValidate>
          {cidrError && (
            <Notice kind="error">
              <span role="alert">{cidrError}</span>
            </Notice>
          )}
          <div>
            <label htmlFor={cidrId}>IP address / prefix (CIDR)</label>
            <p id={cidrHelpId} className="muted">
              Example: 192.168.1.50/24 or 2001:db8::50/64.
            </p>
            <input
              id={cidrId}
              name="cidr"
              type="text"
              required
              autoCorrect="off"
              autoCapitalize="none"
              spellCheck={false}
              aria-describedby={cidrHelpId}
              aria-invalid={cidrError ? "true" : undefined}
              value={cidrInput}
              onChange={(e) => {
                setCidrInput(e.target.value);
                if (cidrError) setCidrError("");
              }}
            />
          </div>
          <Button type="submit">Review change</Button>
        </form>
      </Modal>

      <Modal
        open={mtuTarget !== null}
        onOpenChange={(o) => {
          if (!o) setMtuTarget(null);
        }}
        title={mtuTarget ? `Set MTU for ${mtuTarget.ifname}` : "Set MTU"}
        description="Adjust maximum transmission unit (576 to 9000 bytes) with automatic rollback."
      >
        <form className="stack" onSubmit={submitMtu} noValidate>
          {mtuError && (
            <Notice kind="error">
              <span role="alert">{mtuError}</span>
            </Notice>
          )}
          <div>
            <label htmlFor={mtuId}>MTU (bytes)</label>
            <p id={mtuHelpId} className="muted">
              Standard Ethernet is 1500. Allowed range: 576–9000.
            </p>
            <input
              id={mtuId}
              name="mtu"
              type="text"
              inputMode="numeric"
              required
              aria-describedby={mtuHelpId}
              aria-invalid={mtuError ? "true" : undefined}
              value={mtuInput}
              onChange={(e) => {
                setMtuInput(e.target.value);
                if (mtuError) setMtuError("");
              }}
            />
          </div>
          <Button type="submit">Review change</Button>
        </form>
      </Modal>

      <Modal
        open={routeModalOpen}
        onOpenChange={setRouteModalOpen}
        title="Add static route"
        description="Install an IPv4 or IPv6 runtime route guarded by the dead-man's-switch rollback timer."
      >
        <form className="stack" onSubmit={submitAddRoute} noValidate>
          {routeError && (
            <Notice kind="error">
              <span role="alert">{routeError}</span>
            </Notice>
          )}
          <div>
            <label htmlFor={routeDstId}>Destination</label>
            <p id={routeDstHelpId} className="muted">
              Use default or a CIDR subnet such as 10.20.0.0/16.
            </p>
            <input
              id={routeDstId}
              name="destination"
              type="text"
              required
              autoCorrect="off"
              autoCapitalize="none"
              spellCheck={false}
              aria-describedby={routeDstHelpId}
              aria-invalid={routeError ? "true" : undefined}
              value={routeDst}
              onChange={(e) => {
                setRouteDst(e.target.value);
                if (routeError) setRouteError("");
              }}
            />
          </div>
          <div>
            <label htmlFor={routeGwId}>Gateway IP (optional)</label>
            <input
              id={routeGwId}
              name="gateway"
              type="text"
              autoCorrect="off"
              autoCapitalize="none"
              spellCheck={false}
              value={routeGateway}
              onChange={(e) => setRouteGateway(e.target.value)}
            />
          </div>
          <div>
            <label htmlFor={routeDevId}>Interface</label>
            <select
              id={routeDevId}
              name="interface"
              value={routeDev}
              onChange={(e) => setRouteDev(e.target.value)}
            >
              {editableIfaces.map((i) => (
                <option key={i.ifname} value={i.ifname}>
                  {i.ifname} ({i.operstate})
                </option>
              ))}
            </select>
          </div>
          <div>
            <label htmlFor={routeMetricId}>Metric (optional)</label>
            <input
              id={routeMetricId}
              name="metric"
              type="text"
              inputMode="numeric"
              value={routeMetric}
              onChange={(e) => setRouteMetric(e.target.value)}
            />
          </div>
          <Button type="submit">Review change</Button>
        </form>
      </Modal>

      <Modal
        open={confirming !== null}
        onOpenChange={(o) => {
          if (!o && !busy) setConfirming(null);
        }}
        title={confirming?.title ?? "Confirm network change"}
        description={
          confirming
            ? `${confirming.description} Automatically reverts in ${rollbackSeconds}s if unconfirmed.`
            : ""
        }
      >
        <div className="stack">
          {confirming?.warning && (
            <Notice kind="warning">{confirming.warning}</Notice>
          )}
          {modalError && (
            <Notice kind="error">
              <span role="alert">{modalError}</span>
            </Notice>
          )}
          <div className="row-actions">
            <Button
              type="button"
              disabled={busy}
              onClick={() => void applyChange()}
            >
              {busy ? "Applying…" : "Apply with rollback"}
            </Button>
            <Button
              type="button"
              variant="outline"
              disabled={busy}
              onClick={() => setConfirming(null)}
            >
              Cancel
            </Button>
          </div>
        </div>
      </Modal>
    </>
  );
}
