import {
  Download,
  FileText,
  HardDrive,
  Image,
  type LucideIcon,
  Monitor,
  Music,
  Network,
  Usb,
  Video,
} from "lucide-react";
import type { KnownFolderKind, Volume } from "../../ipc/types";

export const KNOWN_FOLDERS: Record<KnownFolderKind, { label: string; icon: LucideIcon }> = {
  desktop: { label: "Desktop", icon: Monitor },
  documents: { label: "Documents", icon: FileText },
  downloads: { label: "Downloads", icon: Download },
  pictures: { label: "Pictures", icon: Image },
  music: { label: "Music", icon: Music },
  videos: { label: "Videos", icon: Video },
};

export function volumeIcon(volume: Volume): LucideIcon {
  if (volume.kind === "network") return Network;
  if (volume.kind === "removable") return Usb;
  return HardDrive;
}

export function volumeName(volume: Volume): string {
  const letter = volume.path.replace(/\\$/, "");
  const fallback = { network: "Network drive", removable: "Removable disk", optical: "Disc drive" };
  const label =
    volume.label || (fallback as Partial<Record<string, string>>)[volume.kind] || "Local disk";
  return `${label} (${letter})`;
}
