import { Cloud, CornerUpRight } from "lucide-react";
import { memo } from "react";
import { FileIcon } from "../../components/FileIcon";
import type { Entry } from "../../ipc/types";
import { categoryOf, formatDate, formatSize, typeLabel } from "../../lib/format";
import { Marked } from "./FileRow";
import { RenameInput } from "./RenameInput";
import { Thumbnail } from "./Thumbnail";
import { TILES, type TileMode } from "./tiles";

interface Props {
  id: string;
  index: number;
  column: number;
  entry: Entry | undefined;
  mode: TileMode;
  /** From `thumbnailKey`: the picture to show in place of the icon. */
  picture: string | null;
  selected: boolean;
  active: boolean;
  cut: boolean;
  renaming: boolean;
  /** Text to point out in the name, or null outside of a search. */
  terms: readonly string[] | null;
  /** The folder that takes files dropped on the tile. */
  drop: string | undefined;
  /** A line before the tile keeps copies of different files apart. */
  divided: boolean;
}

/** What the columns of a table would say. */
function describe(entry: Entry): string {
  return [
    entry.name,
    typeLabel(entry),
    entry.size === null ? null : formatSize(entry.size),
    entry.modifiedMs === null ? null : `Modified ${formatDate(entry.modifiedMs)}`,
    entry.folder,
  ]
    .filter(Boolean)
    .join("\n");
}

function Marks({ entry }: { entry: Entry }) {
  return (
    <>
      {entry.link && (
        <CornerUpRight size={12} role="img" aria-label="Link" className="shrink-0 text-muted" />
      )}
      {entry.cloudOnly && (
        <Cloud
          size={12}
          role="img"
          aria-label="Stored online only"
          className="shrink-0 text-muted"
        />
      )}
    </>
  );
}

/** Like a row of the table, it has no handlers of its own. */
export const FileTile = memo(function FileTile(props: Props) {
  const { entry, mode, selected, active, renaming, terms } = props;
  const { image } = TILES[mode];
  const iconSize = Math.round(image * 0.75);
  const small = mode === "small";
  const faded = entry?.hidden || props.cut ? "opacity-60" : "";
  let content = <span className="m-auto text-meta text-muted">Loading…</span>;
  if (entry) {
    const name = terms ? <Marked name={entry.name} terms={terms} /> : entry.name;
    content = small ? (
      <>
        <FileIcon category={categoryOf(entry)} size={image} />
        {renaming ? (
          <RenameInput entry={entry} />
        ) : (
          <span dir="auto" className={`truncate ${faded}`}>
            {name}
          </span>
        )}
        <Marks entry={entry} />
      </>
    ) : (
      <>
        <span
          className={`relative grid shrink-0 place-items-center ${faded}`}
          style={{ width: image, height: image }}
        >
          {props.picture === null ? (
            <FileIcon category={categoryOf(entry)} size={iconSize} />
          ) : (
            <Thumbnail
              picture={props.picture}
              category={categoryOf(entry)}
              size={image}
              iconSize={iconSize}
            />
          )}
          {(entry.link || entry.cloudOnly) && (
            <span className="absolute bottom-0 left-0 flex gap-1 rounded-row bg-raised p-0.5">
              <Marks entry={entry} />
            </span>
          )}
        </span>
        {renaming ? (
          <span className="flex w-full">
            <RenameInput entry={entry} />
          </span>
        ) : (
          <span dir="auto" className={`line-clamp-2 max-w-full break-words ${faded}`}>
            {name}
          </span>
        )}
      </>
    );
  }
  return (
    <div
      role="gridcell"
      id={props.id}
      data-index={props.index}
      data-drop={props.drop}
      aria-colindex={props.column + 1}
      aria-selected={selected}
      title={entry && !renaming ? describe(entry) : undefined}
      className={`flex h-full min-w-0 rounded-row ${
        small ? "items-center gap-2 px-2" : "flex-col items-center gap-1 px-1.5 pt-2 text-center"
      } ${selected ? "bg-selected-inactive group-focus/list:bg-selected" : "hover:bg-hover"} ${
        props.divided ? "border-l border-border-strong" : ""
      } ${active ? "outline-offset-[-1px] outline-focus group-focus-visible/list:outline" : ""}`}
    >
      {content}
    </div>
  );
});
