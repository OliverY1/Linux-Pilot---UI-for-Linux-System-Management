import { useEffect, useRef, useState, type FormEvent } from "react";
import { useQuery } from "@tanstack/react-query";
import { Download, RefreshCw, Save, Trash2 } from "lucide-react";
import type { AclEntry, AclSubjectType, FileScope } from "../../types/api";
import { api, ApiError, mutate } from "../../services/api";
import { Modal, useActions } from "../../components/dialog";
import { Button } from "../../components/ui/button";
import { Failure, Loading, Notice } from "../../components/common";
import { basename, symbolic, validName } from "./model";

/* ---------- Text editor ---------- */

export interface EditorTarget {
  path: string;
  /** A new file is created with create_only, so it never replaces another. */
  isNew: boolean;
}
export function EditorDialog({
  target,
  scope,
  canWrite,
  onClose,
  onSaved,
}: {
  target: EditorTarget | null;
  scope: FileScope;
  canWrite: boolean;
  onClose: () => void;
  onSaved: (path: string) => void;
}) {
  const [content, setContent] = useState(""),
    [original, setOriginal] = useState(""),
    [sha256, setSha256] = useState<string | undefined>(),
    [loading, setLoading] = useState(false),
    [busy, setBusy] = useState(false),
    [error, setError] = useState(""),
    [conflict, setConflict] = useState(false),
    [cursor, setCursor] = useState({ line: 1, column: 1 });
  const area = useRef<HTMLTextAreaElement>(null);
  const dirty = content !== original;

  async function load(path: string) {
    setLoading(true);
    setError("");
    setConflict(false);
    try {
      const data = await api<{ content: string; sha256: string }>(
        `/files/content?path=${encodeURIComponent(path)}&scope=${encodeURIComponent(scope)}`,
      );
      setContent(data.content);
      setOriginal(data.content);
      setSha256(data.sha256);
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setLoading(false);
    }
  }
  useEffect(() => {
    if (!target) return;
    setContent("");
    setOriginal("");
    setSha256(undefined);
    setCursor({ line: 1, column: 1 });
    if (target.isNew) {
      setError("");
      setConflict(false);
    } else void load(target.path);
  }, [target]);

  async function save(e?: FormEvent) {
    e?.preventDefault();
    if (!target || !canWrite || busy) return;
    setBusy(true);
    setError("");
    setConflict(false);
    try {
      const result = await mutate<{ sha256: string }>(
        "/files/content",
        {
          path: target.path,
          content,
          confirmed: true,
          scope,
          ...(sha256 ? { expected_sha256: sha256 } : {}),
          ...(target.isNew && !sha256 ? { create_only: true } : {}),
        },
        "PUT",
      );
      setSha256(result.sha256);
      setOriginal(content);
      onSaved(target.path);
    } catch (e) {
      if (e instanceof ApiError && e.code === "edit_conflict")
        setConflict(true);
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }
  function close() {
    if (busy) return;
    if (dirty && !window.confirm("Discard the unsaved changes to this file?"))
      return;
    onClose();
  }
  function trackCursor() {
    const el = area.current;
    if (!el) return;
    const before = el.value.slice(0, el.selectionStart);
    const line = before.split("\n").length;
    setCursor({ line, column: before.length - before.lastIndexOf("\n") });
  }
  function download() {
    if (!target) return;
    const url = URL.createObjectURL(
      new Blob([content], { type: "text/plain;charset=utf-8" }),
    );
    const a = document.createElement("a");
    a.href = url;
    a.download = basename(target.path);
    a.click();
    URL.revokeObjectURL(url);
  }
  const name = target ? basename(target.path) : "";
  return (
    <Modal
      wide
      open={target !== null}
      onOpenChange={(open) => !open && close()}
      title={`${dirty ? "● " : ""}${name}`}
      description={
        canWrite
          ? "Saving replaces the file atomically. If it changed on disk since you opened it, nothing is overwritten."
          : "Read only: turn on administrative access to edit files."
      }
    >
      {target && (
        <form
          className="fm-editor"
          onSubmit={save}
          onKeyDown={(e) => {
            if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
              e.preventDefault();
              void save();
            }
          }}
        >
          {error && <Notice kind="error">{error}</Notice>}
          {conflict && (
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => void load(target.path)}
            >
              <RefreshCw size={14} />
              Reload from disk (discards your changes)
            </Button>
          )}
          {loading ? (
            <Loading />
          ) : (
            <textarea
              ref={area}
              aria-label="Contents"
              spellCheck={false}
              value={content}
              readOnly={!canWrite}
              onChange={(e) => {
                setContent(e.target.value);
                trackCursor();
              }}
              onKeyUp={trackCursor}
              onClick={trackCursor}
              onKeyDown={(e) => {
                // Tab indents instead of leaving the editor; Escape still closes.
                if (e.key !== "Tab" || !canWrite || e.shiftKey) return;
                e.preventDefault();
                const el = e.currentTarget;
                const { selectionStart: start, selectionEnd: end } = el;
                const next =
                  content.slice(0, start) + "\t" + content.slice(end);
                setContent(next);
                requestAnimationFrame(() => {
                  el.selectionStart = el.selectionEnd = start + 1;
                  trackCursor();
                });
              }}
            />
          )}
          <div className="fm-editor-bar">
            <span className="muted">
              /{target.path} · Ln {cursor.line}, Col {cursor.column} ·{" "}
              {new TextEncoder().encode(content).length.toLocaleString()} bytes
              {dirty && " · modified"}
            </span>
            <div className="row-actions">
              <Button type="button" variant="outline" onClick={download}>
                <Download size={16} />
                Download
              </Button>
              {canWrite && (
                <Button disabled={busy || loading || (!dirty && !target.isNew)}>
                  <Save size={16} />
                  {busy ? "Saving…" : "Save"}
                </Button>
              )}
            </div>
          </div>
        </form>
      )}
    </Modal>
  );
}

