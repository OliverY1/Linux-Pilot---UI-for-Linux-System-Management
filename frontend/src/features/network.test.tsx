import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { SessionContext } from "../app/context";
import * as apiClient from "../services/api";
import type { Auth, NetworkStatus } from "../types/api";
import { Network } from "./network";

const SAMPLE_NETWORK: NetworkStatus = {
  installed: true,
  management: true,
  helper_available: true,
  persistence_backend: "netplan",
  runtime_only_note:
    "Changes apply immediately to the live kernel network stack via iproute2 with automatic dead-man's-switch rollback.",
  default_rollback_seconds: 60,
  min_rollback_seconds: 30,
  max_rollback_seconds: 300,
  pending_rollback: null,
  interfaces: [
    {
      ifname: "lo",
      operstate: "UNKNOWN",
      admin_up: true,
      mtu: 65536,
      address: "00:00:00:00:00:00",
      protected: true,
      addr_info: [
        {
          family: "inet",
          local: "127.0.0.1",
          prefixlen: 8,
          scope: "host",
          cidr: "127.0.0.1/8",
          removable: false,
        },
      ],
    },
    {
      ifname: "eth0",
      operstate: "UP",
      admin_up: true,
      mtu: 1500,
      address: "52:54:00:12:34:56",
      protected: false,
      addr_info: [
        {
          family: "inet",
          local: "192.168.1.50",
          prefixlen: 24,
          scope: "global",
          cidr: "192.168.1.50/24",
          removable: true,
        },
      ],
    },
  ],
  routes: [
    {
      family: "inet",
      dst: "default",
      gateway: "192.168.1.1",
      dev: "eth0",
      protocol: "static",
      metric: 100,
      removable: true,
    },
    {
      family: "inet",
      dst: "192.168.1.0/24",
      gateway: null,
      dev: "eth0",
      protocol: "kernel",
      metric: null,
      removable: false,
    },
  ],
  dns: {
    nameservers: ["1.1.1.1"],
    search: ["lan.local"],
    raw: "nameserver 1.1.1.1\nsearch lan.local\n",
  },
  listeners: "tcp LISTEN 0 128 127.0.0.1:8080 0.0.0.0:*",
};

function setup({
  permissions = ["network.read", "network.manage"],
  status = SAMPLE_NETWORK,
}: {
  permissions?: string[];
  status?: NetworkStatus;
} = {}) {
  vi.spyOn(apiClient, "api").mockResolvedValue(status as never);
  const mutate = vi.spyOn(apiClient, "mutate").mockResolvedValue({} as never);
  const auth: Auth = {
    username: "alice",
    uid: 1000,
    can_administer: true,
    administrator: permissions.includes("network.manage"),
    permissions,
    csrf: "csrf",
  };
  render(
    <QueryClientProvider client={new QueryClient()}>
      <SessionContext.Provider value={{ auth, refresh: () => {} }}>
        <Network />
      </SessionContext.Provider>
    </QueryClientProvider>,
  );
  return { mutate };
}

afterEach(() => vi.restoreAllMocks());

describe("network", () => {
  it("renders interfaces, protects loopback, and is read-only without network.manage", async () => {
    setup({ permissions: ["network.read"] });
    expect(await screen.findByText("Loopback protected")).toBeInTheDocument();
    expect(screen.getAllByText("eth0").length).toBeGreaterThanOrEqual(1);
    expect(screen.getByText(/Persistence: netplan/)).toBeInTheDocument();
    expect(
      screen.getByText(/Turn on administrative access/),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Bring eth0 down" }),
    ).toBeDisabled();
  });

  it("submits an Add IP operation with rollback confirmation", async () => {
    const { mutate } = setup();
    fireEvent.click(
      await screen.findByRole("button", { name: "Add IP address to eth0" }),
    );
    fireEvent.change(screen.getByLabelText("IP address / prefix (CIDR)"), {
      target: { value: "10.0.0.25/24" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Review change" }));
    fireEvent.click(
      await screen.findByRole("button", { name: "Apply with rollback" }),
    );
    await waitFor(() =>
      expect(mutate).toHaveBeenCalledWith("/operations", {
        operation: {
          operation: "network",
          change: {
            action: "add_address",
            interface: "eth0",
            cidr: "10.0.0.25/24",
          },
          rollback_seconds: 60,
        },
        confirmed: true,
      }),
    );
  });

  it("submits an Add static route operation with rollback confirmation", async () => {
    const { mutate } = setup();
    fireEvent.click(await screen.findByRole("button", { name: /Add route/ }));
    fireEvent.change(screen.getByLabelText("Destination"), {
      target: { value: "10.50.0.0/16" },
    });
    fireEvent.change(screen.getByLabelText("Gateway IP (optional)"), {
      target: { value: "192.168.1.254" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Review change" }));
    fireEvent.click(
      await screen.findByRole("button", { name: "Apply with rollback" }),
    );
    await waitFor(() =>
      expect(mutate).toHaveBeenCalledWith("/operations", {
        operation: {
          operation: "network",
          change: {
            action: "add_route",
            destination: "10.50.0.0/16",
            gateway: "192.168.1.254",
            interface: "eth0",
          },
          rollback_seconds: 60,
        },
        confirmed: true,
      }),
    );
  });

  it("confirms a pending network rollback from the banner", async () => {
    const now = Math.floor(Date.now() / 1000);
    const { mutate } = setup({
      status: {
        ...SAMPLE_NETWORK,
        pending_rollback: {
          id: "0123456789abcdef",
          domain: "network",
          summary: "Set MTU of eth0 to 1420",
          created_at: now,
          deadline: now + 50,
          timeout_seconds: 60,
        },
      },
    });
    expect(
      await screen.findByText(/Confirm changes within/),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Confirm changes" }));
    await waitFor(() =>
      expect(mutate).toHaveBeenCalledWith("/operations", {
        operation: {
          operation: "confirm_rollback",
          domain: "network",
          id: "0123456789abcdef",
        },
        confirmed: true,
      }),
    );
  });
});
