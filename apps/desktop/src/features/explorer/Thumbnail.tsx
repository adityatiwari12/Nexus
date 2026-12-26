import { useCallback, useContext, useSyncExternalStore } from "react";
import { FileIcon } from "../../components/FileIcon";
import type { FileCategory } from "../../lib/format";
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
  if (!url) return <FileIcon category={category} size={iconSize} />;
  return (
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
}
