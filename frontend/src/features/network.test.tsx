import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { SessionContext } from "../app/context";
import * as apiClient from "../services/api";
import type {
  Auth,
  NetworkProfilePreview,
  NetworkProfilesResponse,
  NetworkStatus,
} from "../types/api";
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

const SAMPLE_PROFILES: NetworkProfilesResponse = {
  backend: "netplan",
  writable_persistence: true,
  unsupported_reason: null,
  managed_dir: "/etc/netplan",
  management: true,
  helper_available: true,
  pending_rollback: null,
  profiles: [
    {
      interface: "eth0",
      backend: "netplan",
      file_path: "/etc/netplan/99-linuxpilot-eth0.yaml",
      content:
        "network:\n  version: 2\n  ethernets:\n    eth0:\n      dhcp4: false\n      addresses:\n        - 192.168.1.50/24\n",
      spec: {
        interface: "eth0",
        dhcp4: false,
        dhcp6: false,
        addresses: ["192.168.1.50/24"],
        gateway4: "192.168.1.1",
        gateway6: null,
        nameservers: ["1.1.1.1"],
        search_domains: ["lan.local"],
        mtu: 1500,
      },
    },
  ],
};

const SAMPLE_PREVIEW: NetworkProfilePreview = {
  backend: "netplan",
  file_path: "/etc/netplan/99-linuxpilot-eth0.yaml",
  rendered:
    "network:\n  version: 2\n  ethernets:\n    eth0:\n      dhcp4: false\n      addresses:\n        - 192.168.1.60/24\n",
  previous:
    "network:\n  version: 2\n  ethernets:\n    eth0:\n      dhcp4: false\n      addresses:\n        - 192.168.1.50/24\n",
  changed: true,
  warnings: ["Sample preview warning"],
  helper_available: true,
};