/* ---------- New folder, new file, rename ---------- */

export interface NameRequest {
  title: string;
  description: string;
  label: string;
  initial: string;
  action: string;
  /** Names already in the folder, to explain a clash before the server does. */
  taken: Set<string>;
  submit: (name: string) => Promise<void>;
}
export function NameDialog({
  request,
  onClose,
}: {
  request: NameRequest | null;
  onClose: () => void;
}) {
  const [name, setName] = useState(""),
    [error, setError] = useState(""),
    [busy, setBusy] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (!request) return;
    setName(request.initial);
    setError("");
    // Select the name without its extension, as file managers do.
    requestAnimationFrame(() => {
      const el = input.current;
      if (!el) return;
      el.focus();
      const dot = request.initial.lastIndexOf(".");
      el.setSelectionRange(0, dot > 0 ? dot : request.initial.length);
    });
  }, [request]);
  async function submit(e: FormEvent) {
    e.preventDefault();
    if (!request) return;
    const clean = name.trim();
    if (!validName(clean)) {
      setError("Use a name without slashes.");
      return;
    }
    if (clean !== request.initial && request.taken.has(clean)) {
      setError(`“${clean}” already exists in this folder.`);
      return;
    }
    setBusy(true);
    setError("");
    try {
      await request.submit(clean);
      onClose();
    } catch (err) {
      setError((err as Error).message);
    } finally {
      setBusy(false);
    }
  }
  return (
    <Modal
      open={request !== null}
      onOpenChange={(open) => !open && !busy && onClose()}
      title={request?.title ?? ""}
      description={request?.description ?? ""}
    >
      {request && (
        <form onSubmit={submit}>
          {error && <Notice kind="error">{error}</Notice>}
          <label>
            {request.label}
            <input
              ref={input}
              value={name}
              required
              maxLength={255}
              onChange={(e) => setName(e.target.value)}
            />
          </label>
          <div className="form-actions">
            <Button
              type="button"
              variant="outline"
              disabled={busy}
              onClick={onClose}
            >
              Cancel
            </Button>
            <Button disabled={busy || !name.trim()}>
              {busy ? "Working…" : request.action}
            </Button>
          </div>
        </form>
      )}
    </Modal>
  );
}

/* ---------- Delete ---------- */

