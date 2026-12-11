import { act, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { SessionContext } from "../../app/context";
import { ActionsProvider } from "../../components/dialog";
import * as apiClient from "../../services/api";
import type { Auth } from "../../types/api";
import { EditorDialog, type EditorTarget } from "./dialogs";

const auth: Auth = {
  username: "alice",
  uid: 1000,
  can_administer: true,
  administrator: true,
  permissions: ["files.read", "files.write"],
  csrf: "csrf",
};

function editor(target: EditorTarget) {
  return (
    <QueryClientProvider client={new QueryClient()}>
      <SessionContext.Provider value={{ auth, refresh: () => {} }}>
        <ActionsProvider>
          <EditorDialog
            target={target}
            scope="managed"
            canWrite
            onClose={() => {}}
            onSaved={() => {}}
          />
        </ActionsProvider>
      </SessionContext.Provider>
    </QueryClientProvider>
  );
}

afterEach(() => vi.restoreAllMocks());

describe("EditorDialog", () => {
  it("keeps the newest file when an earlier load answers last", async () => {
    const pending = new Map<string, (value: unknown) => void>();
    vi.spyOn(apiClient, "api").mockImplementation(
      (path: string) =>
        new Promise((resolve) => {
          const file = new URL(path, "http://test").searchParams.get("path");
          pending.set(file ?? "", resolve);
        }) as never,
    );
    const view = render(editor({ path: "slow.txt", isNew: false }));
    view.rerender(editor({ path: "fast.txt", isNew: false }));

    await act(async () => {
      pending.get("fast.txt")?.({ content: "fast contents", sha256: "b" });
    });
    await act(async () => {
      pending.get("slow.txt")?.({ content: "slow contents", sha256: "a" });
    });

    expect(screen.getByLabelText("Contents")).toHaveValue("fast contents");
  });
});
