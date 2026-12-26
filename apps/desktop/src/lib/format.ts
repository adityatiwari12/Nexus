import type { Entry } from "../ipc/types";

const UNITS = ["KB", "MB", "GB", "TB", "PB"];

/** Uses 1024-based units, matching what Windows Explorer displays. */
export function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes.toLocaleString("en-US")} ${bytes === 1 ? "byte" : "bytes"}`;
  let value = bytes / 1024;
  let unit = 0;
  while (Math.round(value * 10) / 10 >= 1024 && unit < UNITS.length - 1) {
    value /= 1024;
    unit++;
  }
  const digits = value < 100 ? 1 : 0;
  return `${value.toLocaleString("en-US", { maximumFractionDigits: digits })} ${UNITS[unit] ?? ""}`;
}

/** As players show it: 0:05, 12:34 or 1:02:03. */
export function formatDuration(ms: number): string {
  const total = Math.max(1, Math.round(ms / 1000));
  const two = (value: number) => String(value).padStart(2, "0");
  const [hours, minutes, seconds] = [
    Math.floor(total / 3600),
    Math.floor(total / 60) % 60,
    two(total % 60),
  ];
  return hours > 0 ? `${String(hours)}:${two(minutes)}:${seconds}` : `${String(minutes)}:${seconds}`;
}

const dateFormat = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

export function formatDate(ms: number | null): string {
  return ms === null ? "Unknown" : dateFormat.format(ms);
}

export type FileCategory =
  | "folder"
  | "pdf"
  | "presentation"
  | "document"
  | "spreadsheet"
  | "image"
  | "video"
  | "audio"
  | "archive"
  | "code"
  | "application"
  | "other";

const KNOWN_TYPES: Record<string, [FileCategory, string]> = {
  pdf: ["pdf", "PDF document"],
  doc: ["document", "Word document"],
  docx: ["document", "Word document"],
  odt: ["document", "OpenDocument text"],
  rtf: ["document", "Rich text"],
  txt: ["document", "Text document"],
  md: ["document", "Markdown document"],
  ppt: ["presentation", "PowerPoint presentation"],
  pptx: ["presentation", "PowerPoint presentation"],
  xls: ["spreadsheet", "Excel workbook"],
  xlsx: ["spreadsheet", "Excel workbook"],
  csv: ["spreadsheet", "CSV file"],
  jpg: ["image", "JPEG image"],
  jpeg: ["image", "JPEG image"],
  png: ["image", "PNG image"],
  gif: ["image", "GIF image"],
  webp: ["image", "WebP image"],
  svg: ["image", "SVG image"],
  bmp: ["image", "Bitmap image"],
  heic: ["image", "HEIC image"],
  heif: ["image", "HEIF image"],
  avif: ["image", "AVIF image"],
  tif: ["image", "TIFF image"],
  tiff: ["image", "TIFF image"],
  ico: ["image", "Icon"],
  psd: ["image", "Photoshop image"],
  raw: ["image", "Raw photo"],
  cr2: ["image", "Raw photo"],
  cr3: ["image", "Raw photo"],
  nef: ["image", "Raw photo"],
  arw: ["image", "Raw photo"],
  dng: ["image", "Raw photo"],
  mp4: ["video", "MP4 video"],
  mkv: ["video", "MKV video"],
  mov: ["video", "QuickTime video"],
  avi: ["video", "AVI video"],
  webm: ["video", "WebM video"],
  wmv: ["video", "Windows Media video"],
  m4v: ["video", "MP4 video"],
  mpg: ["video", "MPEG video"],
  mpeg: ["video", "MPEG video"],
  "3gp": ["video", "3GP video"],
  flv: ["video", "Flash video"],
  m2ts: ["video", "AVCHD video"],
  mp3: ["audio", "MP3 audio"],
  wav: ["audio", "WAV audio"],
  flac: ["audio", "FLAC audio"],
  m4a: ["audio", "M4A audio"],
  zip: ["archive", "ZIP archive"],
  "7z": ["archive", "7-Zip archive"],
  rar: ["archive", "RAR archive"],
  gz: ["archive", "Gzip archive"],
  tar: ["archive", "TAR archive"],
  exe: ["application", "Application"],
  msi: ["application", "Windows Installer package"],
  msix: ["application", "Windows app package"],
  lnk: ["other", "Shortcut"],
  json: ["code", "JSON file"],
  js: ["code", "JavaScript file"],
  ts: ["code", "TypeScript file"],
  tsx: ["code", "TypeScript file"],
  py: ["code", "Python file"],
  rs: ["code", "Rust file"],
  html: ["code", "HTML document"],
  css: ["code", "CSS file"],
};

type Typed = Pick<Entry, "kind" | "extension" | "link">;

function lookup(extension: string) {
  return Object.hasOwn(KNOWN_TYPES, extension) ? KNOWN_TYPES[extension] : undefined;
}

export function categoryOf(entry: Typed): FileCategory {
  return entry.kind === "directory" ? "folder" : (lookup(entry.extension)?.[0] ?? "other");
}

export function typeLabel(entry: Typed): string {
  const base =
    entry.kind === "directory"
      ? "Folder"
      : (lookup(entry.extension)?.[1] ??
        (entry.extension ? `${entry.extension.toUpperCase()} file` : "File"));
  return entry.link ? `${base} link` : base;
}
