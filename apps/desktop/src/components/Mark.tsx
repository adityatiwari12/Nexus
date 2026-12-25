/** The Nexus mark: two uprights joined by one stroke, an N seen as a link. */
export function Mark({ size = 16 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 16 16" fill="currentColor" aria-hidden>
      <path d="M2 3.5A1.5 1.5 0 0 1 5 3.5V14H3.5A1.5 1.5 0 0 1 2 12.5Z" />
      <path d="M11 2h1.5A1.5 1.5 0 0 1 14 3.5v9a1.5 1.5 0 0 1-3 0Z" />
      <path d="M5 2.4 11 10v3.8L5 6.2Z" opacity=".6" />
    </svg>
  );
}
