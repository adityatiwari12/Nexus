import { type PointerEvent, useRef } from "react";

interface Props {
  label: string;
  value: number;
  min: number;
  max: number;
  /** Called for every movement; should not render React components. */
  onPreview: (value: number) => void;
  onCommit: (value: number) => void;
  onReset: () => void;
  className?: string;
}

export function ResizeHandle(props: Props) {
  const { label, value, min, max, onPreview, onCommit, onReset, className = "" } = props;
  const drag = useRef<{ startX: number; startValue: number; current: number } | null>(null);
  const clamp = (next: number) => Math.round(Math.min(max, Math.max(min, next)));

  function finish(event: PointerEvent) {
    if (!drag.current) return;
    const { current } = drag.current;
    drag.current = null;
    event.currentTarget.releasePointerCapture(event.pointerId);
    if (current !== value) onCommit(current);
  }

  return (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-valuenow={value}
      aria-valuemin={min}
      aria-valuemax={max}
      tabIndex={0}
      title="Drag to resize. Double-click to reset."
      onPointerDown={(event) => {
        if (event.button !== 0) return;
        event.preventDefault();
        event.currentTarget.setPointerCapture(event.pointerId);
        drag.current = { startX: event.clientX, startValue: value, current: value };
      }}
      onPointerMove={(event) => {
        if (!drag.current) return;
        drag.current.current = clamp(drag.current.startValue + event.clientX - drag.current.startX);
        onPreview(drag.current.current);
      }}
      onPointerUp={finish}
      onPointerCancel={finish}
      onDoubleClick={onReset}
      onKeyDown={(event) => {
        const step = { ArrowLeft: -10, ArrowRight: 10 }[event.key];
        if (step === undefined || event.altKey) return;
        event.preventDefault();
        event.stopPropagation();
        onCommit(clamp(value + step));
      }}
      className={`group/handle absolute inset-y-0 z-10 flex w-2 cursor-col-resize justify-center ${className}`}
    >
      <span className="w-px group-hover/handle:bg-border-strong group-active/handle:w-0.5 group-active/handle:bg-accent" />
    </div>
  );
}
