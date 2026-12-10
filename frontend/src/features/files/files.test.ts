import { describe, expect, it } from "vitest";
import type { FileEntry } from "../../types/api";
import { fuzzyFilter, fuzzyMatch } from "./fuzzy";
import {
  ancestry,
  basename,
  copyName,
  fileKind,
  isInside,
  join,
  normalizeLocation,
  parent,
  sortEntries,
  symbolic,
  validName,
} from "./model";

const entry = (name: string, extra: Partial<FileEntry> = {}): FileEntry => ({
  name,
  directory: false,
  symlink: false,
  size: 0,
  mode: "0644",
  uid: 1000,
  gid: 1000,
  ...extra,
});

describe("paths", () => {
  it("joins, splits and walks paths relative to the root", () => {
    expect(join(".", "a")).toBe("a");
    expect(join("a/b", "c")).toBe("a/b/c");
    expect(parent("a/b/c")).toBe("a/b");
    expect(parent("a")).toBe(".");
    expect(basename("a/b/c.txt")).toBe("c.txt");
    expect(ancestry(".")).toEqual(["."]);
    expect(ancestry("a/b")).toEqual([".", "a", "a/b"]);
  });
  it("keeps typed locations inside the root", () => {
    expect(normalizeLocation("/")).toBe(".");
    expect(normalizeLocation(" /srv//data/./logs/ ")).toBe("srv/data/logs");
    expect(normalizeLocation("../etc")).toBeNull();
    expect(normalizeLocation("a/../../b")).toBeNull();
  });
  it("knows when a folder would move into itself", () => {
    expect(isInside("a/b", "a")).toBe(true);
    expect(isInside("a", "a")).toBe(true);
    expect(isInside("ab", "a")).toBe(false);
  });
  it("accepts only single path components as names", () => {
    expect(validName("report.txt")).toBe(true);
    for (const bad of ["", ".", "..", "a/b", "x\0y"])
      expect(validName(bad)).toBe(false);
  });
});

describe("entries", () => {
  it("shows mode bits symbolically", () => {
    expect(symbolic("0640")).toBe("rw-r-----");
    expect(symbolic("0755")).toBe("rwxr-xr-x");
  });
  it("recognises kinds by type, extension and execute bits", () => {
    expect(fileKind(entry("docs", { directory: true }))).toBe("folder");
    expect(fileKind(entry("link", { symlink: true }))).toBe("symlink");
    expect(fileKind(entry("photo.JPG"))).toBe("image");
    expect(fileKind(entry("main.rs"))).toBe("code");
    expect(fileKind(entry("backup.tar.gz"))).toBe("archive");
    expect(fileKind(entry("run", { mode: "0755" }))).toBe("executable");
    expect(fileKind(entry("data"))).toBe("file");
  });
  it("sorts folders first and names naturally", () => {
    const list = [
      entry("file10.txt", { size: 5 }),
      entry("b", { directory: true }),
      entry("file2.txt", { size: 50 }),
      entry("A", { directory: true }),
    ];
    expect(
      sortEntries(list, { key: "name", descending: false }).map((e) => e.name),
    ).toEqual(["A", "b", "file2.txt", "file10.txt"]);
    expect(
      sortEntries(list, { key: "size", descending: true }).map((e) => e.name),
    ).toEqual(["b", "A", "file2.txt", "file10.txt"]);
  });
  it("names copies without replacing anything", () => {
    const taken = new Set(["report.txt", "report (copy).txt"]);
    expect(copyName("report.txt", taken)).toBe("report (copy 2).txt");
    expect(copyName("notes", new Set(["notes"]))).toBe("notes (copy)");
    expect(copyName(".env", new Set([".env"]))).toBe(".env (copy)");
  });
});

describe("fuzzy filter", () => {
  it("matches characters in order, ignoring case", () => {
    expect(fuzzyMatch("rdm", "README.md")?.positions).toEqual([0, 3, 7]);
    expect(fuzzyMatch("xyz", "README.md")).toBeNull();
    expect(fuzzyMatch("", "anything")?.score).toBe(0);
  });
  it("ranks substrings and word starts above scattered matches", () => {
    const names = ["random.md", "README.md", "notes-readme.txt", "remade"];
    const order = fuzzyFilter(names, "readme", (n) => n).map((r) => r.item);
    expect(order[0]).toBe("README.md");
    expect(order).toContain("notes-readme.txt");
    expect(order).not.toContain("random.md");
  });
  it("prefers word boundaries for initials", () => {
    const a = fuzzyMatch("lp", "linux-pilot.conf")!;
    const b = fuzzyMatch("lp", "helpers.conf")!;
    expect(a.score).toBeGreaterThan(b.score);
    expect(a.positions).toEqual([0, 6]);
  });
});
