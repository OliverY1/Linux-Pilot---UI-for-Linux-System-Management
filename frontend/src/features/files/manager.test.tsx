import {
  render,
  screen,
  fireEvent,
  waitFor,
  within,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { SessionContext } from "../../app/context";
import { ActionsProvider } from "../../components/dialog";
import * as apiClient from "../../services/api";
import type { Auth, FileEntry, FileList } from "../../types/api";
import { Files } from ".";

const file = (name: string, extra: Partial<FileEntry> = {}): FileEntry => ({
  name,
  directory: false,
  symlink: false,
  size: 12,
  mode: "0600",
  uid: 999,
  gid: 999,
  modified: 1_765_000_000,
  ...extra,
});
const TREE: Record<string, FileEntry[]> = {
  ".": [
    file("notes.txt"),
    file("docs", { directory: true, mode: "0700" }),
    file("README.md"),
    file(".hidden"),
  ],
  docs: [file("guide.md")],
};
const ADMIN = [
  "files.read",
  "files.write",
  "permissions.manage",
  "users.read",
  "groups.read",
];

function setup(permissions = ADMIN, props: { permissions?: boolean } = {}) {
  const listed: string[] = [];
  const scopes: string[] = [];
  vi.spyOn(apiClient, "api").mockImplementation(async (path: string) => {
    const url = new URL(path, "http://test");
    if (url.pathname === "/files") {
      const dir = url.searchParams.get("path") ?? ".";
      const scope = url.searchParams.get("scope") ?? "managed";
      listed.push(dir);
      scopes.push(scope);
      return {
        path: dir,
        root: scope === "home" ? "/home/alice" : "/srv/linuxpilot/files",
        scope: scope as "home" | "managed",
        entries: TREE[dir] ?? [],
        truncated: false,
      } satisfies FileList as never;
    }
    if (url.pathname === "/files/content")
      return { content: "hello", sha256: "x" } as never;
    return [] as never;
  });
  const mutate = vi.spyOn(apiClient, "mutate").mockResolvedValue({});
  const auth: Auth = {
    username: "alice",
    uid: 1000,
    can_administer: true,
    administrator: true,
    permissions,
    csrf: "csrf",
  };
  render(
    <QueryClientProvider client={new QueryClient()}>
      <SessionContext.Provider value={{ auth, refresh: () => {} }}>
        <ActionsProvider>
          <Files {...props} />
        </ActionsProvider>
      </SessionContext.Provider>
    </QueryClientProvider>,
  );
  return { listed, scopes, mutate };
}
const names = () =>
  screen.getAllByRole("option").map((o) => o.getAttribute("aria-label"));

beforeEach(() => localStorage.clear());
afterEach(() => vi.restoreAllMocks());

describe("file manager", () => {
  it("lists folders first, hides dotfiles and filters fuzzily", async () => {
    setup();
    await waitFor(() =>
      expect(names()).toEqual(["docs", "notes.txt", "README.md"]),
    );
    fireEvent.change(
      screen.getByRole("textbox", { name: "Filter this folder" }),
      {
        target: { value: "rdm" },
      },
    );
    expect(names()).toEqual(["README.md"]);
    fireEvent.click(screen.getByRole("button", { name: "Show hidden files" }));
    fireEvent.change(
      screen.getByRole("textbox", { name: "Filter this folder" }),
      {
        target: { value: "" },
      },
    );
    expect(names()).toContain(".hidden");
  });

  it("moves with the keyboard and opens folders", async () => {
    const { listed } = setup();
    const list = await screen.findByRole("listbox");
    await waitFor(() => expect(names()).toHaveLength(3));
    list.focus();
    fireEvent.keyDown(list, { key: "ArrowDown" });
    expect(screen.getByRole("option", { name: "docs" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    fireEvent.keyDown(list, { key: "Enter" });
    await waitFor(() => expect(names()).toEqual(["guide.md"]));
    expect(listed).toContain("docs");
    fireEvent.keyDown(screen.getByRole("listbox"), { key: "Backspace" });
    // Back in the parent, the folder we came from is selected again.
    await waitFor(() =>
      expect(screen.getByRole("option", { name: "docs" })).toHaveAttribute(
        "aria-selected",
        "true",
      ),
    );
  });

  it("focuses the list without scrolling and opens files on double click", async () => {
    setup();
    await waitFor(() => expect(names()).toHaveLength(3));
    const focus = vi.spyOn(HTMLElement.prototype, "focus");
    const row = screen.getByRole("option", { name: "notes.txt" });
    // A page scroll between the two clicks would move the row away from the
    // pointer, so the double click would miss it.
    fireEvent.mouseDown(row, { button: 0 });
    expect(focus).toHaveBeenCalledWith({ preventScroll: true });
    expect(row).toHaveAttribute("aria-selected", "true");
    fireEvent.doubleClick(row);
    expect(
      await screen.findByRole("textbox", { name: "Contents" }),
    ).toHaveValue("hello");
  });

  it("copies and pastes without replacing existing files", async () => {
    const { mutate } = setup();
    await waitFor(() => expect(names()).toHaveLength(3));
    fireEvent.mouseDown(screen.getByRole("option", { name: "notes.txt" }), {
      button: 0,
    });
    const list = screen.getByRole("listbox");
    fireEvent.keyDown(list, { key: "c", ctrlKey: true });
    fireEvent.keyDown(list, { key: "v", ctrlKey: true });
    await waitFor(() =>
      expect(mutate).toHaveBeenCalledWith("/files/copy", {
        from: "notes.txt",
        to: "notes (copy).txt",
        confirmed: true,
        scope: "home",
      }),
    );
  });

  it("asks before deleting and deletes every selected item", async () => {
    const { mutate } = setup();
    await waitFor(() => expect(names()).toHaveLength(3));
    const list = screen.getByRole("listbox");
    fireEvent.keyDown(list, { key: "a", ctrlKey: true });
    fireEvent.keyDown(list, { key: "Delete" });
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("Delete 3 items permanently?");
    expect(mutate).not.toHaveBeenCalled();
    fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(mutate).toHaveBeenCalledTimes(3));
    expect(mutate).toHaveBeenCalledWith("/files/delete", {
      path: "README.md",
      confirmed: true,
      scope: "home",
    });
  });

  it("defaults to the signed-in user home directory and switches to Managed files", async () => {
    const { scopes } = setup();
    await waitFor(() => expect(names()).toHaveLength(3));
    expect(scopes).toContain("home");
    expect(screen.getByText("/home/alice")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Managed files" }));
    await waitFor(() => expect(scopes).toContain("managed"));
    expect(
      await screen.findByText("/srv/linuxpilot/files"),
    ).toBeInTheDocument();
  });

  it("offers privileged file actions in the context menu on managed files", async () => {
    setup(ADMIN, { permissions: true });
    await waitFor(() => expect(names()).toHaveLength(3));
    const focus = vi.spyOn(HTMLElement.prototype, "focus");
    fireEvent.contextMenu(screen.getByRole("option", { name: "notes.txt" }));
    const menu = screen.getByRole("menu", { name: "Actions for notes.txt" });
    // Focusing the menu must not scroll the page: a scroll closes the menu.
    expect(focus).toHaveBeenCalled();
    for (const [options] of focus.mock.calls)
      expect(options).toEqual({ preventScroll: true });
    expect(
      within(menu).getByRole("menuitem", { name: /Edit permissions/ }),
    ).toBeInTheDocument();
    fireEvent.click(within(menu).getByRole("menuitem", { name: /Rename/ }));
    expect(await screen.findByLabelText("New name")).toHaveValue("notes.txt");
  });

  it("is read only without write access", async () => {
    setup(["files.read", "users.read", "groups.read"]);
    await waitFor(() => expect(names()).toHaveLength(3));
    expect(screen.queryByRole("button", { name: "New folder" })).toBeNull();
    fireEvent.contextMenu(screen.getByRole("option", { name: "notes.txt" }));
    const menu = screen.getByRole("menu");
    expect(within(menu).queryByRole("menuitem", { name: /Delete/ })).toBeNull();
    expect(
      within(menu).queryByRole("menuitem", { name: /Edit permissions/ }),
    ).toBeNull();
  });
});
