import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { describe, it, expect, vi } from "vitest";
import { MemoryRouter } from "react-router-dom";
import { DataTable } from "./common";
import { Sidebar } from "../app/navigation";
import { SessionContext, Allowed } from "../app/context";
import { AuthPage } from "../features/auth";
import * as apiClient from "../services/api";
import { symbolic } from "../features/files";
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
  it("hides actions without an application permission", () => {
    const auth = {
      id: "viewer",
      username: "reader",
      role: "viewer",
      permissions: ["system.read"],
      csrf: "csrf",
    } as Auth;
    render(
      <SessionContext.Provider value={{ auth, refresh: () => {} }}>
        <Allowed permission="users.create">
          <button>Create Linux user</button>
        </Allowed>
      </SessionContext.Provider>,
    );
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });
  it("requires a setup token and strong password in the initial form", () => {
    render(<AuthPage setup onSuccess={vi.fn()} />);
    expect(screen.getByLabelText("Initial setup token")).toBeRequired();
    expect(screen.getByLabelText("Password")).toHaveAttribute(
      "minlength",
      "12",
    );
    expect(
      screen.getByRole("button", { name: "Create administrator" }),
    ).toHaveAttribute("type", "submit");
  });
  it("trims a copied setup token without altering the password", async () => {
    const request = vi.spyOn(apiClient, "mutate").mockResolvedValue({});
    const success = vi.fn();
    try {
      render(<AuthPage setup onSuccess={success} />);
      fireEvent.change(screen.getByLabelText("Initial setup token"), {
        target: { value: "  copied-token  " },
      });
      fireEvent.change(screen.getByLabelText("Username"), {
        target: { value: "admin" },
      });
      fireEvent.change(screen.getByLabelText("Password"), {
        target: { value: "  keep these spaces  " },
      });
      const form = screen
        .getByRole("button", { name: "Create administrator" })
        .closest("form")!;
      fireEvent.submit(form);
      await waitFor(() =>
        expect(request).toHaveBeenCalledWith("/auth/setup", {
          username: "admin",
          password: "  keep these spaces  ",
          setup_token: "copied-token",
        }),
      );
      await waitFor(() => expect(success).toHaveBeenCalledOnce());
    } finally {
      request.mockRestore();
    }
  });
  it("renders Unix permission bits accurately", () => {
    expect(symbolic("0640")).toBe("rw-r-----");
    expect(symbolic("0755")).toBe("rwxr-xr-x");
  });
});
