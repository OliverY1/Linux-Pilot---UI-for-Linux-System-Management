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
  Upload,
  Copy,
  Pencil,
  Trash2,
  RefreshCw,
  UserCheck,
  Shield,
} from "lucide-react";
import type {
  AclEntry,
  AclSubjectType,
  FileList,
  FileEntry,
} from "../types/api";
import { api, ApiError, mutate } from "../services/api";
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
interface EditorState {
  path: string;
  content: string;
  sha256?: string;
  isNew?: boolean;
}
export function Files({ permissions = false }: { permissions?: boolean }) {
  const [path, setPath] = useState("."),
    [editor, setEditor] = useState<EditorState | null>(null),
    [mkdir, setMkdir] = useState(false),
    [uploadOpen, setUploadOpen] = useState(false),
    [uploadFile, setUploadFile] = useState<File | null>(null),
    [uploadPath, setUploadPath] = useState(""),
    [uploadOverwrite, setUploadOverwrite] = useState(false),
    [uploadConfirm, setUploadConfirm] = useState(false),
    [transfer, setTransfer] = useState<{
      mode: "rename" | "copy";
      from: string;
      to: string;
    } | null>(null),
    [transferConfirm, setTransferConfirm] = useState(false),
    [removeTarget, setRemoveTarget] = useState<string | null>(null),
    [removeConfirm, setRemoveConfirm] = useState(false),
    [name, setName] = useState(""),
    [error, setError] = useState(""),
    [conflict, setConflict] = useState(false),
    [busy, setBusy] = useState(false),
    [confirmWrite, setConfirmWrite] = useState(false),
    [perm, setPerm] = useState<{ path: string; mode: number } | null>(null),
    [ownerTarget, setOwnerTarget] = useState<{
      path: string;
      uid: number;
      gid: number;
    } | null>(null),
    [aclTarget, setAclTarget] = useState<string | null>(null),
    [aclEntries, setAclEntries] = useState<AclEntry[]>([]),
    [aclSubjectType, setAclSubjectType] = useState<"user" | "group">("user"),
    [aclSubjectName, setAclSubjectName] = useState("");
  const aclQuery = useQuery({
    queryKey: ["file-acl", aclTarget],
    queryFn: async () => {
      const res = await api<{ path: string; entries: AclEntry[] }>(
        `/files/acl?path=${encodeURIComponent(aclTarget!)}`,
      );
      setAclEntries(res.entries);
      return res;
    },
    enabled: !!aclTarget,
    retry: false,
  });
  const q = useQuery({
      queryKey: ["files", path],
      queryFn: () => api<FileList>(`/files?path=${encodeURIComponent(path)}`),
    }),
    client = useQueryClient(),
    { notify, confirm } = useActions();
  const write = useAllowed("files.write"),
    chmod = useAllowed("permissions.manage");
  const full = (n: string) => (path === "." ? n : `${path}/${n}`);
  async function loadTextFile(targetPath: string) {
    setError("");
    setConflict(false);
    try {
      const data = await api<{
        path: string;
        content: string;
        sha256?: string;
      }>(`/files/content?path=${encodeURIComponent(targetPath)}`);
      setEditor({
        path: data.path,
        content: data.content,
        sha256: data.sha256,
        isNew: false,
      });
      setConfirmWrite(false);
    } catch (e) {
      setError((e as Error).message);
    }
  }
  async function open(file: FileEntry) {
    if (file.directory) {
      setPath(full(file.name));
      return;
    }
    await loadTextFile(full(file.name));
  }
  async function save(e: FormEvent) {
    e.preventDefault();
    if (!editor || !confirmWrite) return;
    setBusy(true);
    setError("");
    setConflict(false);
    try {
      await mutate(
        "/files/content",
        {
          path: editor.path,
          content: editor.content,
          confirmed: true,
          ...(editor.sha256 ? { expected_sha256: editor.sha256 } : {}),
          ...(editor.isNew ? { create_only: true } : {}),
        },
        "PUT",
      );
      setEditor(null);
      notify("File saved atomically.");
      await client.invalidateQueries({ queryKey: ["files"] });
    } catch (e) {
      if (e instanceof ApiError && e.code === "edit_conflict") {
        setConflict(true);
      }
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
  async function submitUpload(e: FormEvent) {
    e.preventDefault();
    if (!uploadFile || !uploadConfirm) return;
    setBusy(true);
    setError("");
    try {
      const params = new URLSearchParams({
        path: uploadPath,
        confirmed: "true",
        overwrite: String(uploadOverwrite),
      });
      await api(`/files/upload?${params}`, {
        method: "POST",
        headers: { "Content-Type": "application/octet-stream" },
        body: uploadFile,
      });
      setUploadOpen(false);
      setUploadFile(null);
      setUploadPath("");
      setUploadOverwrite(false);
      setUploadConfirm(false);
      notify("File uploaded atomically.");
      await client.invalidateQueries({ queryKey: ["files"] });
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }
  async function submitTransfer(e: FormEvent) {
    e.preventDefault();
    if (!transfer || !transferConfirm) return;
    setBusy(true);
    setError("");
    try {
      await mutate(`/files/${transfer.mode}`, {
        from: transfer.from,
        to: transfer.to,
        confirmed: true,
      });
      const verb = transfer.mode === "rename" ? "moved" : "copied";
      setTransfer(null);
      setTransferConfirm(false);
      notify(`Entry ${verb}.`);
      await client.invalidateQueries({ queryKey: ["files"] });
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }
  async function submitDelete(e: FormEvent) {
    e.preventDefault();
    if (!removeTarget || !removeConfirm) return;
    setBusy(true);
    setError("");
    try {
      await mutate("/files/delete", { path: removeTarget, confirmed: true });
      setRemoveTarget(null);
      setRemoveConfirm(false);
      notify("Entry deleted.");
      await client.invalidateQueries({ queryKey: ["files"] });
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
        directory capabilities. Text editing and uploads are limited to 1 MiB.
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
                setUploadFile(null);
                setUploadPath("");
                setUploadOverwrite(false);
                setUploadConfirm(false);
                setUploadOpen(true);
              }}
            >
              <Upload size={16} />
              Upload
            </Button>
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
                setConflict(false);
                setEditor({
                  path: full("new-file.txt"),
                  content: "",
                  isNew: true,
                });
                setConfirmWrite(false);
              }}
            >
              <Plus size={16} />
              Text file
            </Button>
          </div>
        )}
      </div>
      {error &&
        !editor &&
        !mkdir &&
        !uploadOpen &&
        !transfer &&
        !removeTarget && <Notice kind="error">{error}</Notice>}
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
              <div className="row-actions">
                {!f.directory && !f.symlink && (
                  <a
                    className="btn btn-ghost btn-sm"
                    aria-label={`Download ${f.name}`}
                    title="Download file"
                    href={`/api/v1/files/download?path=${encodeURIComponent(full(f.name))}`}
                  >
                    <Download size={15} />
                  </a>
                )}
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
                {chmod && (
                  <>
                    <Button
                      aria-label={`Change owner for ${f.name}`}
                      title={
                        f.directory
                          ? "Recursive and directory ownership changes are not enabled"
                          : "Change UID/GID ownership"
                      }
                      variant="ghost"
                      size="sm"
                      disabled={f.directory || f.symlink}
                      onClick={() =>
                        setOwnerTarget({
                          path: full(f.name),
                          uid: f.uid,
                          gid: f.gid,
                        })
                      }
                    >
                      <UserCheck size={15} />
                    </Button>
                    <Button
                      aria-label={`Edit ACL for ${f.name}`}
                      title={
                        f.directory
                          ? "Directory ACL changes are not enabled"
                          : "Inspect and edit POSIX ACL"
                      }
                      variant="ghost"
                      size="sm"
                      disabled={f.directory || f.symlink}
                      onClick={() => {
                        setAclEntries([]);
                        setAclSubjectName("");
                        setAclTarget(full(f.name));
                      }}
                    >
                      <Shield size={15} />
                    </Button>
                  </>
                )}
                {write && (
                  <>
                    <Button
                      aria-label={`Rename or move ${f.name}`}
                      title="Rename or move"
                      variant="ghost"
                      size="sm"
                      onClick={() => {
                        setError("");
                        setTransferConfirm(false);
                        setTransfer({
                          mode: "rename",
                          from: full(f.name),
                          to: full(f.name),
                        });
                      }}
                    >
                      <Pencil size={15} />
                    </Button>
                    {!f.directory && !f.symlink && (
                      <Button
                        aria-label={`Copy ${f.name}`}
                        title="Copy file"
                        variant="ghost"
                        size="sm"
                        onClick={() => {
                          setError("");
                          setTransferConfirm(false);
                          setTransfer({
                            mode: "copy",
                            from: full(f.name),
                            to: full(`${f.name}.copy`),
                          });
                        }}
                      >
                        <Copy size={15} />
                      </Button>
                    )}
                    <Button
                      aria-label={`Delete ${f.name}`}
                      title={
                        f.directory ? "Delete empty directory" : "Delete entry"
                      }
                      variant="ghost"
                      size="sm"
                      onClick={() => {
                        setError("");
                        setRemoveConfirm(false);
                        setRemoveTarget(full(f.name));
                      }}
                    >
                      <Trash2 size={15} />
                    </Button>
                  </>
                )}
              </div>
            ),
          },
        ]}
      />
      {permissions && (
        <Notice>
          POSIX ACLs, mode bits, and ownership apply to regular single-link
          files within the managed root. Recursive changes and sudo policies
          remain disabled; root ownership and world-writable modes are
          prohibited.
        </Notice>
      )}
      <Modal
        open={editor !== null}
        onOpenChange={(v) => {
          if (!v && !busy) {
            setEditor(null);
            setError("");
            setConflict(false);
          }
        }}
        title="Text file editor"
        description="Saving replaces the target file atomically with a private file owned by the API user. Concurrent disk edits are detected before overwrite."
      >
        {editor && (
          <form onSubmit={save}>
            {error && <Notice kind="error">{error}</Notice>}
            {conflict && (
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() => void loadTextFile(editor.path)}
              >
                <RefreshCw size={14} />
                Reload from disk
              </Button>
            )}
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
        open={uploadOpen}
        onOpenChange={(v) => {
          if (!v && !busy) setUploadOpen(false);
        }}
        title="Upload file"
        description="Upload a file (up to 1 MiB) atomically into the confined file root."
      >
        <form onSubmit={submitUpload}>
          {error && <Notice kind="error">{error}</Notice>}
          <label>
            Select file
            <input
              type="file"
              required
              onChange={(e) => {
                const picked = e.target.files?.[0] ?? null;
                setUploadFile(picked);
                if (picked && !uploadPath) {
                  setUploadPath(full(picked.name));
                }
              }}
            />
          </label>
          <label>
            Target relative path
            <input
              value={uploadPath}
              required
              onChange={(e) => setUploadPath(e.target.value)}
            />
          </label>
          <label className="checkbox">
            <input
              type="checkbox"
              checked={uploadOverwrite}
              onChange={(e) => setUploadOverwrite(e.target.checked)}
            />
            Overwrite if destination already exists
          </label>
          <label className="checkbox">
            <input
              type="checkbox"
              checked={uploadConfirm}
              onChange={(e) => setUploadConfirm(e.target.checked)}
            />
            I confirm uploading this file into the confined file root.
          </label>
          <div className="form-actions">
            <Button
              type="button"
              variant="outline"
              disabled={busy}
              onClick={() => setUploadOpen(false)}
            >
              Cancel
            </Button>
            <Button disabled={busy || !uploadFile || !uploadConfirm}>
              <Upload size={15} />
              {busy ? "Uploading…" : "Upload file"}
            </Button>
          </div>
        </form>
      </Modal>
      <Modal
        open={transfer !== null}
        onOpenChange={(v) => {
          if (!v && !busy) setTransfer(null);
        }}
        title={transfer?.mode === "rename" ? "Rename or move" : "Copy file"}
        description="Moves and copies stay confined inside the configured file root and never overwrite existing targets."
      >
        {transfer && (
          <form onSubmit={submitTransfer}>
            {error && <Notice kind="error">{error}</Notice>}
            <label>
              Source path
              <input value={transfer.from} readOnly />
            </label>
            <label>
              Destination relative path
              <input
                value={transfer.to}
                required
                onChange={(e) =>
                  setTransfer({ ...transfer, to: e.target.value })
                }
              />
            </label>
            <label className="checkbox">
              <input
                type="checkbox"
                checked={transferConfirm}
                onChange={(e) => setTransferConfirm(e.target.checked)}
              />
              I confirm this file operation.
            </label>
            <div className="form-actions">
              <Button
                type="button"
                variant="outline"
                disabled={busy}
                onClick={() => setTransfer(null)}
              >
                Cancel
              </Button>
              <Button disabled={busy || !transferConfirm}>
                {busy
                  ? "Applying…"
                  : transfer.mode === "rename"
                    ? "Move entry"
                    : "Copy file"}
              </Button>
            </div>
          </form>
        )}
      </Modal>
      <Modal
        open={removeTarget !== null}
        onOpenChange={(v) => {
          if (!v && !busy) setRemoveTarget(null);
        }}
        title="Delete entry"
        description="Deletes a file, symlink, or empty directory inside the file root. Non-empty directories are rejected."
      >
        {removeTarget && (
          <form onSubmit={submitDelete}>
            {error && <Notice kind="error">{error}</Notice>}
            <Notice>
              Target: <code>{removeTarget}</code>
            </Notice>
            <label className="checkbox">
              <input
                type="checkbox"
                checked={removeConfirm}
                onChange={(e) => setRemoveConfirm(e.target.checked)}
              />
              I confirm deleting this entry permanently.
            </label>
            <div className="form-actions">
              <Button
                type="button"
                variant="outline"
                disabled={busy}
                onClick={() => setRemoveTarget(null)}
              >
                Cancel
              </Button>
              <Button variant="destructive" disabled={busy || !removeConfirm}>
                <Trash2 size={15} />
                {busy ? "Deleting…" : "Delete"}
              </Button>
            </div>
          </form>
        )}
      </Modal>
      <Modal
        open={aclTarget !== null}
        onOpenChange={(v) => {
          if (!v) setAclTarget(null);
        }}
        title={aclTarget ? `POSIX ACL: ${aclTarget}` : "POSIX ACL"}
        description="Inspect current POSIX ACL entries via getfacl and apply validated setfacl rules through the privileged helper."
      >
        {aclTarget && (
          <>
            {aclQuery.isPending ? (
              <Loading />
            ) : aclQuery.error ? (
              <Failure
                error={aclQuery.error}
                retry={() => void aclQuery.refetch()}
              />
            ) : (
              <form
                onSubmit={(e) => {
                  e.preventDefault();
                  const target = aclTarget;
                  const hasNamed = aclEntries.some(
                    (entry) =>
                      (entry.subject_type === "user" ||
                        entry.subject_type === "group") &&
                      !!entry.subject,
                  );
                  const normalized = [...aclEntries];
                  if (
                    hasNamed &&
                    !normalized.some((entry) => entry.subject_type === "mask")
                  ) {
                    normalized.push({
                      subject_type: "mask",
                      subject: null,
                      read: true,
                      write: true,
                      execute: false,
                    });
                  }
                  setAclTarget(null);
                  confirm({
                    operation: {
                      operation: "set_acl",
                      path: target,
                      entries: normalized,
                    },
                    title: "Update POSIX ACL",
                    target,
                    consequences: `Apply ${normalized.length} POSIX ACL entries via setfacl. Named subjects must be existing non-privileged regular users/groups.`,
                  });
                }}
              >
                <div className="permission-grid">
                  <span>Subject</span>
                  <strong>Read</strong>
                  <strong>Write</strong>
                  <strong>Execute</strong>
                  {aclEntries.map((entry, idx) => {
                    const label = entry.subject
                      ? `${entry.subject_type}:${entry.subject}`
                      : entry.subject_type === "other"
                        ? "other"
                        : entry.subject_type === "mask"
                          ? "mask"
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
                                  setAclEntries((prev) =>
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
                              setAclEntries((prev) =>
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
                    value={aclSubjectType}
                    onChange={(e) =>
                      setAclSubjectType(e.target.value as "user" | "group")
                    }
                  >
                    <option value="user">user</option>
                    <option value="group">group</option>
                  </select>
                  <input
                    aria-label="ACL subject name"
                    placeholder="regular user or group"
                    value={aclSubjectName}
                    pattern="[a-z][a-z0-9_\-]{0,31}"
                    onChange={(e) => setAclSubjectName(e.target.value)}
                  />
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    onClick={() => {
                      const clean = aclSubjectName.trim();
                      if (!clean) return;
                      if (
                        aclEntries.some(
                          (e) =>
                            e.subject_type === aclSubjectType &&
                            e.subject === clean,
                        )
                      ) {
                        return;
                      }
                      const next: AclEntry = {
                        subject_type: aclSubjectType as AclSubjectType,
                        subject: clean,
                        read: true,
                        write: false,
                        execute: false,
                      };
                      setAclEntries((prev) => [...prev, next]);
                      setAclSubjectName("");
                    }}
                  >
                    Add entry
                  </Button>
                </div>
                <Button type="submit">Review ACL change</Button>
              </form>
            )}
          </>
        )}
      </Modal>
      <Modal
        open={ownerTarget !== null}
        onOpenChange={(v) => {
          if (!v) setOwnerTarget(null);
        }}
        title="Change file ownership"
        description={ownerTarget?.path ?? "File ownership"}
      >
        {ownerTarget && (
          <form
            onSubmit={(e) => {
              e.preventDefault();
              const target = ownerTarget;
              setOwnerTarget(null);
              confirm({
                operation: {
                  operation: "chown",
                  path: target.path,
                  uid: target.uid,
                  gid: target.gid,
                },
                title: "Change file ownership",
                target: target.path,
                consequences: `Assign UID ${target.uid} and GID ${target.gid}. The helper allows only the API account or existing regular non-privileged UIDs/GIDs.`,
              });
            }}
          >
            <Notice>
              Changing ownership away from the API service identity can prevent
              later browser text edits.
            </Notice>
            <label>
              Owner UID
              <input
                type="number"
                min={1}
                max={65533}
                required
                value={ownerTarget.uid}
                onChange={(e) =>
                  setOwnerTarget({
                    ...ownerTarget,
                    uid: Number(e.target.value),
                  })
                }
              />
            </label>
            <label>
              Group GID
              <input
                type="number"
                min={1}
                max={65533}
                required
                value={ownerTarget.gid}
                onChange={(e) =>
                  setOwnerTarget({
                    ...ownerTarget,
                    gid: Number(e.target.value),
                  })
                }
              />
            </label>
            <Button>Review change</Button>
          </form>
        )}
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
