import {
  File,
  FileArchive,
  FileAudio,
  FileCode,
  FileImage,
  FileText,
  FileVideo,
  Folder,
  Link2,
  SquareTerminal,
  type LucideProps,
} from "lucide-react";
import type { ComponentType, ReactNode } from "react";
import type { FileEntry } from "../../types/api";
import { fileKind, type FileKind } from "./model";

const ICONS: Record<FileKind, ComponentType<LucideProps>> = {
  folder: Folder,
  symlink: Link2,
  image: FileImage,
  text: FileText,
  code: FileCode,
  archive: FileArchive,
  audio: FileAudio,
  video: FileVideo,
  pdf: FileText,
  executable: SquareTerminal,
  file: File,
};

export function FileIcon({
  entry,
  size = 18,
}: {
  entry: FileEntry;
  size?: number;
}) {
  const kind = fileKind(entry);
  const Icon = ICONS[kind];
  return (
    <span className={`file-icon kind-${kind}`} aria-hidden="true">
      <Icon size={size} strokeWidth={1.6} />
    </span>
  );
}

/** The name with fuzzy-matched characters marked. */
export function Highlight({
  text,
  positions,
}: {
  text: string;
  positions: number[];
}) {
  if (!positions.length) return <>{text}</>;
  const marked = new Set(positions);
  const parts: ReactNode[] = [];
  let run = "",
    inMatch = false;
  const flush = (key: number) => {
    if (!run) return;
    parts.push(inMatch ? <mark key={key}>{run}</mark> : run);
    run = "";
  };
  // UTF-16 indices, matching the matcher's string indexing.
  text.split("").forEach((ch, i) => {
    const match = marked.has(i);
    if (match !== inMatch) {
      flush(i);
      inMatch = match;
    }
    run += ch;
  });
  flush(text.length);
  return <>{parts}</>;
}
