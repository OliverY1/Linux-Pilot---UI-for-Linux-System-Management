import { useQuery } from "@tanstack/react-query";
import { Download, FolderOpen, History, Pencil } from "lucide-react";
import type { FileEntry, FileScope } from "../../types/api";
import { api } from "../../services/api";
import { Button } from "../../components/ui/button";
import { bytes } from "../../components/common";
import { FileIcon } from "./icons";
import {
  KIND_LABELS,
  MAX_PREVIEW_IMAGE,
  MAX_TEXT,
  PREVIEW_IMAGE_TYPES,
  extension,
  fileKind,
  formatDate,
  join,
  symbolic,
} from "./model";
import { useDirectory } from "./store";

const TEXT_LINES = 400;

export function downloadUrl(path: string, scope: FileScope = "home") {
  return `/api/v1/files/download?path=${encodeURIComponent(path)}&scope=${encodeURIComponent(scope)}`;
}

/** Image bytes as a data: URL, which the page's Content-Security-Policy allows. */
async function imageData(path: string, scope: FileScope, type: string) {
  const response = await fetch(downloadUrl(path, scope), {
    credentials: "same-origin",
  });
  if (!response.ok) throw new Error("The image could not be loaded");
  const blob = new Blob([await response.arrayBuffer()], { type });
  return await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result as string);
    reader.onerror = () => reject(new Error("The image could not be read"));
    reader.readAsDataURL(blob);
  });
}

function TextPreview({
  path,
  scope,
  size,
}: {
  path: string;
  scope: FileScope;
  size: number;
}) {
  const q = useQuery({
    queryKey: ["file-preview", scope, path, size],
    queryFn: () =>
      api<{ content: string }>(
        `/files/content?path=${encodeURIComponent(path)}&scope=${encodeURIComponent(scope)}`,
      ),
    retry: false,
    staleTime: 10_000,
  });
  if (q.isPending) return <div className="fm-preview-note">Loading…</div>;
  if (q.error)
    return <div className="fm-preview-note">No preview: {q.error.message}</div>;
  const lines = q.data.content.split("\n");
  return (
    <pre className="fm-preview-text" aria-label="File contents">
      {lines.slice(0, TEXT_LINES).join("\n")}
      {lines.length > TEXT_LINES &&
        `\n… ${lines.length - TEXT_LINES} more lines`}
    </pre>
  );
}

function ImagePreview({
  path,
  scope,
  name,
  size,
}: {
  path: string;
  scope: FileScope;
  name: string;
  size: number;
}) {
  const type = PREVIEW_IMAGE_TYPES[extension(name)];
  const q = useQuery({
    queryKey: ["file-image", scope, path, size],
    queryFn: () => imageData(path, scope, type),
    retry: false,
    staleTime: 60_000,
  });
  if (q.isPending) return <div className="fm-preview-note">Loading…</div>;
  if (q.error) return <div className="fm-preview-note">{q.error.message}</div>;
  return <img className="fm-preview-image" src={q.data} alt={name} />;
}

function FolderSummary({ path, scope }: { path: string; scope: FileScope }) {
  const q = useDirectory(path, scope);
  if (q.isPending) return <div className="fm-preview-note">Loading…</div>;
  if (q.error) return <div className="fm-preview-note">{q.error.message}</div>;
  const folders = q.data.entries.filter((e) => e.directory).length;
  const files = q.data.entries.length - folders;
  return (
    <div className="fm-preview-note">
      {folders} {folders === 1 ? "folder" : "folders"}, {files}{" "}
      {files === 1 ? "file" : "files"}
      {q.data.truncated && " (first 2,000 entries)"}
    </div>
  );
}