export function DeleteDialog({
  paths,
  onClose,
  onDelete,
}: {
  paths: string[] | null;
  onClose: () => void;
  onDelete: (paths: string[]) => Promise<void>;
}) {
  const [busy, setBusy] = useState(false),
    [error, setError] = useState("");
  useEffect(() => setError(""), [paths]);
  const count = paths?.length ?? 0;
  return (
    <Modal
      open={paths !== null}
      onOpenChange={(open) => !open && !busy && onClose()}
      title={
        count === 1
          ? "Delete permanently?"
          : `Delete ${count} items permanently?`
      }
      description="There is no trash. Files and symbolic links are removed; folders only when they are empty."
    >
      {paths && (
        <form
          onSubmit={async (e) => {
            e.preventDefault();
            setBusy(true);
            setError("");
            try {
              await onDelete(paths);
              onClose();
            } catch (err) {
              setError((err as Error).message);
            } finally {
              setBusy(false);
            }
          }}
        >
          {error && <Notice kind="error">{error}</Notice>}
          <ul className="fm-path-list">
            {paths.slice(0, 12).map((p) => (
              <li key={p}>
                <code>/{p}</code>
              </li>
            ))}
            {paths.length > 12 && <li>and {paths.length - 12} more</li>}
          </ul>
          <div className="form-actions">
            <Button
              type="button"
              variant="outline"
              disabled={busy}
              onClick={onClose}
              autoFocus
            >
              Cancel
            </Button>
            <Button variant="destructive" disabled={busy}>
              <Trash2 size={15} />
              {busy ? "Deleting…" : "Delete"}
            </Button>
          </div>
        </form>
      )}
    </Modal>
  );
}

/* ---------- Upload conflicts ---------- */

export function ReplaceDialog({
  names,
  onAnswer,
}: {
  names: string[] | null;
  onAnswer: (replace: boolean) => void;
}) {
  return (
    <Modal
      open={names !== null}
      onOpenChange={(open) => !open && onAnswer(false)}
      title={
        names?.length === 1
          ? `Replace “${names[0]}”?`
          : `Replace ${names?.length ?? 0} existing files?`
      }
      description="Files with these names already exist in this folder. Replacing them cannot be undone."
    >
      {names && (
        <>
          {names.length > 1 && (
            <ul className="fm-path-list">
              {names.slice(0, 12).map((n) => (
                <li key={n}>
                  <code>{n}</code>
                </li>
              ))}
            </ul>
          )}
          <div className="form-actions">
            <Button variant="outline" onClick={() => onAnswer(false)} autoFocus>
              Keep existing
            </Button>
            <Button variant="destructive" onClick={() => onAnswer(true)}>
              Replace
            </Button>
          </div>
        </>
      )}
    </Modal>
  );
}

/* ---------- Mode, owner and ACL (privileged, through the helper) ---------- */

export function ModeDialog({
  target,
  onClose,
}: {
  target: { path: string; mode: number } | null;
  onClose: () => void;
}) {
  const { confirm } = useActions();
  const [mode, setMode] = useState(0);
  useEffect(() => {
    if (target) setMode(target.mode);
  }, [target]);
  const octal = mode.toString(8).padStart(4, "0");
  return (
    <Modal
      open={target !== null}
      onOpenChange={(open) => !open && onClose()}
      title="Edit permissions"
      description={target ? `/${target.path}` : ""}
    >
      {target && (
        <>
          <div className="permission-grid">
            <span></span>
            <strong>Read</strong>
            <strong>Write</strong>
            <strong>Execute</strong>
            {["Owner", "Group", "Others"].map((role, row) => (
              <div className="permission-row" key={role}>
                <strong>{role}</strong>
                {[2, 1, 0].map((col) => {
                  const bit = 1 << (8 - row * 3 - (2 - col));
                  return (
                    <input
                      aria-label={`${role} ${["Execute", "Write", "Read"][col]}`}
                      key={col}
                      type="checkbox"
                      checked={!!(mode & bit)}
                      disabled={row === 2 && col === 1 && !(mode & bit)}
                      onChange={(e) =>
                        setMode(e.target.checked ? mode | bit : mode & ~bit)
                      }
                    />
                  );
                })}
              </div>
            ))}
          </div>
          <p className="mode-preview">
            <code>{octal}</code>
            <code>{symbolic(octal)}</code>
          </p>
          <Notice>
            Others can never get write access. Ownership is unchanged.
          </Notice>
          <Button
            onClick={() => {
              onClose();
              confirm({
                operation: { operation: "chmod", path: target.path, mode },
                title: "Change file permissions",
                target: target.path,
                consequences: `Set mode to ${octal} (${symbolic(octal)}). This can remove access or expose file content to other accounts.`,
              });
            }}
          >
            Review change
          </Button>
        </>
      )}
    </Modal>
  );
}

