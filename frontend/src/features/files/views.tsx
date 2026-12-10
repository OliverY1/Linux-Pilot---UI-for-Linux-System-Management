import {
  useEffect,
  useRef,
  type DragEvent,
  type HTMLAttributes,
  type MouseEvent,
  type Ref,
} from "react";
import { ChevronRight, ArrowDown, ArrowUp } from "lucide-react";
import type { FileEntry, FileScope } from "../../types/api";
import { bytes } from "../../components/common";
import { FileIcon, Highlight } from "./icons";
import type { FuzzyMatch } from "./fuzzy";
import {
  KIND_LABELS,
  fileKind,
  formatDate,
  join,
  symbolic,
  type Sort,
  type SortKey,
} from "./model";
import { useDirectory } from "./store";

export interface Row {
  entry: FileEntry;
  match: FuzzyMatch;
}
/** Attributes of the focusable list that holds the active folder's items. */
export type ListboxProps = HTMLAttributes<HTMLDivElement> & {
  ref: Ref<HTMLDivElement>;
};
/** What every view needs from the file manager for the active folder. */
export interface ViewProps {
  listbox: ListboxProps;
  dir: string;
  rows: Row[];
  selected: Set<string>;
  cursor: string | null;
  /** Folder currently hovered by an internal drag, to highlight it. */
  dropTarget: string | null;
  onPointerSelect: (name: string, event: MouseEvent) => void;
  onOpen: (entry: FileEntry) => void;
  onContextMenu: (event: MouseEvent, name: string | null) => void;
  onDragStart: (event: DragEvent, name: string) => void;
  onDragOverFolder: (event: DragEvent, path: string) => void;
  onDragLeaveFolder: (path: string) => void;
  onDropOnFolder: (event: DragEvent, path: string) => void;
  owner: (uid: number) => string;
}
export function optionId(dir: string, name: string) {
  return `file-${encodeURIComponent(join(dir, name)).replace(/%/g, "_")}`;
}
function useCursorIntoView(dir: string, cursor: string | null) {
  useEffect(() => {
    if (cursor)
      document
        .getElementById(optionId(dir, cursor))
        ?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
  }, [dir, cursor]);
}
function itemProps(p: ViewProps, row: Row) {
  const { entry } = row;
  const path = join(p.dir, entry.name);
  const folderTarget = entry.directory && !entry.symlink;
  return {
    id: optionId(p.dir, entry.name),
    role: "option",
    "aria-selected": p.selected.has(entry.name),
    "aria-label": entry.name,
    "data-cursor": p.cursor === entry.name || undefined,
    "data-drop": (folderTarget && p.dropTarget === path) || undefined,
    draggable: true,
    onMouseDown: (e: MouseEvent) => {
      if (e.button === 0) p.onPointerSelect(entry.name, e);
    },
    onDoubleClick: () => p.onOpen(entry),
    onContextMenu: (e: MouseEvent) => p.onContextMenu(e, entry.name),
    onDragStart: (e: DragEvent) => p.onDragStart(e, entry.name),
    ...(folderTarget
      ? {
          onDragOver: (e: DragEvent) => p.onDragOverFolder(e, path),
          onDragLeave: () => p.onDragLeaveFolder(path),
          onDrop: (e: DragEvent) => p.onDropOnFolder(e, path),
        }
      : {}),
  } as const;
}

export function ListView(
  p: ViewProps & { sort: Sort; onSort: (key: SortKey) => void },
) {
  useCursorIntoView(p.dir, p.cursor);
  const header: [SortKey | null, string][] = [
    ["name", "Name"],
    ["size", "Size"],
    ["kind", "Kind"],
    ["modified", "Modified"],
    [null, "Permissions"],
    [null, "Owner"],
  ];
  return (
    <div className="fm-list">
      <div className="fm-list-header" role="presentation">
        {header.map(([key, label]) =>
          key ? (
            <button
              key={label}
              type="button"
              aria-label={`Sort by ${label.toLowerCase()}`}
              className={p.sort.key === key ? "active" : undefined}
              onClick={() => p.onSort(key)}
            >
              {label}
              {p.sort.key === key &&
                (p.sort.descending ? (
                  <ArrowDown size={12} />
                ) : (
                  <ArrowUp size={12} />
                ))}
            </button>
          ) : (
            <span key={label}>{label}</span>
          ),
        )}
      </div>
      <div className="fm-list-body" {...p.listbox}>
        {p.rows.map((row) => {
          const { entry } = row;
          return (
            <div
              key={entry.name}
              className="fm-item fm-row"
              {...itemProps(p, row)}
            >
              <span className="fm-name">
                <FileIcon entry={entry} />
                <span className="fm-label">
                  <Highlight
                    text={entry.name}
                    positions={row.match.positions}
                  />
                </span>
              </span>
              <span className="fm-dim">
                {entry.directory ? "—" : bytes(entry.size)}
              </span>
              <span className="fm-dim">{KIND_LABELS[fileKind(entry)]}</span>
              <span className="fm-dim">{formatDate(entry.modified)}</span>
              <code className="fm-dim">{symbolic(entry.mode)}</code>
              <span className="fm-dim">{p.owner(entry.uid)}</span>
            </div>
          );
        })}
      </div>
    </div>
  );
}

