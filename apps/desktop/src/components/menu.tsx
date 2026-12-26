import { Check, ChevronRight } from "lucide-react";
import { ContextMenu as Context, DropdownMenu as Dropdown } from "radix-ui";
import type { ComponentProps, ReactNode } from "react";

const PANEL =
  "z-50 min-w-48 rounded-panel border border-border-strong bg-raised p-1 text-primary shadow-menu outline-none max-h-[min(480px,calc(100vh-16px))] overflow-y-auto";
const ITEM =
  "relative flex h-(--menu-item-height) items-center gap-2 rounded-control pr-3 pl-7 outline-none data-[highlighted]:bg-pressed data-[disabled]:opacity-40";

function Shortcut({ children }: { children: string }) {
  return <span className="ml-auto pl-6 text-meta text-muted">{children}</span>;
}

/** The two Radix menus share an item API; everything visual lives here. */
type Kit = typeof Dropdown | typeof Context;

function build(Menu: Kit) {
  const Primitive = Menu as typeof Dropdown;
  const indicator = (
    <Primitive.ItemIndicator className="absolute left-2 text-accent">
      <Check size={14} strokeWidth={2.25} aria-hidden />
    </Primitive.ItemIndicator>
  );
  return {
    Item: ({
      shortcut,
      children,
      ...rest
    }: ComponentProps<typeof Dropdown.Item> & { shortcut?: string }) => (
      <Primitive.Item className={ITEM} {...rest}>
        {children}
        {shortcut && <Shortcut>{shortcut}</Shortcut>}
      </Primitive.Item>
    ),
    Checkbox: ({ children, ...rest }: ComponentProps<typeof Dropdown.CheckboxItem>) => (
      <Primitive.CheckboxItem className={ITEM} {...rest}>
        {indicator}
        {children}
      </Primitive.CheckboxItem>
    ),
    /** A titled set of exclusive choices. */
    Choices: <T extends string>(props: {
      title: string;
      value: T;
      options: readonly { value: T; label: string; shortcut?: string }[];
      onChange: (value: T) => void;
    }) => (
      <Primitive.RadioGroup
        aria-label={props.title}
        value={props.value}
        onValueChange={(value) => {
          const option = props.options.find((candidate) => candidate.value === value);
          if (option) props.onChange(option.value);
        }}
      >
        <Primitive.Label className="px-2 pt-1.5 pb-1 text-meta text-muted">
          {props.title}
        </Primitive.Label>
        {props.options.map(({ value, label, shortcut }) => (
          <Primitive.RadioItem key={value} value={value} className={ITEM}>
            {indicator}
            {label}
            {shortcut && <Shortcut>{shortcut}</Shortcut>}
          </Primitive.RadioItem>
        ))}
      </Primitive.RadioGroup>
    ),
    Submenu: ({ title, children }: { title: string; children: ReactNode }) => (
      <Primitive.Sub>
        <Primitive.SubTrigger className={`${ITEM} data-[state=open]:bg-pressed`}>
          {title}
          <ChevronRight size={14} aria-hidden className="ml-auto text-muted" />
        </Primitive.SubTrigger>
        <Primitive.Portal>
          <Primitive.SubContent collisionPadding={8} className={PANEL}>
            {children}
          </Primitive.SubContent>
        </Primitive.Portal>
      </Primitive.Sub>
    ),
    Separator: () => <Primitive.Separator className="mx-1 my-1 h-px bg-border-strong" />,
  };
}

export type MenuParts = ReturnType<typeof build>;
export const dropdownParts = build(Dropdown);
export const contextParts = build(Context);

/** Non-modal: the page keeps its scroll position and injects no styles. */
export function DropdownMenu(props: {
  trigger: ReactNode;
  children: ReactNode;
  side?: "top" | "bottom";
  align?: "start" | "end";
}) {
  return (
    <Dropdown.Root modal={false}>
      <Dropdown.Trigger asChild>{props.trigger}</Dropdown.Trigger>
      <Dropdown.Portal>
        <Dropdown.Content
          side={props.side ?? "bottom"}
          align={props.align ?? "end"}
          sideOffset={4}
          collisionPadding={8}
          className={PANEL}
        >
          {props.children}
        </Dropdown.Content>
      </Dropdown.Portal>
    </Dropdown.Root>
  );
}

export function ContextMenu({ trigger, children }: { trigger: ReactNode; children: ReactNode }) {
  return (
    <Context.Root modal={false}>
      <Context.Trigger asChild>{trigger}</Context.Trigger>
      <Context.Portal>
        <Context.Content collisionPadding={8} className={PANEL}>
          {children}
        </Context.Content>
      </Context.Portal>
    </Context.Root>
  );
}
