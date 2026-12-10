import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter } from "react-router-dom";
import * as apiClient from "../services/api";
import type { Metrics } from "../types/api";
import { Overview } from "./overview";
import { Monitoring } from "./monitoring";

const SAMPLE: Metrics = {
  timestamp: 1_765_000_000,
  hostname: "debian-srv",
  os: "Debian GNU/Linux 12",
  kernel: "6.1.0-28-amd64",
  architecture: "x86_64",
  cpu_model: "AMD EPYC",
  cpu_percent: 24.5,
  cores: [20, 30, 15, 33],
  memory_used: 2 * 1024 ** 3,
  memory_total: 8 * 1024 ** 3,
  swap_used: 0,
  swap_total: 2 * 1024 ** 3,
  uptime: 90_000,
  load: [0.42, 0.35, 0.28],
  process_count: 142,
  disks: [
    {
      name: "/dev/vda1",
      mount: "/",
      filesystem: "ext4",
      total: 40 * 1024 ** 3,
      available: 25 * 1024 ** 3,
    },
  ],
  networks: [
    {
      name: "eth0",
      mac: "52:54:00:12:34:56",
      received_per_second: 12_000,
      transmitted_per_second: 4_000,
      received_total: 100 * 1024 ** 2,
      transmitted_total: 50 * 1024 ** 2,
    },
  ],
  temperatures: [{ label: "CPU package", celsius: 46.5 }],
};

afterEach(() => vi.restoreAllMocks());

describe("overview vs monitoring", () => {
  it("renders operational health summary on Overview without telemetry charts", async () => {
    vi.spyOn(apiClient, "api").mockImplementation(async (path: string) => {
      if (path === "/services")
        return [
          {
            name: "ssh.service",
            description: "OpenSSH",
            load: "loaded",
            active: "active",
            sub: "running",
          },
          {
            name: "backup.service",
            description: "Backup",
            load: "loaded",
            active: "failed",
            sub: "failed",
          },
        ] as never;
      if (path === "/packages/updates")
        return {
          updates: [],
          total: 3,
          security_count: 1,
          source: "apt",
          lists_updated: null,
          reboot_required: true,
          reboot_packages: ["linux-image"],
          interrupted: false,
          error: null,
          management: true,
        } as never;
      if (path === "/firewall")
        return {
          installed: true,
          backend: "ufw",
          active: true,
          defaults: { incoming: "deny", outgoing: "allow", routed: "disabled" },
          rules: [{ number: 1 }],
          management: true,
          pending_rollback: null,
        } as never;
      if (path === "/ssh")
        return {
          installed: true,
          service_active: true,
          socket_activated: false,
          effective: { ports: [22], permit_root_login: "no" },
          management: true,
          pending_rollback: null,
        } as never;
      return {} as never;
    });

    render(
      <MemoryRouter>
        <QueryClientProvider client={new QueryClient()}>
          <Overview metrics={SAMPLE} />
        </QueryClientProvider>
      </MemoryRouter>,
    );

    expect(await screen.findByText(/backup\.service/)).toBeInTheDocument();
    expect(screen.getByText(/Restart required/)).toBeInTheDocument();
    expect(screen.getByText("3 pending")).toBeInTheDocument();
    expect(screen.getByText("Server health")).toBeInTheDocument();
    expect(screen.queryByText("CPU & memory history")).toBeNull();
    expect(screen.queryByText("CPU cores")).toBeNull();
  });

  it("renders historical charts, cores, sensors and interface totals on Monitoring", async () => {
    vi.spyOn(apiClient, "api").mockImplementation(async (path: string) => {
      if (path === "/metrics/history")
        return [
          { ...SAMPLE, timestamp: SAMPLE.timestamp - 30, cpu_percent: 18 },
          SAMPLE,
        ] as never;
      return {} as never;
    });

    render(
      <MemoryRouter>
        <QueryClientProvider client={new QueryClient()}>
          <Monitoring metrics={SAMPLE} />
        </QueryClientProvider>
      </MemoryRouter>,
    );

    expect(await screen.findByText("CPU & memory history")).toBeInTheDocument();
    expect(screen.getByText("Network throughput history")).toBeInTheDocument();
    expect(screen.getByText("Load average history")).toBeInTheDocument();
    expect(screen.getByText("CPU 0")).toBeInTheDocument();
    expect(screen.getByText("46.5 °C")).toBeInTheDocument();
    expect(screen.getByText("100.0 MiB")).toBeInTheDocument();
    expect(screen.queryByText("Server health")).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "Last 60 samples" }));
    expect(screen.getByText(/2 samples/)).toBeInTheDocument();
  });
});
