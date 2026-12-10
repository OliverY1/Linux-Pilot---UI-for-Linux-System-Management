import { useQuery } from "@tanstack/react-query";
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
  Notice,
  DataTable,
} from "../components/common";
/** CPU or memory use above this share is shown as a warning. */
const HIGH = 90;
function Meter({ percent }: { percent: number }) {
  return (
    <div className={`meter ${percent > HIGH ? "high" : ""}`}>
      <span style={{ width: `${Math.min(100, percent)}%` }} />
    </div>
  );
}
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
  const high = [
    m.cpu_percent > HIGH && `CPU use is ${m.cpu_percent.toFixed(0)}%`,
    used > HIGH && `memory use is ${used.toFixed(0)}%`,
  ].filter(Boolean);
  return (
    <>
      {high.length > 0 && (
        <Notice kind="warning">
          {high.join(" and ").replace(/^./, (c) => c.toUpperCase())}.
        </Notice>
      )}
      <dl className="panel summary" aria-label="Current usage">
        <div>
          <dt>CPU</dt>
          <dd>
            <strong>{m.cpu_percent.toFixed(1)}%</strong>
            <small>{m.cores.length} cores</small>
            <Meter percent={m.cpu_percent} />
          </dd>
        </div>
        <div>
          <dt>Memory</dt>
          <dd>
            <strong>{bytes(m.memory_used)}</strong>
            <small>
              of {bytes(m.memory_total)}, {used.toFixed(0)}%
            </small>
            <Meter percent={used} />
          </dd>
        </div>
        <div>
          <dt>Network</dt>
          <dd>
            <strong>{bytes(rx)}/s</strong>
            <small>in, {bytes(tx)}/s out</small>
          </dd>
        </div>
        <div>
          <dt>Uptime</dt>
          <dd>
            <strong>{duration(m.uptime)}</strong>
            <small>{m.process_count.toLocaleString()} processes</small>
          </dd>
        </div>
      </dl>
      <div className="chart-grid">
        <section className="panel chart-panel">
          <div className="panel-heading">
            <div>
              <h3>Resource activity</h3>
              <p>CPU and memory, last 360 samples</p>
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
                    borderRadius: 6,
                  }}
                  formatter={(v) => `${Number(v).toFixed(1)}%`}
                />
                <Area
                  type="monotone"
                  dataKey="cpu"
                  name="CPU"
                  stroke="var(--accent)"
                  fill="transparent"
                  strokeWidth={1.5}
                  isAnimationActive={false}
                />
                <Area
                  type="monotone"
                  dataKey="memory"
                  name="Memory"
                  stroke="#8f9bb3"
                  fill="transparent"
                  strokeWidth={1.5}
                  isAnimationActive={false}
                />
              </AreaChart>
            </ResponsiveContainer>
          ) : (
            <Loading />
          )}
        </section>
        <section className="panel">
          <div className="panel-heading">
            <h3>System</h3>
          </div>
          <dl className="facts">
            <dt>Host name</dt>
            <dd>{m.hostname}</dd>
            <dt>Operating system</dt>
            <dd>{m.os}</dd>
            <dt>Kernel</dt>
            <dd>
              {m.kernel} ({m.architecture})
            </dd>
            <dt>Processor</dt>
            <dd>{m.cpu_model}</dd>
            <dt>Load, 1/5/15 min</dt>
            <dd>{m.load.map((v) => v.toFixed(2)).join(", ")}</dd>
            <dt>Swap</dt>
            <dd>
              {bytes(m.swap_used)} of {bytes(m.swap_total)}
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
            <h3>Filesystems</h3>
            <span className="muted">{m.disks.length} mounted</span>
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
                    <Meter percent={p} />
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
            <h3>Temperatures</h3>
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
              <p className="muted sensor-empty">
                No temperature sensors are visible to LinuxPilot.
              </p>
            )}
          </div>
        </section>
      </div>
      {monitoring && (
        <>
          <section className="panel">
            <div className="panel-heading">
              <h3>CPU cores</h3>
            </div>
            <div className="cores">
              {m.cores.map((v, i) => (
                <div key={i}>
                  <span>
                    CPU {i}
                    <b>{v.toFixed(0)}%</b>
                  </span>
                  <Meter percent={v} />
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
        Updated {new Date(m.timestamp * 1000).toLocaleTimeString()}. A warning
        appears when CPU or memory use is above {HIGH}%.
      </p>
    </>
  );
}
