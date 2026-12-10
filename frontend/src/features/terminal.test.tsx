import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { SessionContext } from "../app/context";
import * as apiClient from "../services/api";
import type { Auth, TerminalStatus } from "../types/api";
import { Terminal } from "./terminal";

vi.mock("@xterm/xterm", () => ({
  Terminal: class {
    cols = 80;
    rows = 24;
    loadAddon() {}
    open() {}
    focus() {}
    write() {}
    dispose() {}
    onData() {
      return { dispose() {} };
    }
  },
}));

vi.mock("@xterm/addon-fit", () => ({
  FitAddon: class {
    fit() {}
  },
}));

class FakeWebSocket {
  static OPEN = 1;
  static CLOSING = 2;
  static instances: FakeWebSocket[] = [];
  readyState = FakeWebSocket.OPEN;
  url: string;
  sent: string[] = [];
  onmessage: ((ev: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  onerror: (() => void) | null = null;
  constructor(url: string) {
    this.url = url;
    FakeWebSocket.instances.push(this);
  }
  send(data: string) {
    this.sent.push(data);
  }
  close() {
    this.readyState = 3;
    this.onclose?.();
  }
}

function setup({
  permissions = ["system.read", "terminal.access"],
  status = { enabled: true, idle_seconds: 900, helper_available: true },
}: {
  permissions?: string[];
  status?: TerminalStatus;
} = {}) {
  FakeWebSocket.instances = [];
  vi.stubGlobal("WebSocket", FakeWebSocket);
  vi.spyOn(apiClient, "api").mockResolvedValue(status as never);
  const auth: Auth = {
    username: "alice",
    uid: 1000,
    can_administer: true,
    administrator: permissions.includes("terminal.access"),
    permissions,
    csrf: "csrf",
  };
  render(
    <QueryClientProvider client={new QueryClient()}>
      <SessionContext.Provider value={{ auth, refresh: () => {} }}>
        <Terminal />
      </SessionContext.Provider>
    </QueryClientProvider>,
  );
}

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe("terminal", () => {
  it("requires administrative access and never opens a socket in limited mode", async () => {
    setup({ permissions: ["system.read"] });
    expect(
      await screen.findByText(/Turn on administrative access/),
    ).toBeInTheDocument();
    expect(FakeWebSocket.instances).toHaveLength(0);
  });

  it("shows a policy notice when terminal_enabled is false", async () => {
    setup({
      status: { enabled: false, idle_seconds: 900, helper_available: true },
    });
    expect(
      await screen.findByText(/Browser terminal access is disabled/),
    ).toBeInTheDocument();
    expect(FakeWebSocket.instances).toHaveLength(0);
  });

  it("connects, reflects ready metadata, and disconnects cleanly", async () => {
    setup();
    await waitFor(() => expect(FakeWebSocket.instances).toHaveLength(1));
    const ws = FakeWebSocket.instances[0];
    expect(ws.url).toContain("/api/v1/ws/terminal");

    ws.onmessage?.({
      data: JSON.stringify({
        type: "ready",
        username: "alice",
        shell: "/bin/bash",
        idle_seconds: 900,
      }),
    });
    expect(await screen.findByText("Connected")).toBeInTheDocument();
    expect(screen.getByText(/alice \(\/bin\/bash\)/)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Disconnect/ }));
    expect(await screen.findByText("Disconnected.")).toBeInTheDocument();
  });
});
