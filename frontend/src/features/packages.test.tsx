import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { SessionContext } from "../app/context";
import * as apiClient from "../services/api";
import type {
  Auth,
  OperationJob,
  PackagePreview,
  PackageUpdates,
} from "../types/api";
import { Packages, parseNames } from "./packages";

const UPDATES: PackageUpdates = {
  updates: [
    {
      name: "openssl",
      current: "3.0.1",
      candidate: "3.0.2",
      origin: "Debian-Security",
      security: true,
    },
  ],
  total: 1,
  security_count: 1,
  source: "apt-get simulation",
  lists_updated: 1_765_000_000,
  reboot_required: false,
  reboot_packages: [],
  interrupted: false,
  error: null,
  management: true,
};
const PREVIEW: PackagePreview = {
  action: "install",
  packages: ["cowsay"],
  install_or_upgrade: [
    {
      name: "cowsay",
      current: "",
      candidate: "3.03",
      origin: "Debian",
      security: false,
    },
  ],
  remove: [{ name: "fortune-mod", current: "1.99" }],
  security_count: 0,
  summary: "0 upgraded, 1 newly installed, 1 to remove and 0 not upgraded.",
  protected: [],
  output: "Inst cowsay (3.03 Debian)\nRemv fortune-mod [1.99]",
};

function setup({
  permissions = ["packages.read", "packages.manage"],
  updates = UPDATES,
  preview = PREVIEW,
}: {
  permissions?: string[];
  updates?: PackageUpdates;
  preview?: PackagePreview;
} = {}) {
  let polls = 0;
  vi.spyOn(apiClient, "api").mockImplementation(async (path: string) => {
    if (path === "/packages/updates") return updates as never;
    if (path.startsWith("/packages?"))
      return {
        packages: [{ name: "bash", version: "5.2", status: "installed" }],
        total: 1,
        limit: 500,
      } as never;
    if (path.startsWith("/jobs/")) {
      polls += 1;
      return {
        id: "job-1",
        status: polls > 1 ? "succeeded" : "running",
        message: polls > 1 ? "The package transaction completed" : "Running",
        output: "Setting up cowsay (3.03) ...",
      } as Partial<OperationJob> as never;
    }
    return {} as never;
  });
  const mutate = vi
    .spyOn(apiClient, "mutate")
    .mockImplementation(async (path: string) => {
      if (path === "/packages/preview") return preview as never;
      if (path === "/operations/async") return { job_id: "job-1" } as never;
      return {} as never;
    });
  const auth: Auth = {
    username: "alice",
    uid: 1000,
    can_administer: true,
    administrator: permissions.includes("packages.manage"),
    permissions,
    csrf: "csrf",
  };
  render(
    <QueryClientProvider client={new QueryClient()}>
      <SessionContext.Provider value={{ auth, refresh: () => {} }}>
        <Packages />
      </SessionContext.Provider>
    </QueryClientProvider>,
  );
  return { mutate };
}

afterEach(() => vi.restoreAllMocks());

describe("packages", () => {
  it("splits typed package names", () => {
    expect(parseNames(" htop, curl  htop\nvim ")).toEqual([
      "htop",
      "curl",
      "vim",
    ]);
  });

  it("is read only without administrative access", async () => {
    setup({ permissions: ["packages.read"] });
    expect(
      await screen.findByText(/Turn on administrative access/),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Upgrade all/ })).toBeDisabled();
    expect(screen.queryByLabelText("Packages to install")).toBeNull();
  });

  it("previews, confirms only the shown removals and follows the job", async () => {
    const { mutate } = setup();
    fireEvent.change(await screen.findByLabelText("Packages to install"), {
      target: { value: "cowsay" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Preview install" }));
    expect(await screen.findByText("fortune-mod")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Install" }));
    await waitFor(() =>
      expect(mutate).toHaveBeenCalledWith("/operations/async", {
        operation: {
          operation: "packages",
          action: "install",
          packages: ["cowsay"],
          allow_removals: ["fortune-mod"],
        },
        confirmed: true,
      }),
    );
    await waitFor(() =>
      expect(screen.getByLabelText("Output")).toHaveTextContent(
        "Setting up cowsay",
      ),
    );
    expect(
      await screen.findByText("The package transaction completed", undefined, {
        timeout: 4000,
      }),
    ).toBeInTheDocument();
  });

  it("refuses to remove protected packages", async () => {
    setup({
      preview: {
        ...PREVIEW,
        remove: [{ name: "sudo", current: "1.9" }],
        protected: ["sudo"],
      },
    });
    fireEvent.change(await screen.findByLabelText("Packages to install"), {
      target: { value: "cowsay" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Preview install" }));
    expect(
      await screen.findByText(/LinuxPilot never removes/),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Install" })).toBeDisabled();
  });

  it("offers to finish an interrupted dpkg run", async () => {
    const { mutate } = setup({ updates: { ...UPDATES, interrupted: true } });
    fireEvent.click(
      await screen.findByRole("button", { name: /Finish it now/ }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Repair" }));
    await waitFor(() =>
      expect(mutate).toHaveBeenCalledWith(
        "/operations/async",
        expect.objectContaining({
          operation: expect.objectContaining({ action: "repair" }),
        }),
      ),
    );
    expect(mutate).not.toHaveBeenCalledWith(
      "/packages/preview",
      expect.anything(),
    );
  });
});
