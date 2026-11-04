import { useState, type FormEvent } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Folder,
  FileText,
  ArrowUp,
  Plus,
  Save,
  Download,
  KeyRound,
  Link,
} from "lucide-react";
import type { FileList, FileEntry } from "../types/api";
import { api, mutate } from "../services/api";
import { useAllowed } from "../app/context";
import { useActions, Modal } from "../components/dialog";
import { Button } from "../components/ui/button";
import {
  DataTable,
  Loading,
  Failure,
  Notice,
  bytes,
} from "../components/common";
export function symbolic(mode: string) {
  const n = parseInt(mode, 8);
  return [8, 7, 6, 5, 4, 3, 2, 1, 0]
    .map((bit, i) => (n & (1 << bit) ? "rwx"[i % 3] : "-"))
    .join("");
}
export function Files({ permissions = false }: { permissions?: boolean }) {
  const [path, setPath] = useState("."),
    [editor, setEditor] = useState<{ path: string; content: string } | null>(
      null,
    ),
    [mkdir, setMkdir] = useState(false),
    [name, setName] = useState(""),
    [error, setError] = useState(""),
    [busy, setBusy] = useState(false),
    [confirmWrite, setConfirmWrite] = useState(false),
    [perm, setPerm] = useState<{ path: string; mode: number } | null>(null);
  const q = useQuery({
      queryKey: ["files", path],
      queryFn: () => api<FileList>(`/files?path=${encodeURIComponent(path)}`),
    }),
    client = useQueryClient(),
    { notify, confirm } = useActions();
  const write = useAllowed("files.write"),
    chmod = useAllowed("permissions.manage");
  const full = (n: string) => (path === "." ? n : `${path}/${n}`);
  async function open(file: FileEntry) {
    if (file.directory) {
      setPath(full(file.name));
      return;
    }
    setError("");
    try {
      setEditor(
        await api<{ path: string; content: string }>(
          `/files/content?path=${encodeURIComponent(full(file.name))}`,
        ),
      );
      setConfirmWrite(false);
    } catch (e) {
      setError((e as Error).message);
    }
  }
  async function save(e: FormEvent) {
    e.preventDefault();
    if (!editor || !confirmWrite) return;
    setBusy(true);
    setError("");
    try {
      await mutate("/files/content", { ...editor, confirmed: true }, "PUT");
      setEditor(null);
      notify("File saved atomically.");
      await client.invalidateQueries({ queryKey: ["files"] });
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }
  async function createDir(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError("");
    try {
      await mutate("/files/directory", { path: full(name) });
      setMkdir(false);
      setName("");
      notify("Directory created.");
      await q.refetch();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }
  function download() {
    if (!editor) return;
    const url = URL.createObjectURL(
      new Blob([editor.content], { type: "text/plain;charset=utf-8" }),
    );
    const a = document.createElement("a");
    a.href = url;
    a.download = editor.path.split("/").pop() ?? "file.txt";
    a.click();
    URL.revokeObjectURL(url);
  }
  if (q.isPending) return <Loading />;
  if (q.error) return <Failure error={q.error} />;
  return (
    <>
      <Notice>
        Access is confined to <code>{q.data.root}</code>. Paths resolve through
        directory capabilities. Text editing is limited to regular UTF-8 files
        up to 1 MiB.
      </Notice>
      <div className="section-toolbar">
        <div className="path-bar">
          <Button
            aria-label="Parent directory"
            variant="ghost"
            size="sm"
            disabled={path === "."}
            onClick={() =>
              setPath(
                path.includes("/") ? path.slice(0, path.lastIndexOf("/")) : ".",
              )
            }
          >
            <ArrowUp size={16} />
          </Button>
          <Folder size={16} />
          <code>/{path === "." ? "" : path}</code>
        </div>
        {write && (
          <div className="row-actions">
            <Button
              variant="outline"
              onClick={() => {
                setError("");
                setMkdir(true);
              }}
            >
              <Plus size={16} />
              Directory
            </Button>
            <Button
              onClick={() => {
                setError("");
                setEditor({ path: full("new-file.txt"), content: "" });
                setConfirmWrite(false);
              }}
            >
              <Plus size={16} />
              Text file
            </Button>
          </div>
        )}
      </div>
      {error && !editor && !mkdir && <Notice kind="error">{error}</Notice>}
      {q.data.truncated && (
        <Notice>
          Directory listing is limited to the first 2,000 entries.
        </Notice>
      )}
      <DataTable
        rows={q.data.entries}
        label="files"
        columns={[
          {
            key: "name",
            label: "Name",
            render: (f) => (
              <button className="file-link" onClick={() => void open(f)}>
                {f.directory ? (
                  <Folder size={18} />
                ) : f.symlink ? (
                  <Link size={18} />
                ) : (
                  <FileText size={18} />
                )}
                <strong>{f.name}</strong>
              </button>
            ),
          },
          {
            key: "size",
            label: "Size",
            value: (f) => f.size,
            render: (f) => (f.directory ? "—" : bytes(f.size)),
          },
          {
            key: "mode",
            label: "Permissions",
            render: (f) => (
              <code>
                {f.mode} <span className="muted">{symbolic(f.mode)}</span>
              </code>
            ),
          },
          { key: "uid", label: "UID", value: (f) => f.uid },
          { key: "gid", label: "GID", value: (f) => f.gid },
          {
            key: "actions",
            label: "Actions",
            render: (f) => (
              <Button
                aria-label={`Edit permissions for ${f.name}`}
                title={
                  f.directory
                    ? "Recursive and directory mode changes are not enabled"
                    : "Edit permission bits"
                }
                variant="ghost"
                size="sm"
                disabled={!chmod || f.directory || f.symlink}
                onClick={() =>
                  setPerm({
                    path: full(f.name),
                    mode: parseInt(f.mode, 8) & 0o777,
                  })
                }
              >
                <KeyRound size={15} />
              </Button>
            ),
          },
        ]}
      />
      {permissions && (
        <Notice>
          Ownership, POSIX ACL changes, recursive changes, and sudo policies are
          not yet implemented. The helper prohibits setuid, setgid, and
          world-writable modes.
        </Notice>
      )}
      <Modal
        open={editor !== null}
        onOpenChange={(v) => {
          if (!v && !busy) {
            setEditor(null);
            setError("");
          }
        }}
        title="Text file editor"
        description="Saving replaces the target file atomically with a private file owned by the API user. Previous ownership and mode are not preserved."
      >
        {editor && (
          <form onSubmit={save}>
            {error && <Notice kind="error">{error}</Notice>}
            <label>
              Relative path
              <input
                value={editor.path}
                readOnly={!write}
                required
                onChange={(e) => setEditor({ ...editor, path: e.target.value })}
              />
            </label>
            <label>
              Contents
              <textarea
                spellCheck={false}
                rows={14}
                value={editor.content}
                readOnly={!write}
                onChange={(e) =>
                  setEditor({ ...editor, content: e.target.value })
                }
              />
            </label>
            {write && (
              <label className="checkbox">
                <input
                  type="checkbox"
                  checked={confirmWrite}
                  onChange={(e) => setConfirmWrite(e.target.checked)}
                />
                I confirm replacing this file. There is no automatic rollback.
              </label>
            )}
            <div className="form-actions">
              <Button type="button" variant="outline" onClick={download}>
                <Download size={16} />
                Download text
              </Button>
              {write && (
                <Button disabled={busy || !confirmWrite}>
                  <Save size={16} />
                  {busy ? "Saving…" : "Save file"}
                </Button>
              )}
            </div>
          </form>
        )}
      </Modal>
      <Modal
        open={mkdir}
        onOpenChange={setMkdir}
        title="Create directory"
        description={`Create a directory inside /${path === "." ? "" : path}.`}
      >
        <form onSubmit={createDir}>
          {error && <Notice kind="error">{error}</Notice>}
          <label>
            Directory name
            <input
              value={name}
              pattern="[^/]+"
              required
              onChange={(e) => setName(e.target.value)}
            />
          </label>
          <Button disabled={busy}>Create directory</Button>
        </form>
      </Modal>
      <Modal
        open={!!perm}
        onOpenChange={(v) => {
          if (!v) setPerm(null);
        }}
        title="Edit permission bits"
        description={perm?.path ?? "File permissions"}
      >
        {perm && (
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
                        checked={!!(perm.mode & bit)}
                        disabled={row === 2 && col === 1 && !(perm.mode & bit)}
                        onChange={(e) =>
                          setPerm({
                            ...perm,
                            mode: e.target.checked
                              ? perm.mode | bit
                              : perm.mode & ~bit,
                          })
                        }
                      />
                    );
                  })}
                </div>
              ))}
            </div>
            <p className="mode-preview">
              <code>{perm.mode.toString(8).padStart(4, "0")}</code>
              <code>{symbolic(perm.mode.toString(8))}</code>
            </p>
            <Notice>
              This replaces the file access bits. Ownership is unchanged. Group
              and other access may increase or decrease according to the checked
              bits.
            </Notice>
            <Button
              onClick={() => {
                const p = perm;
                setPerm(null);
                confirm({
                  operation: { operation: "chmod", path: p.path, mode: p.mode },
                  title: "Change file permissions",
                  target: p.path,
                  consequences: `Set mode to ${p.mode.toString(8).padStart(4, "0")} (${symbolic(p.mode.toString(8))}). This can remove access or expose file content to other accounts.`,
                });
              }}
            >
              Review change
            </Button>
          </>
        )}
      </Modal>
    </>
  );
}
