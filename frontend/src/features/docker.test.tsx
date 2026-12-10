import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { SessionContext } from "../app/context";
import * as apiClient from "../services/api";
import type { Auth, DockerStatus } from "../types/api";
import { Docker } from "./docker";

const DOCKER_RUNNING: DockerStatus = {
  installed: true,
  running: true,
  version: "29.1.3",
  containers: [
    {
      id: "0123456789abcdef0123456789abcdef",
      short_id: "0123456789ab",
      name: "web",
      image: "nginx:stable",
      state: "running",
      status: "Up 3 hours",
      ports: "0.0.0.0:80->80/tcp",
      created_at: "2026-12-10",
      running_for: "3 hours",
    },
    {
      id: "fedcba9876543210fedcba9876543210",
      short_id: "fedcba987654",
      name: "worker",
      image: "python:3.12",
      state: "exited",
      status: "Exited (0) 2 hours ago",
      ports: "",
      created_at: "2026-12-10",
      running_for: "5 hours",
    },
  ],
  images: [
    {
      id: "abcdef012345",
      repository: "nginx",
      tag: "stable",
      size: "187MB",
      created_since: "2 weeks ago",
    },
  ],
  volumes: [
    {
      name: "pgdata",
      driver: "local",
      mountpoint: "/var/lib/docker/volumes/pgdata/_data",
    },
  ],
  networks: [
    {
      id: "112233445566",
      name: "bridge",
      driver: "bridge",
      scope: "local",
    },
  ],
  management: true,
};

function setup(status: DockerStatus = DOCKER_RUNNING) {
  vi.spyOn(apiClient, "api").mockImplementation(async (path: string) => {
    if (path === "/docker") return status as never;
    if (path.includes("/logs")) {
      return {
        container: "0123456789abcdef0123456789abcdef",
        tail: 200,
        output: "2026-12-10T18:00:00Z nginx started",
        truncated: false,
      } as never;
    }
    return {} as never;
  });
  const mutate = vi.spyOn(apiClient, "mutate").mockResolvedValue({} as never);
  const auth: Auth = {
    username: "alice",
    uid: 1000,
    can_administer: true,
    administrator: true,
    permissions: ["docker.read", "docker.manage"],
    csrf: "csrf",
  };
  render(
    <QueryClientProvider client={new QueryClient()}>
      <SessionContext.Provider value={{ auth, refresh: () => {} }}>
        <Docker />
      </SessionContext.Provider>
    </QueryClientProvider>,
  );
  return { mutate };
}

afterEach(() => vi.restoreAllMocks());

describe("docker", () => {
  it("explains opt-in policy when docker_management is disabled", async () => {
    setup({ ...DOCKER_RUNNING, management: false });
    expect(
      await screen.findByText(/docker_management = true/),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Stop web" })).toBeNull();
  });

  it("opens bounded container logs modal and switches inventory tabs", async () => {
    setup();
    fireEvent.click(
      await screen.findByRole("button", { name: "Logs for web" }),
    );
    expect(await screen.findByText(/nginx started/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));

    fireEvent.click(screen.getByRole("tab", { name: /Images/ }));
    expect(await screen.findByText("187MB")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("tab", { name: /Volumes/ }));
    expect(await screen.findByText("pgdata")).toBeInTheDocument();
  });

  it("confirms and executes container lifecycle actions when opted in", async () => {
    const { mutate } = setup();
    fireEvent.click(await screen.findByRole("button", { name: "Stop web" }));
    fireEvent.click(
      await screen.findByRole("button", { name: "Confirm stop" }),
    );
    await waitFor(() =>
      expect(mutate).toHaveBeenCalledWith("/operations", {
        operation: {
          operation: "docker_container",
          container: "0123456789abcdef0123456789abcdef",
          action: "stop",
        },
        confirmed: true,
      }),
    );
  });
});
