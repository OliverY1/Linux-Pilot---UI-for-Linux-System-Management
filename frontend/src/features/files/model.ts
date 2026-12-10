import type { FileEntry } from "../../types/api";

/** Paths are relative to the configured file root; "." is the root itself. */
export const ROOT = ".";

export function join(dir: string, name: string) {
  return dir === ROOT ? name : `${dir}/${name}`;
}
export function parent(path: string) {
  const i = path.lastIndexOf("/");
  return i < 0 ? ROOT : path.slice(0, i);
}
export function basename(path: string) {
  return path.slice(path.lastIndexOf("/") + 1);
}
/** Every directory from the root down to `path`, inclusive: ".", "a", "a/b". */
export function ancestry(path: string) {
  if (path === ROOT) return [ROOT];
  const parts = path.split("/");
  return [ROOT, ...parts.map((_, i) => parts.slice(0, i + 1).join("/"))];
}
/** Turns what someone types into the location bar into a root-relative path. */
export function normalizeLocation(input: string): string | null {
  const parts: string[] = [];
  for (const part of input.trim().split("/")) {
    if (part === "" || part === ".") continue;
    if (part === "..") return null;
    parts.push(part);
  }
  return parts.length ? parts.join("/") : ROOT;
}
export function isInside(path: string, folder: string) {
  return folder === ROOT || path === folder || path.startsWith(`${folder}/`);
}

export function symbolic(mode: string) {
  const n = parseInt(mode, 8);
  return [8, 7, 6, 5, 4, 3, 2, 1, 0]
    .map((bit, i) => (n & (1 << bit) ? "rwx"[i % 3] : "-"))
    .join("");
}
export const isHidden = (name: string) => name.startsWith(".");

export type FileKind =
  | "folder"
  | "symlink"
  | "image"
  | "text"
  | "code"
  | "archive"
  | "audio"
  | "video"
  | "pdf"
  | "executable"
  | "file";

const EXTENSIONS: Record<string, FileKind> = {};
for (const [kind, list] of [
  ["image", "png jpg jpeg gif webp bmp ico svg avif"],
  [
    "text",
    "txt md markdown log csv tsv conf cfg ini env list rst nfo service timer socket",
  ],
  [
    "code",
    "json yaml yml toml xml html htm css js mjs cjs ts tsx jsx py rb go rs c h cpp hpp java kt sh bash zsh fish php pl lua sql",
  ],
  ["archive", "zip tar gz tgz bz2 xz zst 7z rar deb rpm"],
  ["audio", "mp3 wav flac ogg oga m4a opus"],
  ["video", "mp4 mkv webm mov avi m4v"],
  ["pdf", "pdf"],
] as const) {
  for (const ext of list.split(" ")) EXTENSIONS[ext] = kind;
}
export function extension(name: string) {
  const i = name.lastIndexOf(".");
  return i > 0 ? name.slice(i + 1).toLowerCase() : "";
}
export function fileKind(entry: FileEntry): FileKind {
  if (entry.directory) return "folder";
  if (entry.symlink) return "symlink";
  const known = EXTENSIONS[extension(entry.name)];
  if (known) return known;
  if (parseInt(entry.mode, 8) & 0o111) return "executable";
  return "file";
}
export const KIND_LABELS: Record<FileKind, string> = {
  folder: "Folder",
  symlink: "Symbolic link",
  image: "Image",
  text: "Text",
  code: "Source code",
  archive: "Archive",
  audio: "Audio",
  video: "Video",
  pdf: "PDF document",
  executable: "Executable",
  file: "File",
};
/** Images the preview shows inline. The download endpoint caps files at 4 MiB. */
export const PREVIEW_IMAGE_TYPES: Record<string, string> = {
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  gif: "image/gif",
  webp: "image/webp",
  bmp: "image/bmp",
  ico: "image/x-icon",
  avif: "image/avif",
  svg: "image/svg+xml",
};
export const MAX_PREVIEW_IMAGE = 4 * 1024 * 1024;
export const MAX_TEXT = 1024 * 1024;

export type SortKey = "name" | "size" | "modified" | "kind";
export interface Sort {
  key: SortKey;
  descending: boolean;
}
const collator = new Intl.Collator(undefined, {
  numeric: true,
  sensitivity: "base",
});
/** Folders first, then by the chosen key, with natural name order as tie-break. */
export function sortEntries(entries: FileEntry[], sort: Sort) {
  const sign = sort.descending ? -1 : 1;
  return [...entries].sort((a, b) => {
    if (a.directory !== b.directory) return a.directory ? -1 : 1;
    let order = 0;
    if (sort.key === "size") order = a.size - b.size;
    else if (sort.key === "modified")
      order = (a.modified ?? 0) - (b.modified ?? 0);
    else if (sort.key === "kind")
      order = collator.compare(
        KIND_LABELS[fileKind(a)] + extension(a.name),
        KIND_LABELS[fileKind(b)] + extension(b.name),
      );
    return sign * (order || collator.compare(a.name, b.name));
  });
}

/** "report.txt" in a folder that has it becomes "report (copy).txt", then "(copy 2)". */
export function copyName(name: string, taken: Set<string>) {
  const ext = extension(name);
  const stem = ext ? name.slice(0, -(ext.length + 1)) : name;
  const suffix = ext ? `.${ext}` : "";
  for (let n = 1; ; n++) {
    const candidate = `${stem} (copy${n > 1 ? ` ${n}` : ""})${suffix}`;
    if (!taken.has(candidate)) return candidate;
  }
}
export function validName(name: string) {
  return (
    name.length > 0 &&
    name.length <= 255 &&
    name !== "." &&
    name !== ".." &&
    !name.includes("/") &&
    !name.includes("\0")
  );
}

const dateFormat = new Intl.DateTimeFormat(undefined, {
  dateStyle: "medium",
  timeStyle: "short",
});
export function formatDate(seconds?: number) {
  return seconds ? dateFormat.format(new Date(seconds * 1000)) : "—";
}
