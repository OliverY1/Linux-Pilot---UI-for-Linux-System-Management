import { useCallback, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../../services/api";
import type { FileList, FileScope, Group, LinuxUser } from "../../types/api";
import type { Sort } from "./model";

export type ViewMode = "columns" | "icons" | "list";

export interface Preferences {
  view: ViewMode;
  showHidden: boolean;
  showPreview: boolean;
  sort: Sort;
  /** Folders pinned to the sidebar, relative to the file root. */
  pins: string[];
}
const KEY = "linuxpilot-file-manager";
const DEFAULTS: Preferences = {
  view: "list",
  showHidden: false,
  showPreview: true,
  sort: { key: "name", descending: false },
  pins: [],
};
function load(): Preferences {
  try {
    const saved = JSON.parse(
      localStorage.getItem(KEY) ?? "{}",
    ) as Partial<Preferences>;
    return {
      ...DEFAULTS,
      ...saved,
      pins: Array.isArray(saved.pins)
        ? saved.pins.filter((p) => typeof p === "string").slice(0, 50)
        : [],
    };
  } catch {
    return DEFAULTS;
  }
}
/** View preferences and pins, kept in this browser like Strata's settings file. */
export function usePreferences() {
  const [prefs, setPrefs] = useState<Preferences>(load);
  const update = useCallback((change: Partial<Preferences>) => {
    setPrefs((current) => {
      const next = { ...current, ...change };
      try {
        localStorage.setItem(KEY, JSON.stringify(next));
      } catch {
        // Private browsing or a full quota: keep the choice for this visit.
      }
      return next;
    });
  }, []);
  return [prefs, update] as const;
}

export function directoryKey(path: string, scope: FileScope = "home") {
  return ["files", scope, path];
}
export function useDirectory(path: string | null, scope: FileScope = "home") {
  return useQuery({
    queryKey: directoryKey(path ?? "", scope),
    queryFn: () =>
      api<FileList>(
        `/files?path=${encodeURIComponent(path!)}&scope=${encodeURIComponent(scope)}`,
      ),
    enabled: path !== null,
    retry: false,
  });
}

/** uid and gid to names, from the read-only account inventory. */
export function useOwners() {
  const users = useQuery({
    queryKey: ["users"],
    queryFn: () => api<LinuxUser[]>("/users"),
    staleTime: 60_000,
  });
  const groups = useQuery({
    queryKey: ["groups"],
    queryFn: () => api<Group[]>("/groups"),
    staleTime: 60_000,
  });
  return {
    user: (uid: number) =>
      users.data?.find((u) => u.uid === uid)?.name ?? String(uid),
    group: (gid: number) =>
      groups.data?.find((g) => g.gid === gid)?.name ?? String(gid),
  };
}
