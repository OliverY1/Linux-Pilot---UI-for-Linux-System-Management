import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { SessionContext } from "../app/context";
import { ActionsProvider } from "../components/dialog";
import * as apiClient from "../services/api";
import type { Auth } from "../types/api";
import { Settings } from "./settings";

function setup(
  permissions: string[] = ["system.read", "settings.manage", "audit.read"],
) {
  const auth: Auth = {
    username: "alice",
    uid: 1000,
    can_administer: true,
    administrator: permissions.includes("settings.manage"),
    permissions,
    csrf: "csrf-token",
  };
  render(
    <QueryClientProvider client={new QueryClient()}>
      <SessionContext.Provider value={{ auth, refresh: () => {} }}>
        <ActionsProvider>
          <Settings />
        </ActionsProvider>
      </SessionContext.Provider>
    </QueryClientProvider>,
  );
}

afterEach(() => {
  vi.restoreAllMocks();
});

describe("settings", () => {
  it("exposes OpenAPI 3.1 download and restricts backup restore in limited mode", async () => {
    vi.spyOn(apiClient, "api").mockImplementation(async (path) => {
      if (path === "/settings") {
        return {
          sample_seconds: 3,
          retention_days: 7,
          version: "0.8.0",
          bind: "127.0.0.1:8080",
          public_origin: "http://127.0.0.1:8080",
          file_root: "/srv/linuxpilot/files",
          secure_cookies: false,
        } as never;
      }
      if (path === "/capabilities") {
        return {
          permissions: ["system.read"],
          username: "alice",
          administrator: false,
          can_administer: true,
          privileged_operations: "Require administrative access",
          disabled: {},
        } as never;
      }
      if (path === "/sessions") return [] as never;
      return {} as never;
    });

    setup(["system.read"]);

    const openapiLink = await screen.findByRole("link", {
      name: /Download OpenAPI 3.1 schema/,
    });
    expect(openapiLink).toHaveAttribute("href", "/api/v1/openapi.json");
    expect(
      screen.getByText(
        /Turn on administrative access to validate or restore configuration backups/,
      ),
    ).toBeInTheDocument();
  });

  it("validates a configuration backup and confirms preference restore", async () => {
    vi.spyOn(apiClient, "api").mockImplementation(async (path) => {
      if (path === "/settings") {
        return {
          sample_seconds: 3,
          retention_days: 7,
          version: "0.8.0",
          bind: "127.0.0.1:8080",
          public_origin: "http://127.0.0.1:8080",
          file_root: "/srv/linuxpilot/files",
          secure_cookies: false,
        } as never;
      }
      if (path === "/capabilities") {
        return {
          permissions: ["system.read", "settings.manage", "audit.read"],
          username: "alice",
          administrator: true,
          can_administer: true,
          privileged_operations: "Require administrative access",
          disabled: {},
        } as never;
      }
      if (path === "/sessions") return [] as never;
      return {} as never;
    });

    const mutateSpy = vi
      .spyOn(apiClient, "mutate")
      .mockImplementation(async (path) => {
        if (path === "/settings/validate") {
          return {
            valid: true,
            changes: [
              {
                key: "sample_seconds",
                current: 3,
                incoming: 10,
                changed: true,
              },
              {
                key: "retention_days",
                current: 7,
                incoming: 14,
                changed: true,
              },
            ],
            warnings: ["Host-level settings remain read-only."],
            restorable_keys: ["sample_seconds", "retention_days"],
          } as never;
        }
        return {
          ok: true,
          applied: { sample_seconds: 10, retention_days: 14 },
        } as never;
      });

    setup();

    const textarea = await screen.findByLabelText(/Backup JSON payload/);
    const bundle = {
      schema_version: 2,
      preferences: { sample_seconds: 10, retention_days: 14 },
    };
    fireEvent.change(textarea, { target: { value: JSON.stringify(bundle) } });
    fireEvent.click(screen.getByRole("button", { name: /Validate backup/ }));

    expect(
      await screen.findByText(/Host-level settings remain read-only/),
    ).toBeInTheDocument();
    expect(screen.getByText("sample_seconds")).toBeInTheDocument();

    fireEvent.click(
      screen.getByRole("button", { name: /Restore preferences…/ }),
    );
    fireEvent.click(
      await screen.findByRole("button", { name: "Confirm restore" }),
    );

    await waitFor(() =>
      expect(mutateSpy).toHaveBeenCalledWith("/settings/restore", {
        backup: bundle,
        confirmed: true,
      }),
    );
    expect(
      await screen.findByText("Configuration preferences restored."),
    ).toBeInTheDocument();
  });
});
