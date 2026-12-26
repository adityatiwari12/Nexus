import { Cpu, type LucideIcon, MemoryStick } from "lucide-react";
import { useContext, useSyncExternalStore } from "react";
import { formatSize } from "../../lib/format";
import { UsageContext } from "../../state/context";
import { HISTORY, memoryShare } from "../../state/usage";
import { Section } from "./Section";

/** The last minute, from 0 to 100 percent. The newest value is on the right. */
function Graph({ values }: { values: readonly number[] }) {
  const start = HISTORY - values.length;
  const points = values.map((value, index) => `${String(start + index)},${(100 - value).toFixed(1)}`);
  const end = String(HISTORY - 1);
  return (
    <svg
      viewBox={`0 0 ${end} 100`}
      preserveAspectRatio="none"
      aria-hidden
      className="h-7 w-full rounded-row bg-field text-accent"
    >
      {values.length > 1 && (
        <>
          <polygon
            points={`${String(start)},100 ${points.join(" ")} ${end},100`}
            fill="currentColor"
            opacity=".16"
          />
          <polyline
            points={points.join(" ")}
            fill="none"
            stroke="currentColor"
            strokeWidth="1.5"
            strokeLinejoin="round"
            vectorEffect="non-scaling-stroke"
          />
        </>
      )}
    </svg>
  );
}

function percent(value: number): string {
  return `${value.toFixed(value < 9.95 ? 1 : 0)}%`;
}

interface MeterProps {
  icon: LucideIcon;
  name: string;
  /** The part of Nexus. */
  own: string;
  value: string;
  detail?: string;
  history: readonly number[];
}

function Meter({ icon: Icon, name, own, value, detail, history }: MeterProps) {
  return (
    <div
      role="group"
      aria-label={name}
      className="grid h-13 grid-cols-[20px_minmax(120px,1fr)_minmax(80px,220px)_170px] items-center gap-3 px-3"
    >
      <Icon size={18} strokeWidth={1.5} aria-hidden className="text-secondary" />
      <span className="min-w-0">
        <span className="block truncate">{name}</span>
        <span className="block truncate text-meta text-muted">Nexus: {own}</span>
      </span>
      <Graph values={history} />
      <span className="text-right">
        <span className="block tabular-nums">{value}</span>
        {detail && <span className="block text-meta text-secondary">{detail}</span>}
      </span>
    </div>
  );
}

/** How busy the computer is, and how much of that is Nexus. */
export function System() {
  const store = useContext(UsageContext);
  if (!store) throw new Error("UsageContext is missing");
  const { latest, processor, memory, failed } = useSyncExternalStore(store.subscribe, store.read);
  const waiting = failed ? "Not available" : "Measuring…";
  const share = (value: number | null | undefined, format: (value: number) => string) =>
    value === null || value === undefined ? waiting : format(value);
  return (
    <Section title="System">
      <Meter
        icon={Cpu}
        name="Processor"
        own={share(latest?.nexusProcessor, percent)}
        value={share(latest?.processor, (value) => `${String(Math.round(value))}%`)}
        history={processor}
      />
      <Meter
        icon={MemoryStick}
        name="Memory"
        own={latest && latest.nexusMemory === null ? "Not available" : share(latest?.nexusMemory, formatSize)}
        value={latest ? `${String(Math.round(memoryShare(latest)))}%` : waiting}
        detail={latest ? `${formatSize(latest.memoryUsed)} of ${formatSize(latest.memoryTotal)}` : undefined}
        history={memory}
      />
    </Section>
  );
}
