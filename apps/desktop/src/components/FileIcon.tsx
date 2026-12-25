import {
  AppWindow,
  File,
  FileArchive,
  FileCode,
  FileImage,
  FileMusic,
  FileSpreadsheet,
  FileText,
  FileVideoCamera,
  Folder,
  type LucideIcon,
} from "lucide-react";
import type { FileCategory } from "../lib/format";

const ICONS: Record<FileCategory, [LucideIcon, string]> = {
  folder: [Folder, "text-accent"],
  document: [FileText, "text-secondary"],
  spreadsheet: [FileSpreadsheet, "text-success"],
  image: [FileImage, "text-accent"],
  video: [FileVideoCamera, "text-warning"],
  audio: [FileMusic, "text-warning"],
  archive: [FileArchive, "text-secondary"],
  code: [FileCode, "text-secondary"],
  application: [AppWindow, "text-secondary"],
  other: [File, "text-muted"],
};

export function FileIcon({ category }: { category: FileCategory }) {
  const [Icon, color] = ICONS[category];
  return <Icon size={18} strokeWidth={1.75} aria-hidden className={`shrink-0 ${color}`} />;
}