export function PreviewPanel({
  dir,
  scope,
  entries,
  owner,
  group,
  canWrite,
  onOpen,
  onEdit,
  onHistory,
}: {
  dir: string;
  scope: FileScope;
  /** Selected entries, or the cursor's entry. */
  entries: FileEntry[];
  owner: (uid: number) => string;
  group: (gid: number) => string;
  canWrite: boolean;
  onOpen: (entry: FileEntry) => void;
  onEdit: (entry: FileEntry) => void;
  onHistory?: (entry: FileEntry) => void;
}) {
  if (entries.length === 0)
    return (
      <aside className="fm-preview" aria-label="Preview">
        <div className="fm-preview-empty">
          Select a file to see its details and contents.
        </div>
      </aside>
    );
  if (entries.length > 1) {
    const total = entries.reduce(
      (sum, e) => sum + (e.directory ? 0 : e.size),
      0,
    );
    return (
      <aside className="fm-preview" aria-label="Preview">
        <div className="fm-preview-head">
          <strong>{entries.length} items selected</strong>
          <span className="muted">{bytes(total)} in files</span>
        </div>
      </aside>
    );
  }
  const entry = entries[0];
  const path = join(dir, entry.name);
  const kind = fileKind(entry);
  const regular = !entry.directory && !entry.symlink;
  const image =
    regular &&
    PREVIEW_IMAGE_TYPES[extension(entry.name)] &&
    entry.size <= MAX_PREVIEW_IMAGE;
  const text =
    regular &&
    !image &&
    entry.size <= MAX_TEXT &&
    ["text", "code", "file", "executable"].includes(kind);
  return (
    <aside className="fm-preview" aria-label="Preview">
      <div className="fm-preview-head">
        <FileIcon entry={entry} size={36} />
        <strong title={entry.name}>{entry.name}</strong>
        <span className="muted">{KIND_LABELS[kind]}</span>
      </div>
      <div className="fm-preview-body">
        {entry.directory && !entry.symlink && (
          <FolderSummary path={path} scope={scope} />
        )}
        {image && (
          <ImagePreview
            path={path}
            scope={scope}
            name={entry.name}
            size={entry.size}
          />
        )}
        {text && <TextPreview path={path} scope={scope} size={entry.size} />}
        {regular && !image && !text && (
          <div className="fm-preview-note">
            No preview for this kind of file.
          </div>
        )}
        {entry.symlink && (
          <div className="fm-preview-note">
            Symbolic links are shown but never followed.
          </div>
        )}
      </div>
      <dl className="fm-preview-facts">
        {!entry.directory && (
          <>
            <dt>Size</dt>
            <dd>
              {bytes(entry.size)}
              {entry.size >= 1024 && (
                <span className="muted">
                  {" "}
                  ({entry.size.toLocaleString()} bytes)
                </span>
              )}
            </dd>
          </>
        )}
        <dt>Modified</dt>
        <dd>{formatDate(entry.modified)}</dd>
        <dt>Permissions</dt>
        <dd>
          <code>
            {entry.mode} {symbolic(entry.mode)}
          </code>
        </dd>
        <dt>Owner</dt>
        <dd>
          {owner(entry.uid)} <span className="muted">({entry.uid})</span>
        </dd>
        <dt>Group</dt>
        <dd>
          {group(entry.gid)} <span className="muted">({entry.gid})</span>
        </dd>
        <dt>Location</dt>
        <dd>
          <code>/{path}</code>
        </dd>
      </dl>
      <div className="fm-preview-actions">
        {entry.directory && !entry.symlink && (
          <Button variant="outline" size="sm" onClick={() => onOpen(entry)}>
            <FolderOpen size={14} />
            Open
          </Button>
        )}
        {regular && entry.size <= MAX_TEXT && (
          <Button variant="outline" size="sm" onClick={() => onEdit(entry)}>
            <Pencil size={14} />
            {canWrite ? "Edit" : "View"}
          </Button>
        )}
        {regular && entry.size <= MAX_PREVIEW_IMAGE && (
          <a
            className="btn btn-outline btn-sm"
            href={downloadUrl(path, scope)}
            download={entry.name}
          >
            <Download size={14} />
            Download
          </a>
        )}
        {scope === "managed" && onHistory && !entry.symlink && (
          <Button variant="outline" size="sm" onClick={() => onHistory(entry)}>
            <History size={14} />
            {entry.directory ? "Folder revisions" : "History"}
          </Button>
        )}
      </div>
    </aside>
  );
}
