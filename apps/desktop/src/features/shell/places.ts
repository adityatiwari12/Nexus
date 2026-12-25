import {
  Disc,
  Download,
  FileText,
  HardDrive,
  Image,
  type LucideIcon,
  MemoryStick,
  Monitor,
  Music,
  Network,
  Usb,
  Video,
} from "lucide-react";
import type { KnownFolderKind, Volume, VolumeKind } from "../../ipc/types";

export const KNOWN_FOLDERS: Record<KnownFolderKind, { label: string; icon: LucideIcon }> = {
  desktop: { label: "Desktop", icon: Monitor },
  documents: { label: "Documents", icon: FileText },
  downloads: { label: "Downloads", icon: Download },
  pictures: { label: "Pictures", icon: Image },
  music: { label: "Music", icon: Music },
  videos: { label: "Videos", icon: Video },
};

export const VOLUME_ICONS: Record<VolumeKind, LucideIcon> = {
  fixed: HardDrive,
  removable: Usb,
  network: Network,
  optical: Disc,
  ram: MemoryStick,
  unknown: HardDrive,
};

export function volumeName(volume: Volume): string {
  const letter = volume.path.replace(/\\$/, "");
  const fallback = { network: "Network drive", removable: "Removable disk", optical: "Disc drive" };
  const label =
    volume.label || (fallback as Partial<Record<string, string>>)[volume.kind] || "Local disk";
  return `${label} (${letter})`;
}
