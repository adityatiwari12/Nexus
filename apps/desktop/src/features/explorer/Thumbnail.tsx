import { Play } from "lucide-react";
import { useCallback, useContext, useSyncExternalStore } from "react";
import { FileIcon } from "../../components/FileIcon";
import { type FileCategory, formatDuration } from "../../lib/format";
import { ThumbnailsContext } from "../../state/context";

interface Props {
  /** From `thumbnailKey`. */
  picture: string;
  category: FileCategory;
  /** The longest side of the picture. */
  size: number;
  /** Of the icon that is shown until there is a picture, or if there is none. */
  iconSize: number;
}

export function Thumbnail({ picture, category, size, iconSize }: Props) {
  const store = useContext(ThumbnailsContext);
  const subscribe = useCallback(
    (notify: () => void) => store.subscribe(picture, notify),
    [store, picture],
  );
  const url = useSyncExternalStore(subscribe, () => store.url(picture));
  const duration = useSyncExternalStore(subscribe, () => store.duration(picture));
  if (!url) return <FileIcon category={category} size={iconSize} />;
  const image = (
    <img
      src={url}
      alt=""
      decoding="async"
      draggable={false}
      onError={() => {
        store.put(picture, { kind: "none" });
      }}
      className="rounded-row"
      style={{ maxWidth: size, maxHeight: size }}
    />
  );
  if (category !== "video") return image;
  return (
    <span className="relative">
      {image}
      <span
        dir="ltr"
        className="absolute right-1 bottom-1 flex items-center gap-1 rounded-row bg-badge px-1 py-0.5 text-meta leading-none text-badge-text tabular-nums"
      >
        <Play size={8} fill="currentColor" aria-hidden />
        {duration ? (
          <span>
            <span className="sr-only">Length </span>
            {formatDuration(duration)}
          </span>
        ) : null}
      </span>
    </span>
  );
}
