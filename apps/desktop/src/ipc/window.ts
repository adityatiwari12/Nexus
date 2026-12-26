import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

/** Control of the application's own window. */
export interface WindowApi {
  minimize: () => Promise<void>;
  toggleMaximize: () => Promise<void>;
  close: () => Promise<void>;
  isMaximized: () => Promise<boolean>;
  /** The page itself cannot tell: to it, a minimized window is still visible. */
  watchMinimized: (onChange: (minimized: boolean) => void) => Promise<unknown>;
  /** The standard Windows menu with Restore, Move, Size and Close. */
  showMenu: (atPointer: boolean) => Promise<void>;
}

export const tauriWindow: WindowApi = {
  minimize: () => getCurrentWindow().minimize(),
  toggleMaximize: () => getCurrentWindow().toggleMaximize(),
  close: () => getCurrentWindow().close(),
  isMaximized: () => getCurrentWindow().isMaximized(),
  watchMinimized: (onChange) => {
    const window = getCurrentWindow();
    // The size in the event is that of the page, which minimizing leaves alone.
    return window.onResized(() => {
      window.isMinimized().then(onChange, () => undefined);
    });
  },
  showMenu: (atPointer) => invoke("show_window_menu", { atPointer }),
};
