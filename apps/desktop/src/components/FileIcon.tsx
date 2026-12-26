import type { ReactNode } from "react";
import type { FileCategory } from "../lib/format";

type PageCategory = Exclude<FileCategory, "folder">;

/** White details drawn on the colored page, on a 16-unit grid. */
const DETAILS: Record<PageCategory, ReactNode> = {
  pdf: <path d="M5 8.5h6M5 11h6" />,
  document: <path d="M5 7h6M5 9.25h6M5 11.5h3.5" />,
  presentation: <path d="M5 7.5h6v4H5Z" />,
  spreadsheet: <path d="M5 7h6v5H5ZM8 7v5M5 9.5h6" />,
  image: <path d="m4.75 12 2.25-3 1.5 1.75L9.75 9.5l1.5 2.5Z" fill="#fff" />,
  video: <path d="M6.75 7.25v4.5L10.5 9.5Z" fill="#fff" />,
  audio: <path d="M6 11.25v-4l4-.75v4M6 11.25a.75.75 0 1 1-.5-.7M10 10.5a.75.75 0 1 1-.5-.7" />,
  archive: <path d="M8 5.5V7M8 8v1.5M8 10.5V12" strokeWidth="2" strokeLinecap="butt" />,
  code: <path d="M6.5 7.5 5 9.25 6.5 11M9.5 7.5 11 9.25 9.5 11" />,
  application: <path d="M5 7.5h6v4.25H5ZM5 9h6" />,
  other: null,
};

export function FileIcon({ category, size = 16 }: { category: FileCategory; size?: number }) {
  if (category === "folder") {
    return (
      <svg width={size} height={size} viewBox="0 0 16 16" aria-hidden className="shrink-0">
        <path
          d="M1 3.75C1 3.06 1.56 2.5 2.25 2.5h3.1c.36 0 .7.15.93.42L7.2 4h6.55c.69 0 1.25.56 1.25 1.25V8H1Z"
          fill="var(--file-folder-back)"
        />
        <path
          d="M1 6.5c0-.55.45-1 1-1h12c.55 0 1 .45 1 1v5.75c0 .69-.56 1.25-1.25 1.25H2.25C1.56 13.5 1 12.94 1 12.25Z"
          fill="var(--file-folder)"
        />
      </svg>
    );
  }
  return (
    <svg width={size} height={size} viewBox="0 0 16 16" aria-hidden className="shrink-0">
      <path
        d="M2.5 2.25C2.5 1.56 3.06 1 3.75 1H9.5l4 4v8.75c0 .69-.56 1.25-1.25 1.25h-8.5c-.69 0-1.25-.56-1.25-1.25Z"
        fill={`var(--file-${category})`}
      />
      <path d="M9.5 1v2.75C9.5 4.44 10.06 5 10.75 5h2.75Z" fill="#fff" opacity=".45" />
      <g fill="none" stroke="#fff" strokeLinecap="round" strokeLinejoin="round">
        {DETAILS[category]}
      </g>
    </svg>
  );
}
