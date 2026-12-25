/** Marks elements that shortcuts look for. Two panes can have one each. */
export type Spot = "files" | "filter" | "search";

/** The element in the pane the user works in. */
export function findSpot(spot: Spot): HTMLElement | null {
  const selector = `[data-spot=${spot}]`;
  return (
    document.querySelector<HTMLElement>(`[data-pane=active] ${selector}`) ??
    document.querySelector<HTMLElement>(selector)
  );
}

export function focusFileList(): void {
  findSpot("files")?.focus();
}

/** Focuses a field and selects its text. */
export function focusField(spot: Spot): void {
  const input = findSpot(spot);
  if (input instanceof HTMLInputElement) {
    input.focus();
    input.select();
  }
}
