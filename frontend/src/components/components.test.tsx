import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { describe, it, expect, vi } from "vitest";
import { MemoryRouter } from "react-router-dom";
import { DataTable } from "./common";
import { Sidebar } from "../app/navigation";
import { SessionContext, Allowed } from "../app/context";
import { AuthPage } from "../features/auth";
import { AccessSwitch } from "../app/access";
import * as apiClient from "../services/api";
import { symbolic } from "../features/files/model";
import type { Auth } from "../types/api";
describe("connected interface components", () => {
  it("provides all 19 navigation destinations", () => {
    render(
      <MemoryRouter>
        <Sidebar />
      </MemoryRouter>,
    );
    expect(screen.getAllByRole("link")).toHaveLength(20);
    expect(screen.getByRole("link", { name: "Overview" })).toHaveAttribute(
      "href",
      "/",
    );
    expect(screen.getByRole("link", { name: "Terminal" })).toHaveAttribute(
      "href",
      "/terminal",
    );
  });
  it("filters and sorts records", () => {
    render(
      <DataTable
        rows={[
          { name: "beta", uid: 2 },
          { name: "alice", uid: 1 },
        ]}
        columns={[
          { key: "name", label: "Name" },
          { key: "uid", label: "UID", value: (r) => r.uid },
        ]}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "UID" }));
    expect(screen.getAllByRole("row")[1]).toHaveTextContent("alice");
    fireEvent.change(screen.getByRole("textbox", { name: "Search records" }), {
      target: { value: "beta" },
    });
    expect(screen.queryByText("alice")).not.toBeInTheDocument();
    expect(screen.getByText("beta")).toBeInTheDocument();
  });
  it("hides administrative actions in a limited session", () => {
    const auth: Auth = {
      username: "reader",
      uid: 1001,
      can_administer: false,
      administrator: false,
      permissions: ["system.read", "users.read"],
      csrf: "csrf",
    };
    render(
      <SessionContext.Provider value={{ auth, refresh: () => {} }}>
        <Allowed permission="users.create">
          <button>Create Linux user</button>
        </Allowed>
      </SessionContext.Provider>,
    );
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });
  it("signs in with a Linux account and remembers administrative access", async () => {
    const request = vi.spyOn(apiClient, "mutate").mockResolvedValue({});
    const success = vi.fn();
    localStorage.removeItem("linuxpilot-administrative");
    try {
      render(<AuthPage onSuccess={success} />);
      expect(screen.queryByLabelText("Initial setup token")).toBeNull();
      const administrative = screen.getByRole("checkbox");
      expect(administrative).toBeChecked();
      fireEvent.change(screen.getByLabelText("User name"), {
        target: { value: "alice" },
      });
      fireEvent.change(screen.getByLabelText("Password"), {
        target: { value: "  keep these spaces  " },
      });
      fireEvent.click(administrative);
      fireEvent.submit(
        screen.getByRole("button", { name: "Sign in" }).closest("form")!,
      );
      await waitFor(() =>
        expect(request).toHaveBeenCalledWith("/auth/login", {
          username: "alice",
          password: "  keep these spaces  ",
          administrative: false,
        }),
      );
      await waitFor(() => expect(success).toHaveBeenCalledOnce());
      expect(localStorage.getItem("linuxpilot-administrative")).toBe("off");
    } finally {
      request.mockRestore();
    }
  });
  it("explains when the helper service is not running", () => {
    render(<AuthPage helperAvailable={false} onSuccess={vi.fn()} />);
    expect(screen.getByText(/helper service is not running/)).toBeVisible();
  });
  it("shows the access level and offers administrative access", () => {
    const auth: Auth = {
      username: "alice",
      uid: 1000,
      can_administer: true,
      administrator: false,
      permissions: ["system.read"],
      csrf: "csrf",
    };
    render(
      <SessionContext.Provider value={{ auth, refresh: () => {} }}>
        <AccessSwitch />
      </SessionContext.Provider>,
    );
    fireEvent.click(screen.getByRole("button", { name: "Limited access" }));
    expect(screen.getByLabelText("Password for alice")).toBeRequired();
    expect(
      screen.getByRole("button", { name: "Authenticate" }),
    ).toHaveAttribute("type", "submit");
  });
  it("renders Unix permission bits accurately", () => {
    expect(symbolic("0640")).toBe("rw-r-----");
    expect(symbolic("0755")).toBe("rwxr-xr-x");
  });
});
