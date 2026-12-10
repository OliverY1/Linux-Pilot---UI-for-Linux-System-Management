import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter } from "react-router-dom";
import { SessionContext } from "../app/context";
import * as apiClient from "../services/api";
import type { Auth, SchedulerStatus } from "../types/api";
import { Scheduler } from "./scheduler";

const SCHEDULER_DATA: SchedulerStatus = {
  management: true,
  timers: [
    {
      name: "linuxpilot-job-backup.timer",
      description: "Nightly backup",
      active: "active",
      sub: "waiting",
      enabled: "enabled",
      unit: "linuxpilot-job-backup.service",
      next_run: "Fri 2026-12-11 03:00:00 CET",
      last_run: "Thu 2026-12-10 03:00:00 CET",
      persistent: true,
      schedule: "*-*-* 03:00:00",
      managed: true,
      job_name: "backup",
      spec: {
        name: "backup",
        description: "Nightly backup",
        user: "alice",
        on_calendar: "*-*-* 03:00:00",
        command: "/usr/bin/rsync",
        args: ["-a", "/srv/src", "/srv/dst"],
        working_dir: "/srv",
        persistent: true,
        enabled: true,
      },
    },
    {
      name: "apt-daily.timer",
      description: "Daily apt download",
      active: "active",
      sub: "waiting",
      enabled: "enabled",
      unit: "apt-daily.service",
      next_run: "Fri 2026-12-11 06:00:00 CET",
      last_run: null,
      persistent: true,
      schedule: "*-*-* 06,18:00:00",
      managed: false,
      job_name: null,
    },
  ],
};

function setup(permissions = ["scheduler.read", "scheduler.manage"]) {
  vi.spyOn(apiClient, "api").mockImplementation(async (path: string) => {
    if (path === "/scheduler") return SCHEDULER_DATA as never;
    if (path === "/users") {
      return [
        {
          name: "root",
          uid: 0,
          gid: 0,
          description: "root",
          home: "/root",
          shell: "/bin/bash",
          system: true,
          password_status: "",
          administrator: false,
        },
        {
          name: "alice",
          uid: 1000,
          gid: 1000,
          description: "Alice",
          home: "/home/alice",
          shell: "/bin/bash",
          system: false,
          password_status: "",
          administrator: true,
        },
      ] as never;
    }
    return {} as never;
  });
  const mutate = vi.spyOn(apiClient, "mutate").mockResolvedValue({} as never);
  const auth: Auth = {
    username: "alice",
    uid: 1000,
    can_administer: true,
    administrator: permissions.includes("scheduler.manage"),
    permissions,
    csrf: "csrf",
  };
  render(
    <MemoryRouter>
      <QueryClientProvider client={new QueryClient()}>
        <SessionContext.Provider value={{ auth, refresh: () => {} }}>
          <Scheduler />
        </SessionContext.Provider>
      </QueryClientProvider>
    </MemoryRouter>,
  );
  return { mutate };
}

afterEach(() => vi.restoreAllMocks());

describe("scheduler", () => {
  it("lists both managed jobs and system timers and keeps limited sessions read-only", async () => {
    setup(["scheduler.read"]);
    expect(
      await screen.findByText("linuxpilot-job-backup.timer"),
    ).toBeInTheDocument();
    expect(screen.getByText("apt-daily.timer")).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /New scheduled job/ }),
    ).toBeNull();
  });

  it("creates a hardened typed scheduled user job", async () => {
    const { mutate } = setup();
    fireEvent.click(
      await screen.findByRole("button", { name: /New scheduled job/ }),
    );
    fireEvent.change(await screen.findByLabelText("Job name"), {
      target: { value: "cleanup" },
    });
    fireEvent.change(screen.getByLabelText("Run as Linux account"), {
      target: { value: "alice" },
    });
    fireEvent.change(screen.getByLabelText("Executable path"), {
      target: { value: "/usr/bin/find" },
    });
    fireEvent.change(screen.getByLabelText("Command arguments"), {
      target: { value: "/tmp/cache\n-delete" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save scheduled job" }));
    await waitFor(() =>
      expect(mutate).toHaveBeenCalledWith("/operations", {
        operation: {
          operation: "scheduler_upsert",
          job: {
            name: "cleanup",
            description: "",
            user: "alice",
            on_calendar: "daily",
            command: "/usr/bin/find",
            args: ["/tmp/cache", "-delete"],
            working_dir: null,
            persistent: true,
            enabled: true,
          },
        },
        confirmed: true,
      }),
    );
  });

  it("triggers a managed job via Run now", async () => {
    const { mutate } = setup();
    fireEvent.click(
      await screen.findByRole("button", { name: "Run backup now" }),
    );
    fireEvent.click(await screen.findByRole("button", { name: "Confirm" }));
    await waitFor(() =>
      expect(mutate).toHaveBeenCalledWith("/operations", {
        operation: {
          operation: "scheduler_action",
          name: "backup",
          action: "run_now",
        },
        confirmed: true,
      }),
    );
  });
});
