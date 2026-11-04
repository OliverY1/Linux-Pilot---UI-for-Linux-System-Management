import { useQuery } from "@tanstack/react-query";
import {
  Cpu,
  MemoryStick,
  ArrowDownUp,
  Clock,
  HardDrive,
  Activity,
  ArrowUpRight,
} from "lucide-react";
import {
  AreaChart,
  Area,
  XAxis,
  YAxis,
  CartesianGrid,
  Tooltip,
  ResponsiveContainer,
} from "recharts";
import type { Metrics, Service } from "../types/api";
import { api } from "../services/api";
import {
  Loading,
  Failure,
  bytes,
  duration,
  Badge,
  Notice,
  DataTable,
} from "../components/common";
export function Dashboard({
  metrics,
  monitoring = false,
}: {
  metrics: Metrics | null | undefined;
  monitoring?: boolean;
}) {
  const history = useQuery({
    queryKey: ["history"],
    queryFn: () => api<Metrics[]>("/metrics/history"),
  });
  const services = useQuery({
    queryKey: ["services"],
    queryFn: () => api<Service[]>("/services"),
    refetchInterval: 30000,
    retry: false,
  });
  if (!metrics) return <Loading />;
  const m = metrics,
    used = m.memory_total ? (m.memory_used / m.memory_total) * 100 : 0,
    rx = m.networks.reduce((n, i) => n + i.received_per_second, 0),
    tx = m.networks.reduce((n, i) => n + i.transmitted_per_second, 0);
  const data = (history.data ?? []).map((h) => ({
    time: new Date(h.timestamp * 1000).toLocaleTimeString([], {
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    }),
    cpu: h.cpu_percent,
    memory: h.memory_total ? (h.memory_used / h.memory_total) * 100 : 0,
  }));
  return (
    <>
      <div className="host-banner">
        <div className="host-symbol">
          <Activity size={24} />
        </div>
        <div>
          <div className="eyebrow">CONNECTED HOST</div>
          <h2>{m.hostname}</h2>
          <span className="muted">
            {m.os} <span className="separator">/</span> {m.architecture}
          </span>
        </div>
        <Badge tone={m.cpu_percent > 90 || used > 90 ? "warn" : "good"}>
          {m.cpu_percent > 90 || used > 90
            ? "Elevated resource usage"
            : "Resources within thresholds"}
        </Badge>
      </div>
      <div className="stat-grid">
        {[
          {
            label: "CPU USAGE",
            value: `${m.cpu_percent.toFixed(1)}%`,
            sub: `${m.cores.length} logical cores`,
            icon: Cpu,
            percent: m.cpu_percent,
          },
          {
            label: "MEMORY",
            value: bytes(m.memory_used),
            sub: `of ${bytes(m.memory_total)} · ${used.toFixed(1)}%`,
            icon: MemoryStick,
            percent: used,
          },
          {
            label: "NETWORK I/O",
            value: `${bytes(rx)}/s`,
            sub: `↑ ${bytes(tx)}/s outbound`,
            icon: ArrowDownUp,
          },
          {
            label: "UPTIME",
            value: duration(m.uptime),
            sub: `${m.process_count.toLocaleString()} active processes`,
            icon: Clock,
          },
        ].map((s) => (
          <div className="panel stat" key={s.label}>
            <div className="stat-label">
              {s.label}
              <s.icon size={17} />
            </div>
            <strong>{s.value}</strong>
            <span className="muted">{s.sub}</span>
            {s.percent !== undefined && (
              <div className="meter">
                <span style={{ width: `${Math.min(100, s.percent)}%` }} />
              </div>
            )}
          </div>
        ))}
      </div>
      <div className="chart-grid">
        <section className="panel chart-panel">
          <div className="panel-heading">
            <div>
              <h3>Resource activity</h3>
              <p>Persisted samples · latest 360 readings</p>
            </div>
            <div className="chart-legend">
              <span>
                <i />
                CPU
              </span>
              <span>
                <i />
                Memory
              </span>
            </div>
          </div>
          {history.isError ? (
            <Failure error={history.error} />
          ) : data.length ? (
            <ResponsiveContainer width="100%" height={250}>
              <AreaChart
                data={data}
                margin={{ left: 0, right: 10, top: 16, bottom: 0 }}
              >
                <defs>
                  <linearGradient id="cpu-fill" x1="0" y1="0" x2="0" y2="1">
                    <stop offset="0%" stopColor="#18b8a0" stopOpacity={0.25} />
                    <stop offset="100%" stopColor="#18b8a0" stopOpacity={0} />
                  </linearGradient>
                </defs>
                <CartesianGrid
                  stroke="var(--line)"
                  strokeDasharray="3 5"
                  vertical={false}
                />
                <XAxis
                  dataKey="time"
                  minTickGap={50}
                  tick={{ fill: "var(--muted)", fontSize: 11 }}
                  axisLine={false}
                  tickLine={false}
                />
                <YAxis
                  domain={[0, 100]}
                  unit="%"
                  width={45}
                  tick={{ fill: "var(--muted)", fontSize: 11 }}
                  axisLine={false}
                  tickLine={false}
                />
                <Tooltip
                  contentStyle={{
                    background: "var(--panel)",
                    border: "1px solid var(--line)",
                    borderRadius: 8,
                  }}
                  formatter={(v) => `${Number(v).toFixed(1)}%`}
                />
                <Area
                  type="monotone"
                  dataKey="cpu"
                  name="CPU"
                  stroke="#18b8a0"
                  fill="url(#cpu-fill)"
                  strokeWidth={2}
                  isAnimationActive={false}
                />
                <Area
                  type="monotone"
                  dataKey="memory"
                  name="Memory"
                  stroke="#7d8ef1"
                  fill="transparent"
                  strokeWidth={2}
                  isAnimationActive={false}
                />
              </AreaChart>
            </ResponsiveContainer>
          ) : (
            <Loading />
          )}
        </section>
        <section className="panel server-info">
          <div className="panel-heading">
            <h3>System details</h3>
            <Cpu size={17} />
          </div>
          <dl>
            <dt>Processor</dt>
            <dd>{m.cpu_model}</dd>
            <dt>Kernel</dt>
            <dd>{m.kernel}</dd>
            <dt>Load average · 1 / 5 / 15 min</dt>
            <dd className="load-values">
              {m.load.map((v, i) => (
                <span key={i}>{v.toFixed(2)}</span>
              ))}
            </dd>
            <dt>Swap</dt>
            <dd>
              {bytes(m.swap_used)} / {bytes(m.swap_total)}
            </dd>
            <dt>Running services</dt>
            <dd>
              {services.data
                ? services.data.filter(
                    (v) => v.name.endsWith(".service") && v.active === "active",
                  ).length
                : "Unavailable"}
            </dd>
          </dl>
        </section>
      </div>
      <div className="chart-grid">
        <section className="panel">
          <div className="panel-heading">
            <h3>
              <HardDrive size={17} />
              Mounted filesystems
            </h3>
            <span className="muted">{m.disks.length} volumes</span>
          </div>
          <div className="disk-list">
            {m.disks.map((d, i) => {
              const p = d.total ? ((d.total - d.available) / d.total) * 100 : 0;
              return (
                <div key={i} className="disk-row">
                  <div>
                    <strong>{d.mount}</strong>
                    <span className="muted">
                      {d.filesystem} · {bytes(d.total)} total
                    </span>
                  </div>
                  <div>
                    <div className="disk-percent">
                      {p.toFixed(1)}%<small>{bytes(d.available)} free</small>
                    </div>
                    <div className="meter">
                      <span style={{ width: `${p}%` }} />
                    </div>
                  </div>
                </div>
              );
            })}
            {!m.disks.length && (
              <p className="muted">No visible filesystems.</p>
            )}
          </div>
        </section>
        <section className="panel">
          <div className="panel-heading">
            <h3>Hardware sensors</h3>
            <ArrowUpRight size={17} />
          </div>
          <div className="sensor-list">
            {m.temperatures.length ? (
              m.temperatures.map((s, i) => (
                <div key={i}>
                  <span>{s.label}</span>
                  <strong>
                    {s.celsius === null
                      ? "Unavailable"
                      : `${s.celsius.toFixed(1)} °C`}
                  </strong>
                </div>
              ))
            ) : (
              <Notice>
                No temperature sensors are visible to this operating system
                identity.
              </Notice>
            )}
          </div>
        </section>
      </div>
      {monitoring && (
        <>
          <section className="panel">
            <div className="panel-heading">
              <h3>Per-core utilization</h3>
            </div>
            <div className="cores">
              {m.cores.map((v, i) => (
                <div key={i}>
                  <span>
                    CPU {i}
                    <b>{v.toFixed(0)}%</b>
                  </span>
                  <div className="meter">
                    <span style={{ width: `${v}%` }} />
                  </div>
                </div>
              ))}
            </div>
          </section>
          <DataTable
            rows={m.networks}
            label="interfaces"
            columns={[
              { key: "name", label: "Interface" },
              { key: "mac", label: "MAC address" },
              {
                key: "received_per_second",
                label: "Inbound",
                value: (r) => r.received_per_second,
                render: (r) => `${bytes(r.received_per_second)}/s`,
              },
              {
                key: "transmitted_per_second",
                label: "Outbound",
                value: (r) => r.transmitted_per_second,
                render: (r) => `${bytes(r.transmitted_per_second)}/s`,
              },
            ]}
          />
        </>
      )}
      <p className="footnote">
        Last collected {new Date(m.timestamp * 1000).toLocaleTimeString()}.
        Threshold guidance uses CPU or memory above 90%; it is not a health or
        vulnerability scan.
      </p>
    </>
  );
}