function setup({
  permissions = ["network.read", "network.manage"],
  status = SAMPLE_NETWORK,
  profiles = SAMPLE_PROFILES,
  preview = SAMPLE_PREVIEW,
}: {
  permissions?: string[];
  status?: NetworkStatus;
  profiles?: NetworkProfilesResponse;
  preview?: NetworkProfilePreview;
} = {}) {
  vi.spyOn(apiClient, "api").mockImplementation((path) => {
    if (path === "/network/profiles") {
      return Promise.resolve(profiles) as never;
    }
    return Promise.resolve(status) as never;
  });
  const mutate = vi.spyOn(apiClient, "mutate").mockImplementation((path) => {
    if (path === "/network/profiles/preview") {
      return Promise.resolve(preview) as never;
    }
    return Promise.resolve({}) as never;
  });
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
    expect(
      await screen.findByText("/etc/netplan/99-linuxpilot-eth0.yaml"),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", {
        name: "Edit persistent profile for eth0",
      }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /Author persistent profile/ }),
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

  it("renders persistent profiles card and unsupported read-only backend state", async () => {
    setup({
      profiles: {
        backend: "unknown",
        writable_persistence: false,
        unsupported_reason:
          "No supported persistent network backend (netplan, systemd-networkd, ifupdown, or NetworkManager) was detected on this host.",
        managed_dir: null,
        profiles: [],
        management: true,
        helper_available: true,
        pending_rollback: null,
      },
    });
    expect(await screen.findByText("Persistent profiles")).toBeInTheDocument();
    expect(screen.getByText("Read-only")).toBeInTheDocument();
    expect(
      screen.getByText(/No supported persistent network backend/),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /Author persistent profile/ }),
    ).toBeDisabled();
  });

  it("supports writable persistent profiles on NetworkManager hosts", async () => {
    setup({
      profiles: {
        backend: "network_manager",
        writable_persistence: true,
        unsupported_reason: null,
        managed_dir: "/etc/NetworkManager/system-connections",
        profiles: [
          {
            interface: "eth0",
            backend: "network_manager",
            file_path:
              "/etc/NetworkManager/system-connections/99-linuxpilot-eth0.nmconnection",
            content:
              "[connection]\nid=99-linuxpilot-eth0\ntype=ethernet\ninterface-name=eth0\n",
            spec: {
              interface: "eth0",
              dhcp4: true,
              dhcp6: false,
              addresses: [],
              gateway4: null,
              gateway6: null,
              nameservers: [],
              search_domains: [],
              mtu: null,
            },
          },
        ],
        management: true,
        helper_available: true,
        pending_rollback: null,
      },
    });
    expect(
      await screen.findByText(/Backend: NetworkManager/),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "/etc/NetworkManager/system-connections/99-linuxpilot-eth0.nmconnection",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /Author persistent profile/ }),
    ).not.toBeDisabled();
  });

  it("previews and applies a persistent network profile with rollback", async () => {
    const { mutate } = setup();
    fireEvent.click(
      await screen.findByRole("button", { name: /Author persistent profile/ }),
    );
    const ifaceSelect = screen.getByLabelText("Interface") as HTMLSelectElement;
    expect(Array.from(ifaceSelect.options).map((o) => o.value)).not.toContain(
      "lo",
    );

    fireEvent.change(
      screen.getByLabelText(
        "Static CIDR addresses (comma or newline separated)",
      ),
      { target: { value: "192.168.1.60/24" } },
    );
    fireEvent.change(screen.getByLabelText("IPv4 gateway (optional)"), {
      target: { value: "192.168.1.1" },
    });
    fireEvent.change(
      screen.getByLabelText("DNS nameservers (comma or space separated)"),
      { target: { value: "1.1.1.1, 9.9.9.9" } },
    );
    fireEvent.change(
      screen.getByLabelText("Search domains (comma or space separated)"),
      { target: { value: "lan.local" } },
    );
    fireEvent.change(screen.getByLabelText("MTU (optional, 576–9000 bytes)"), {
      target: { value: "1500" },
    });

    fireEvent.click(
      screen.getByRole("button", { name: /Preview config & diff/ }),
    );
    await waitFor(() =>
      expect(mutate).toHaveBeenCalledWith("/network/profiles/preview", {
        profile: {
          interface: "eth0",
          dhcp4: false,
          dhcp6: false,
          addresses: ["192.168.1.60/24"],
          gateway4: "192.168.1.1",
          gateway6: null,
          nameservers: ["1.1.1.1", "9.9.9.9"],
          search_domains: ["lan.local"],
          mtu: 1500,
        },
        delete: false,
      }),
    );

    expect(
      await screen.findByText("Sample preview warning"),
    ).toBeInTheDocument();
    expect(screen.getByText("Rendered config")).toBeInTheDocument();
    expect(screen.getByText("Previous config")).toBeInTheDocument();

    fireEvent.click(
      screen.getByRole("button", { name: "Apply with rollback" }),
    );
    await waitFor(() =>
      expect(mutate).toHaveBeenCalledWith("/operations", {
        operation: {
          operation: "network_profile",
          profile: {
            interface: "eth0",
            dhcp4: false,
            dhcp6: false,
            addresses: ["192.168.1.60/24"],
            gateway4: "192.168.1.1",
            gateway6: null,
            nameservers: ["1.1.1.1", "9.9.9.9"],
            search_domains: ["lan.local"],
            mtu: 1500,
          },
          delete: false,
          rollback_seconds: 60,
        },
        confirmed: true,
      }),
    );
  });

  it("deletes a managed persistent profile with rollback confirmation", async () => {
    const { mutate } = setup();
    fireEvent.click(
      await screen.findByRole("button", {
        name: "Delete persistent profile for eth0",
      }),
    );
    fireEvent.click(
      await screen.findByRole("button", { name: "Delete with rollback" }),
    );
    await waitFor(() =>
      expect(mutate).toHaveBeenCalledWith("/operations", {
        operation: {
          operation: "network_profile",
          profile: {
            interface: "eth0",
            dhcp4: false,
            dhcp6: false,
            addresses: [],
            gateway4: null,
            gateway6: null,
            nameservers: [],
            search_domains: [],
            mtu: null,
          },
          delete: true,
          rollback_seconds: 60,
        },
        confirmed: true,
      }),
    );
  });

  it("confirms and reverts a pending network_profile rollback from the banner", async () => {
    const now = Math.floor(Date.now() / 1000);
    const { mutate } = setup({
      profiles: {
        ...SAMPLE_PROFILES,
        pending_rollback: {
          id: "fedcba9876543210",
          domain: "network_profile",
          summary: "Update persistent netplan profile for eth0",
          created_at: now,
          deadline: now + 50,
          timeout_seconds: 60,
        },
      },
    });
    expect(
      await screen.findByText(/Update persistent netplan profile for eth0/),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Confirm changes" }));
    await waitFor(() =>
      expect(mutate).toHaveBeenCalledWith("/operations", {
        operation: {
          operation: "confirm_rollback",
          domain: "network_profile",
          id: "fedcba9876543210",
        },
        confirmed: true,
      }),
    );

    fireEvent.click(screen.getByRole("button", { name: "Revert now" }));
    await waitFor(() =>
      expect(mutate).toHaveBeenCalledWith("/operations", {
        operation: {
          operation: "revert_rollback",
          domain: "network_profile",
          id: "fedcba9876543210",
        },
        confirmed: true,
      }),
    );
  });

  it("pre-fills the author modal when editing an existing managed profile", async () => {
    setup();
    fireEvent.click(
      await screen.findByRole("button", {
        name: "Edit persistent profile for eth0",
      }),
    );
    expect(
      (
        screen.getByLabelText(
          "Static CIDR addresses (comma or newline separated)",
        ) as HTMLTextAreaElement
      ).value,
    ).toBe("192.168.1.50/24");
    expect(
      (screen.getByLabelText("IPv4 gateway (optional)") as HTMLInputElement)
        .value,
    ).toBe("192.168.1.1");
    expect(
      (
        screen.getByLabelText(
          "MTU (optional, 576–9000 bytes)",
        ) as HTMLInputElement
      ).value,
    ).toBe("1500");
  });
});