export function IconsView(p: ViewProps) {
  useCursorIntoView(p.dir, p.cursor);
  return (
    <div className="fm-icons" {...p.listbox}>
      {p.rows.map((row) => (
        <div
          key={row.entry.name}
          className="fm-item fm-tile"
          title={row.entry.name}
          {...itemProps(p, row)}
        >
          <FileIcon entry={row.entry} size={40} />
          <span className="fm-label">
            <Highlight text={row.entry.name} positions={row.match.positions} />
          </span>
        </div>
      ))}
    </div>
  );
}

/**
 * Miller columns, as in Strata: one column per folder from the root to the
 * active folder, plus a peek at the folder under the cursor. Clicking in an
 * earlier column makes that column active.
 */
export function ColumnsView(
  p: ViewProps & {
    scope: FileScope;
    ancestors: string[];
    showHidden: boolean;
    onActivate: (dir: string, name: string) => void;
  },
) {
  const strip = useRef<HTMLDivElement>(null);
  useCursorIntoView(p.dir, p.cursor);
  const cursorEntry = p.rows.find((r) => r.entry.name === p.cursor)?.entry;
  const peek =
    cursorEntry?.directory && !cursorEntry.symlink
      ? join(p.dir, cursorEntry.name)
      : null;
  useEffect(() => {
    const el = strip.current;
    if (el) el.scrollLeft = el.scrollWidth;
  }, [p.dir, peek]);
  const earlier = p.ancestors.slice(0, -1);
  return (
    <div className="fm-columns" ref={strip}>
      {earlier.map((dir, i) => (
        <PassiveColumn
          key={dir}
          dir={dir}
          scope={p.scope}
          open={p.ancestors[i + 1]}
          showHidden={p.showHidden}
          onActivate={p.onActivate}
          onContextMenu={p.onContextMenu}
        />
      ))}
      <div className="fm-column active" {...p.listbox}>
        {p.rows.map((row) => (
          <div
            key={row.entry.name}
            className="fm-item fm-row"
            {...itemProps(p, row)}
          >
            <span className="fm-name">
              <FileIcon entry={row.entry} />
              <span className="fm-label">
                <Highlight
                  text={row.entry.name}
                  positions={row.match.positions}
                />
              </span>
            </span>
            {row.entry.directory && !row.entry.symlink && (
              <ChevronRight size={14} className="fm-chevron" />
            )}
          </div>
        ))}
      </div>
      {peek && (
        <PassiveColumn
          key={`peek:${peek}`}
          dir={peek}
          scope={p.scope}
          showHidden={p.showHidden}
          onActivate={p.onActivate}
          onContextMenu={p.onContextMenu}
          peek
        />
      )}
    </div>
  );
}

function PassiveColumn({
  dir,
  scope,
  open,
  showHidden,
  peek = false,
  onActivate,
  onContextMenu,
}: {
  dir: string;
  scope: FileScope;
  open?: string;
  showHidden: boolean;
  peek?: boolean;
  onActivate: (dir: string, name: string) => void;
  onContextMenu: ViewProps["onContextMenu"];
}) {
  const q = useDirectory(dir, scope);
  const openName = open?.slice(open.lastIndexOf("/") + 1);
  const entries = (q.data?.entries ?? []).filter(
    (e) => showHidden || !e.name.startsWith("."),
  );
  return (
    <div
      className={`fm-column${peek ? " peek" : ""}`}
      role="group"
      aria-label={peek ? `Contents of ${dir}` : `Folder ${dir}`}
      onContextMenu={(e) => {
        if (!peek) onContextMenu(e, null);
      }}
    >
      {q.isPending && <div className="fm-column-note">Loading…</div>}
      {q.error && <div className="fm-column-note">{q.error.message}</div>}
      {q.data && !entries.length && (
        <div className="fm-column-note">Empty folder</div>
      )}
      {entries.map((entry) => (
        <button
          type="button"
          tabIndex={-1}
          key={entry.name}
          className="fm-item fm-row"
          data-open={entry.name === openName || undefined}
          onClick={() => onActivate(dir, entry.name)}
        >
          <span className="fm-name">
            <FileIcon entry={entry} />
            <span className="fm-label">{entry.name}</span>
          </span>
          {entry.directory && !entry.symlink && (
            <ChevronRight size={14} className="fm-chevron" />
          )}
        </button>
      ))}
    </div>
  );
}
