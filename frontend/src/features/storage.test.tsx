import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { SessionContext } from "../app/context";
import * as apiClient from "../services/api";
import type { Auth, StorageStatus } from "../types/api";
import { Storage } from "./storage";

const SAMPLE: StorageStatus = {
  devices: {
    blockdevices: [
      {
        name: "nvme0n1",
        kname: "nvme0n1",
        type: "disk",
        size: 1_000_000_000_000,
        model: "Samsung SSD 980 PRO",
        tran: "nvme",
        ro: false,
        children: [
          {
            name: "nvme0n1p2",
            type: "part",
            size: 999_000_000_000,
            fstype: "ext4",
            mountpoints: ["/"],
            ro: false,
          },
        ],
      },
    ],
  },
  fstab: [
    {
      source: "UUID=1111",
      target: "/",
      fstype: "ext4",
      options: "errors=remount-ro",
      dump: 0,
      pass: 1,
      protected: true,
    },
    {
      source: "UUID=2222",
      target: "/mnt/data",
      fstype: "ext4",
      options: "defaults,noatime",
      dump: 0,
      pass: 2,
      protected: false,
    },
  ],
  mounts: [
    {
      source: "/dev/nvme0n1p2",
      target: "/",
      fstype: "ext4",
      options: "rw,relatime",
      read_only: false,
      protected: true,
    },
    {
      source: "/dev/sdb1",
      target: "/mnt/backup",
      fstype: "ext4",
      options: "rw,noatime",
      read_only: false,
      protected: false,
    },
  ],
  swaps: [
    {
      filename: "/swapfile",
      kind: "file",
      size_bytes: 2 * 1024 * 1024 * 1024,
      used_bytes: 0,
      priority: -2,
    },
  ],
  swap: "",
  raid: "Personalities : \nunused devices: <none>",
  smart_available: true,
  smart: [
    {
      device: "/dev/nvme0n1",
      model: "Samsung SSD 980 PRO",
      passed: true,
      temperature_c: 37,
      power_on_hours: 1200,
      wear_percent: 3,
    },
  ],
  management: true,
  helper_available: true,
};

function setup({
  permissions = ["storage.read", "storage.manage"],
  data = SAMPLE,
}: {
  permissions?: string[];
  data?: StorageStatus;
} = {}) {
  vi.spyOn(apiClient, "api").mockResolvedValue(data as never);
  const mutate = vi
    .spyOn(apiClient, "mutate")
    .mockResolvedValue({ ok: true } as never);
  const auth: Auth = {
    username: "alice",
    uid: 1000,
    can_administer: true,
    administrator: permissions.includes("storage.manage"),
    permissions,
    csrf: "csrf",
  };
  render(
    <QueryClientProvider client={new QueryClient()}>
      <SessionContext.Provider value={{ auth, refresh: () => {} }}>
        <Storage />
      </SessionContext.Provider>
    </QueryClientProvider>,
  );
  return { mutate };
}

afterEach(() => vi.restoreAllMocks());

describe("storage", () => {
  it("shows SMART health and block devices in read-only mode without administrative access", async () => {
    setup({ permissions: ["storage.read"] });
    expect(await screen.findByText("/dev/nvme0n1")).toBeInTheDocument();
    expect(screen.getByText("PASSED")).toBeInTheDocument();
    expect(screen.getByText("37 °C")).toBeInTheDocument();
    expect(
      screen.getByText(/Turn on administrative access/),
    ).toBeInTheDocument();

    fireEvent.click(screen.getByRole("tab", { name: /Mounts & fstab/ }));
    expect(screen.queryByRole("button", { name: "Unmount" })).toBeNull();
  });

  it("protects core OS mounts and confirms non-protected unmount and fstab mount", async () => {
    const { mutate } = setup();
    await screen.findByText("/dev/nvme0n1");

    fireEvent.click(screen.getByRole("tab", { name: /Mounts & fstab/ }));
    // Only /mnt/backup (non-protected) has an Unmount button, not '/'.
    const unmountButtons = screen.getAllByRole("button", { name: "Unmount" });
    expect(unmountButtons).toHaveLength(1);
    fireEvent.click(unmountButtons[0]);

    const dialog = screen.getByRole("dialog");
    expect(dialog).toHaveTextContent("Unmount /mnt/backup");
    fireEvent.click(screen.getAllByRole("button", { name: "Unmount" }).at(-1)!);

    await waitFor(() =>
      expect(mutate).toHaveBeenCalledWith("/operations", {
        operation: {
          operation: "storage_mount",
          target: "/mnt/backup",
          action: "unmount",
        },
        confirmed: true,
      }),
    );

    // Unmounted /mnt/data entry from /etc/fstab offers Mount.
    fireEvent.click(screen.getByRole("button", { name: "Mount" }));
    fireEvent.click(screen.getAllByRole("button", { name: "Mount" }).at(-1)!);
    await waitFor(() =>
      expect(mutate).toHaveBeenCalledWith("/operations", {
        operation: {
          operation: "storage_mount",
          target: "/mnt/data",
          action: "mount",
        },
        confirmed: true,
      }),
    );
  });
});