export function OwnerDialog({
  target,
  onClose,
}: {
  target: { path: string; uid: number; gid: number } | null;
  onClose: () => void;
}) {
  const { confirm } = useActions();
  const [uid, setUid] = useState(0),
    [gid, setGid] = useState(0);
  useEffect(() => {
    if (!target) return;
    setUid(target.uid);
    setGid(target.gid);
  }, [target]);
  return (
    <Modal
      open={target !== null}
      onOpenChange={(open) => !open && onClose()}
      title="Change owner"
      description={target ? `/${target.path}` : ""}
    >
      {target && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            onClose();
            confirm({
              operation: { operation: "chown", path: target.path, uid, gid },
              title: "Change file ownership",
              target: target.path,
              consequences: `Assign UID ${uid} and GID ${gid}. The helper allows only the API account or existing regular non-privileged UIDs/GIDs.`,
            });
          }}
        >
          <Notice>
            A file owned by someone other than the LinuxPilot service may no
            longer be editable here.
          </Notice>
          <label>
            Owner UID
            <input
              type="number"
              min={1}
              max={65533}
              required
              value={uid}
              onChange={(e) => setUid(Number(e.target.value))}
            />
          </label>
          <label>
            Group GID
            <input
              type="number"
              min={1}
              max={65533}
              required
              value={gid}
              onChange={(e) => setGid(Number(e.target.value))}
            />
          </label>
          <Button>Review change</Button>
        </form>
      )}
    </Modal>
  );
}

export function AclDialog({
  path,
  onClose,
}: {
  path: string | null;
  onClose: () => void;
}) {
  const { confirm } = useActions();
  const [entries, setEntries] = useState<AclEntry[]>([]),
    [subjectType, setSubjectType] = useState<"user" | "group">("user"),
    [subjectName, setSubjectName] = useState("");
  const q = useQuery({
    queryKey: ["file-acl", path],
    queryFn: () =>
      api<{ path: string; entries: AclEntry[] }>(
        `/files/acl?path=${encodeURIComponent(path!)}`,
      ),
    enabled: path !== null,
    retry: false,
  });
  useEffect(() => {
    if (q.data) setEntries(q.data.entries);
  }, [q.data]);
  useEffect(() => setSubjectName(""), [path]);
  return (
    <Modal
      open={path !== null}
      onOpenChange={(open) => !open && onClose()}
      title="Access control list"
      description={
        path
          ? `/${path}: POSIX ACL entries read with getfacl and changed through the privileged helper.`
          : ""
      }
    >
      {path &&
        (q.isPending ? (
          <Loading />
        ) : q.error ? (
          <Failure error={q.error} retry={() => void q.refetch()} />
        ) : (
          <form
            onSubmit={(e) => {
              e.preventDefault();
              const hasNamed = entries.some(
                (entry) =>
                  (entry.subject_type === "user" ||
                    entry.subject_type === "group") &&
                  !!entry.subject,
              );
              const normalized = [...entries];
              if (
                hasNamed &&
                !normalized.some((x) => x.subject_type === "mask")
              )
                normalized.push({
                  subject_type: "mask",
                  subject: null,
                  read: true,
                  write: true,
                  execute: false,
                });
              onClose();
              confirm({
                operation: { operation: "set_acl", path, entries: normalized },
                title: "Update POSIX ACL",
                target: path,
                consequences: `Apply ${normalized.length} POSIX ACL entries via setfacl. Named subjects must be existing non-privileged regular users/groups.`,
              });
            }}
          >
            <div className="permission-grid">
              <span>Subject</span>
              <strong>Read</strong>
              <strong>Write</strong>
              <strong>Execute</strong>
              {entries.map((entry, idx) => {
                const label = entry.subject
                  ? `${entry.subject_type}:${entry.subject}`
                  : entry.subject_type === "other" ||
                      entry.subject_type === "mask"
                    ? entry.subject_type
                    : `owner ${entry.subject_type}`;
                return (
                  <div
                    className="permission-row"
                    key={`${entry.subject_type}:${entry.subject ?? "base"}`}
                  >
                    <strong>
                      {label}
                      {entry.subject && (
                        <>
                          {" "}
                          <button
                            type="button"
                            className="text-button"
                            aria-label={`Remove ACL ${label}`}
                            onClick={() =>
                              setEntries((prev) =>
                                prev.filter((_, i) => i !== idx),
                              )
                            }
                          >
                            ×
                          </button>
                        </>
                      )}
                    </strong>
                    {(["read", "write", "execute"] as const).map((bit) => (
                      <input
                        key={bit}
                        type="checkbox"
                        aria-label={`${label} ${bit}`}
                        checked={entry[bit]}
                        disabled={
                          entry.subject_type === "other" && bit === "write"
                        }
                        onChange={(ev) =>
                          setEntries((prev) =>
                            prev.map((row, i) =>
                              i === idx
                                ? { ...row, [bit]: ev.target.checked }
                                : row,
                            ),
                          )
                        }
                      />
                    ))}
                  </div>
                );
              })}
            </div>
            <div className="row-actions">
              <select
                aria-label="ACL subject type"
                value={subjectType}
                onChange={(e) =>
                  setSubjectType(e.target.value as "user" | "group")
                }
              >
                <option value="user">user</option>
                <option value="group">group</option>
              </select>
              <input
                aria-label="ACL subject name"
                placeholder="regular user or group"
                value={subjectName}
                pattern="[a-z][a-z0-9_\-]{0,31}"
                onChange={(e) => setSubjectName(e.target.value)}
              />
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() => {
                  const clean = subjectName.trim();
                  if (
                    !clean ||
                    entries.some(
                      (x) =>
                        x.subject_type === subjectType && x.subject === clean,
                    )
                  )
                    return;
                  setEntries((prev) => [
                    ...prev,
                    {
                      subject_type: subjectType as AclSubjectType,
                      subject: clean,
                      read: true,
                      write: false,
                      execute: false,
                    },
                  ]);
                  setSubjectName("");
                }}
              >
                Add entry
              </Button>
            </div>
            <Button type="submit">Review ACL change</Button>
          </form>
        ))}
    </Modal>
  );
}

