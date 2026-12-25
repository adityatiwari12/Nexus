import { useId } from "react";
import { useDownloads } from "../../state/context";

/** Apps that are worth offering before any file from them was seen. */
const COMMON = ["ChatGPT", "Claude", "Gemini", "WhatsApp", "Gmail", "GitHub", "Google Drive"];

interface Props {
  label: string;
  placeholder: string;
  value: string;
  onChange: (value: string) => void;
}

/** Free text, because every site can be a source. */
export function SourceInput({ label, placeholder, value, onChange }: Props) {
  const id = useId();
  const sources = useDownloads((s) => s.status?.sources);
  const known = (sources ?? []).flatMap((source) => source.label ?? []);
  return (
    <>
      <input
        type="text"
        aria-label={label}
        list={id}
        placeholder={placeholder}
        maxLength={60}
        spellCheck={false}
        autoComplete="off"
        value={value}
        onChange={(event) => {
          onChange(event.target.value);
        }}
        className="field"
      />
      <datalist id={id}>
        {[...new Set([...known, ...COMMON])].map((name) => (
          <option key={name} value={name} />
        ))}
      </datalist>
    </>
  );
}
