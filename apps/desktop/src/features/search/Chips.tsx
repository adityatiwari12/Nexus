import {
  Calendar,
  Clapperboard,
  EyeOff,
  Folder,
  type LucideIcon,
  MessageSquare,
  Minus,
  Scaling,
  Wrench,
  X,
} from "lucide-react";
import type { ReactNode } from "react";
import { DropdownMenu, dropdownParts as Menu } from "../../components/menu";
import type { Chip } from "../../ipc/types";
import { useExplorer } from "../../state/context";
import { lastName, type Route } from "../../state/explorer";
import { replaceWords } from "./text";

const ICONS: Record<Chip["kind"], LucideIcon> = {
  type: Clapperboard,
  date: Calendar,
  size: Scaling,
  place: Folder,
  source: MessageSquare,
  exclude: Minus,
  tools: Wrench,
  ignored: EyeOff,
};

function Frame(props: { quiet?: boolean; remove: () => void; label: string; children: ReactNode }) {
  return (
    <li
      className={`flex h-6 max-w-full min-w-0 items-center rounded-control border border-border-strong ${
        props.quiet ? "border-dashed text-muted" : "text-primary"
      }`}
    >
      {props.children}
      <button
        type="button"
        aria-label={`Remove ${props.label}`}
        title="Remove"
        onClick={props.remove}
        className="mr-0.5 grid size-5 shrink-0 place-items-center rounded-row text-secondary hover:bg-pressed"
      >
        <X size={11} strokeWidth={2} aria-hidden />
      </button>
    </li>
  );
}

/** Shows how the text was understood. Every change is made to the text. */
export function Chips({ route }: { route: Extract<Route, { kind: "search" }> }) {
  const search = useExplorer((s) => s.search);
  const chips = useExplorer((s) =>
    s.folder?.status === "ready" ? (s.folder.search?.chips ?? null) : null,
  );
  const { text, scope } = route;
  if (!chips?.length && scope === null) return null;
  return (
    <ul
      aria-label="How your search was understood"
      className="flex min-w-0 flex-1 flex-wrap items-center gap-1.5"
    >
      {scope !== null && (
        <Frame label={`limit to ${lastName(scope)}`} remove={() => void search(text, null)}>
          <span title={scope} className="flex min-w-0 items-center gap-1.5 pl-2 text-meta">
            <Folder size={12} aria-hidden className="shrink-0 text-secondary" />
            <span className="truncate">Only in {lastName(scope)}</span>
          </span>
        </Frame>
      )}
      {chips?.map((chip) => {
        const Icon = ICONS[chip.kind];
        const change = (words: string) => void search(replaceWords(text, chip, words), scope);
        return (
          <Frame
            key={`${chip.start} ${chip.label}`}
            quiet={chip.kind === "ignored"}
            label={chip.label}
            remove={() => {
              change("");
            }}
          >
            <DropdownMenu
              align="start"
              trigger={
                <button
                  type="button"
                  title={chip.note ?? "Change how this was understood"}
                  className="flex h-full min-w-0 items-center gap-1.5 rounded-control pr-1 pl-2 text-meta hover:bg-hover"
                >
                  <Icon size={12} aria-hidden className="shrink-0 text-secondary" />
                  <span className="truncate">{chip.label}</span>
                </button>
              }
            >
              {chip.note && (
                <p className="max-w-72 px-2 pt-1 pb-2 text-meta text-secondary">{chip.note}</p>
              )}
              {chip.choices.map((choice) => (
                <Menu.Item
                  key={choice.text}
                  onSelect={() => {
                    change(choice.text);
                  }}
                >
                  {choice.label}
                </Menu.Item>
              ))}
              <Menu.Separator />
              <Menu.Item
                onSelect={() => {
                  change("");
                }}
              >
                Remove
              </Menu.Item>
            </DropdownMenu>
          </Frame>
        );
      })}
    </ul>
  );
}