/* ---------- Keyboard reference ---------- */

export const SHORTCUTS: [string, string][] = [
  ["↑ ↓ ← →", "Move the cursor (← and → change folders in Columns)"],
  ["Shift + arrows", "Extend the selection"],
  ["Enter", "Open the folder or file under the cursor"],
  ["Backspace, Alt + ↑", "Go to the parent folder"],
  ["Alt + ← / Alt + →", "Back / forward"],
  ["Home / End", "First / last item"],
  ["Letters", "Jump to the first name that starts with them"],
  ["Ctrl + A", "Select all"],
  ["Escape", "Clear the filter, then the selection"],
  ["Ctrl + F, /", "Filter this folder (fuzzy)"],
  ["Ctrl + L", "Type a location"],
  ["Ctrl + C / X / V", "Copy, cut, paste"],
  ["F2", "Rename"],
  ["Delete", "Delete permanently"],
  ["F7", "New folder"],
  ["Shift + F4", "New text file"],
  ["F5", "Refresh"],
  ["Space", "Show or hide the preview"],
  ["Ctrl + H", "Show or hide hidden files"],
  ["Alt + 1 / 2 / 3", "Columns, Icons, List"],
  ["Shift + F10, Menu", "Open the context menu"],
  ["?, F1", "This list"],
];
export function ShortcutsDialog({
  open,
  onClose,
}: {
  open: boolean;
  onClose: () => void;
}) {
  return (
    <Modal
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title="Keyboard shortcuts"
      description="The file list must have focus. On macOS, Cmd works wherever Ctrl is listed."
    >
      <dl className="fm-shortcuts">
        {SHORTCUTS.map(([keys, action]) => (
          <div key={keys}>
            <dt>
              <kbd>{keys}</kbd>
            </dt>
            <dd>{action}</dd>
          </div>
        ))}
      </dl>
    </Modal>
  );
}

export function describeFolder(path: string) {
  return path === "." ? "the file root" : `/${path}`;
}
