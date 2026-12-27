import { type ReactNode, useEffect, useId, useState } from "react";
import { Dialog } from "../../components/Dialog";
import { toNexusError } from "../../ipc/client";
import { useApi } from "../../state/context";
import { type ThemePreference, usePreferences } from "../../state/preferences";

const THEMES: { value: ThemePreference; label: string }[] = [
  { value: "system", label: "Match Windows" },
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
];

function Section({ title, children }: { title: string; children: ReactNode }) {
  const id = useId();
  return (
    <section aria-labelledby={id} className="mt-5 first:mt-2">
      <h3 id={id} className="mb-2 font-semibold text-primary">
        {title}
      </h3>
      {children}
    </section>
  );
}

function ThemeChoice() {
  const theme = usePreferences((s) => s.theme);
  const setTheme = usePreferences((s) => s.setTheme);
  const name = useId();
  return (
    <div role="radiogroup" aria-label="Theme" className="flex gap-1 rounded-control bg-field p-1">
      {THEMES.map(({ value, label }) => (
        <label
          key={value}
          className="flex h-7 flex-1 items-center justify-center rounded-row text-secondary hover:text-primary has-checked:bg-accent-solid has-checked:font-semibold has-checked:text-accent-solid-text has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-focus"
        >
          <input
            type="radio"
            name={name}
            value={value}
            checked={theme === value}
            onChange={() => {
              setTheme(value);
            }}
            className="sr-only"
          />
          {label}
        </label>
      ))}
    </div>
  );
}

/** Unknown until Windows answered. */
function FolderSwitch() {
  const api = useApi();
  const [on, setOn] = useState<boolean | null>(null);
  const [changing, setChanging] = useState(false);
  const [problem, setProblem] = useState("");
  const id = useId();
  useEffect(() => {
    let gone = false;
    api.opensFolders().then(
      (known) => {
        if (!gone) setOn(known);
      },
      (error: unknown) => {
        if (!gone) setProblem(toNexusError(error).message);
      },
    );
    return () => {
      gone = true;
    };
  }, [api]);

  async function change(next: boolean) {
    setChanging(true);
    setProblem("");
    try {
      setOn(await api.openFolders(next));
    } catch (error) {
      setProblem(toNexusError(error).message);
    }
    setChanging(false);
  }

  return (
    <>
      <div className="flex items-start gap-4">
        <div className="min-w-0 flex-1">
          <p id={`${id}-name`} className="text-primary">
            Use Nexus to open folders
          </p>
          <p id={`${id}-about`} className="mt-0.5 text-meta">
            Folders you double-click on the desktop open in Nexus, and so do those most programs
            open. Win+E does too, but recent versions of Windows 11 keep it for File Explorer.
          </p>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={on ?? false}
          aria-labelledby={`${id}-name`}
          aria-describedby={`${id}-about`}
          disabled={on === null || changing}
          onClick={() => void change(!on)}
          className={`mt-0.5 h-5 w-9 shrink-0 rounded-full border p-0.5 disabled:opacity-60 focus-visible:outline-offset-2 ${
            on ? "border-accent-solid bg-accent-solid" : "border-muted bg-field"
          }`}
        >
          <span
            className={`block size-3.5 rounded-full transition-transform ${
              on ? "translate-x-4 bg-accent-solid-text" : "bg-muted"
            }`}
          />
        </button>
      </div>
      {problem && (
        <p role="alert" className="mt-2 text-danger">
          {problem}
        </p>
      )}
    </>
  );
}

export function SettingsDialog({ close }: { close: () => void }) {
  return (
    <Dialog
      title="Settings"
      onClose={close}
      actions={
        <button type="button" onClick={close} className="button-primary">
          Done
        </button>
      }
    >
      <Section title="Theme">
        <ThemeChoice />
      </Section>
      <Section title="Windows">
        <FolderSwitch />
      </Section>
    </Dialog>
  );
}
