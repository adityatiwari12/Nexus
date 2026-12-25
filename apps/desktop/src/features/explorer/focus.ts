export const FILE_LIST_ID = "file-list";
export const FOLDER_FILTER_ID = "folder-filter";

export function focusFileList(): void {
  document.getElementById(FILE_LIST_ID)?.focus();
}

export function focusFolderFilter(): void {
  const input = document.getElementById(FOLDER_FILTER_ID);
  if (input instanceof HTMLInputElement) {
    input.focus();
    input.select();
  }
}
