import { useMemo, useState, type ReactNode } from "react";
import {
  AlertCircle,
  Check,
  Search,
  ChevronLeft,
  ChevronRight,
  LoaderCircle,
  ShieldOff,
  ArrowUpDown,
} from "lucide-react";
import { ApiError } from "../services/api";
import { Button } from "./ui/button";
export function Notice({
  children,
  kind = "info",
}: {
  children: ReactNode;
  kind?: "info" | "error" | "success";
}) {
  return (
    <div
      className={`notice ${kind}`}
      role={kind === "error" ? "alert" : "status"}
    >
      {kind === "error" ? (
        <AlertCircle size={18} />
      ) : kind === "success" ? (
        <Check size={18} />
      ) : (
        <ShieldOff size={18} />
      )}
      <div>{children}</div>
    </div>
  );
}
export function Loading() {
  return (
    <div className="state">
      <LoaderCircle className="spin" size={24} />
      <p>Reading server data…</p>
    </div>
  );
}
export function Failure({
  error,
  retry,
}: {
  error: Error;
  retry?: () => void;
}) {
  return (
    <Notice kind="error">
      <strong>
        {error instanceof ApiError &&
        error.code === "administrative_access_required"
          ? "Administrative access required"
          : error instanceof ApiError && error.status === 403
            ? "Permission denied"
            : error instanceof ApiError && error.code === "unsupported"
              ? "Unavailable on this server"
              : "Could not load this view"}
      </strong>
      <p>{error.message}</p>
      {retry && (
        <Button variant="outline" size="sm" onClick={retry}>
          Try again
        </Button>
      )}
    </Notice>
  );
}
export function Empty({
  children = "No matching records.",
}: {
  children?: ReactNode;
}) {
  return (
    <div className="state">
      <Search size={24} />
      <p>{children}</p>
    </div>
  );
}
export function bytes(n: number) {
  if (!Number.isFinite(n)) return "—";
  const i = Math.min(Math.floor(Math.log(Math.max(n, 1)) / Math.log(1024)), 4);
  return `${(n / 1024 ** i).toFixed(i ? 1 : 0)} ${["B", "KiB", "MiB", "GiB", "TiB"][i]}`;
}
export function duration(n: number) {
  const d = Math.floor(n / 86400),
    h = Math.floor((n % 86400) / 3600),
    m = Math.floor((n % 3600) / 60);
  return d ? `${d}d ${h}h` : `${h}h ${m}m`;
}
export function Badge({
  children,
  tone = "neutral",
}: {
  children: ReactNode;
  tone?: "good" | "warn" | "neutral";
}) {
  return <span className={`badge ${tone}`}>{children}</span>;
}
export interface Column<T> {
  key: string;
  label: string;
  value?: (row: T) => string | number;
  render?: (row: T) => ReactNode;
}
export function DataTable<T extends object>({
  rows,
  columns,
  label = "records",
}: {
  rows: T[];
  columns: Column<T>[];
  label?: string;
}) {
  const [search, setSearch] = useState(""),
    [sort, setSort] = useState(""),
    [desc, setDesc] = useState(false),
    [page, setPage] = useState(0);
  const filtered = useMemo(() => {
    const data = rows.filter((r) =>
      JSON.stringify(r).toLowerCase().includes(search.toLowerCase()),
    );
    const col = columns.find((c) => c.key === sort);
    if (col)
      data.sort((a, b) => {
        const x =
          col.value?.(a) ??
          String((a as Record<string, unknown>)[col.key] ?? "");
        const y =
          col.value?.(b) ??
          String((b as Record<string, unknown>)[col.key] ?? "");
        return (
          (typeof x === "number" && typeof y === "number"
            ? x - y
            : String(x).localeCompare(String(y))) * (desc ? -1 : 1)
        );
      });
    return data;
  }, [rows, columns, search, sort, desc]);
  const pages = Math.max(1, Math.ceil(filtered.length / 25)),
    current = Math.min(page, pages - 1);
  return (
    <div className="panel table-panel">
      <div className="table-tools">
        <label className="search">
          <Search size={16} />
          <input
            aria-label={`Search ${label}`}
            placeholder={`Search ${label}…`}
            value={search}
            onChange={(e) => {
              setSearch(e.target.value);
              setPage(0);
            }}
          />
        </label>
        <span className="muted">
          {filtered.length.toLocaleString()} {label}
        </span>
      </div>
      <div className="table-scroll">
        <table>
          <thead>
            <tr>
              {columns.map((c) => (
                <th key={c.key}>
                  {c.key === "actions" ? (
                    c.label
                  ) : (
                    <button
                      onClick={() => {
                        setDesc(sort === c.key ? !desc : false);
                        setSort(c.key);
                      }}
                    >
                      {c.label}
                      <ArrowUpDown size={12} />
                    </button>
                  )}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {filtered.slice(current * 25, current * 25 + 25).map((r, i) => (
              <tr key={i}>
                {columns.map((c) => (
                  <td key={c.key}>
                    {c.render
                      ? c.render(r)
                      : String(
                          c.value?.(r) ??
                            (r as Record<string, unknown>)[c.key] ??
                            "—",
                        )}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {!filtered.length && <Empty />}
      <div className="pagination">
        <span>
          Page {current + 1} of {pages}
        </span>
        <div>
          <Button
            aria-label="Previous page"
            size="sm"
            variant="ghost"
            disabled={current === 0}
            onClick={() => setPage(current - 1)}
          >
            <ChevronLeft size={16} />
          </Button>
          <Button
            aria-label="Next page"
            size="sm"
            variant="ghost"
            disabled={current >= pages - 1}
            onClick={() => setPage(current + 1)}
          >
            <ChevronRight size={16} />
          </Button>
        </div>
      </div>
    </div>
  );
}
