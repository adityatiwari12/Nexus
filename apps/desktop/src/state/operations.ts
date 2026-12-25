import { createStore, type StoreApi } from "zustand/vanilla";
import { toNexusError, type NexusApi } from "../ipc/client";
import type {
  ClipboardState,
  Conflict,
  ConflictAction,
  Operation,
  OperationEvent,
} from "../ipc/types";
import type { ExplorerStore, FolderState, ReadyFolder } from "./explorer";
import { activeTab, otherFolder, type TabsStore } from "./tabs";

interface PendingDeletion {
  listingId: number;
  ids: number[];
  /** Set when a single item is selected. */
  name: string | null;
}

export interface OperationsState {
  /** Oldest first. */
  running: readonly Operation[];
  /** The last result worth telling the user about. */
  outcome: Operation | null;
  /** Files that can be pasted, from Nexus or any other program. */
  clipboard: ClipboardState | null;
  /** Entries shown as cut. */
  cut: { listingId: number; ids: ReadonlySet<number> } | null;
  /** Waits for the user to confirm a permanent deletion. */
  deletion: PendingDeletion | null;
  /** The user wants to close the window while operations run. */
  closing: boolean;
  watch: () => Promise<void>;
  checkClipboard: () => Promise<void>;
  copy: (cut: boolean) => Promise<void>;
  paste: () => Promise<void>;
  /** Copies or moves the selection to the folder in the other pane. */
  sendToOtherPane: (move: boolean) => Promise<void>;
  /** Puts the files of a drag into a folder. */
  drop: (drag: number, folder: string) => Promise<void>;
  remove: (permanent: boolean) => Promise<void>;
  answerDeletion: (confirmed: boolean) => Promise<void>;
  createFolder: () => Promise<void>;
  /** Returns whether the item now has the name. */
  rename: (id: number, name: string) => Promise<boolean>;
  /** Without an identifier, undoes the latest change of this session. */
  undo: (id?: number) => Promise<void>;
  resolve: (id: number, conflict: Conflict, action: ConflictAction, all: boolean) => Promise<void>;
  cancel: (id: number) => Promise<void>;
  dismissOutcome: () => void;
  answerClosing: (confirmed: boolean) => Promise<void>;
}

export type OperationsStore = StoreApi<OperationsState>;

interface Transfer {
  id: Promise<number>;
  start: (allowHydration: boolean) => Promise<number>;
  /** Runs after everything was moved. */
  moved: (() => Promise<void>) | undefined;
}

export function createOperationsStore(api: NexusApi, tabs: TabsStore): OperationsStore {
  return createStore<OperationsState>((set, get) => {
    /** Changes of this session that can be undone, latest last. */
    let undoable: number[] = [];
    /** Undo operations, with what they undo. */
    const undoing = new Map<number, number>();
    let transfers: Transfer[] = [];

    function explorer(): ExplorerStore {
      return activeTab(tabs.getState()).explorer;
    }

    /** The folder to work in. A new action replaces the last result. */
    function currentFolder(): ReadyFolder | null {
      set({ outcome: null });
      explorer().getState().dismissNotice();
      const { folder } = explorer().getState();
      return folder?.status === "ready" ? folder : null;
    }

    /** Search results are not a place where something can be put. */
    function currentPlace(): ReadyFolder | null {
      const folder = currentFolder();
      return folder?.layout === "folder" ? folder : null;
    }

    function report(error: unknown) {
      explorer().getState().notify({ message: toNexusError(error).message });
    }

    /** What the user has selected in the folder they are looking at. */
    function selected() {
      const folder = currentFolder();
      const ids = [...explorer().getState().selection];
      return folder && ids.length > 0 ? { listingId: folder.listingId, entryIds: ids } : null;
    }

    const isGrouped = ({ folder }: { folder: FolderState | null }) =>
      folder?.status === "ready" && folder.layout === "duplicates";

    function showChanges(operation: Operation, folders: string[], created: string[]) {
      const changed = new Set(folders.map((folder) => folder.toLowerCase()));
      const inUse = explorer();
      for (const pane of tabs.getState().tabs.flatMap((tab) => tab.panes)) {
        const { folder, reload } = pane.getState();
        if (isGrouped(pane.getState())) void reload();
        if (folder?.status !== "ready" || !changed.has(folder.info.path.toLowerCase())) continue;
        void reload(created, operation.kind === "createFolder" && pane === inUse);
      }
    }

    /** Follows up on a transfer: asks before downloading, or forgets a cut. */
    async function finishTransfer(operation: Operation) {
      for (const transfer of transfers) {
        if ((await transfer.id.catch(() => null)) !== operation.id) continue;
        transfers = transfers.filter((other) => other !== transfer);
        if (operation.failures[0]?.error.code === "HYDRATION_REQUIRED" && operation.doneItems === 0) {
          set({ outcome: null });
          explorer()
            .getState()
            .notify({
              message: `Some of these files are stored online. ${
                operation.kind === "move" ? "Moving" : "Copying"
              } them downloads them first.`,
              confirm: {
                label: "Download and continue",
                run: () => {
                  explorer().getState().dismissNotice();
                  void startTransfer(transfer.start, transfer.moved, true);
                },
              },
            });
        } else if (operation.kind === "move" && operation.state === "succeeded") {
          await transfer.moved?.();
        }
        return;
      }
    }

    async function startTransfer(
      start: Transfer["start"],
      moved?: () => Promise<void>,
      allowHydration = false,
    ) {
      const id = start(allowHydration);
      transfers.push({ id, start, moved });
      try {
        await id;
      } catch (error) {
        transfers = transfers.filter((transfer) => transfer.id !== id);
        report(error);
      }
    }

    function onEvent(event: OperationEvent) {
      if (event.type === "closeRequested") {
        set({ closing: true });
        return;
      }
      const { operation, folders, created } = event;
      const others = get().running.filter(({ id }) => id !== operation.id);
      if (operation.finishedMs === null) {
        set({ running: [...others, operation].sort((a, b) => a.id - b.id) });
        return;
      }
      // Renaming and creating show their own result, and return their errors.
      const quiet = operation.kind === "rename" || operation.kind === "createFolder";
      set({ running: others, ...(quiet ? {} : { outcome: operation }) });
      if (operation.canUndo) undoable.push(operation.id);
      const original = undoing.get(operation.id);
      undoing.delete(operation.id);
      if (original !== undefined && operation.failed > 0) undoable.push(original);
      showChanges(operation, folders, created);
      void finishTransfer(operation);
    }

    /** Asks before the last copy of a file goes. */
    function confirmed(files: ExplorerStore, whole: number): Promise<boolean> {
      return new Promise((resolve) => {
        files.getState().notify({
          message:
            whole === 1
              ? "The selection has every copy of 1 file, so no copy would stay."
              : `The selection has every copy of ${whole.toLocaleString("en-US")} files, so no copy would stay.`,
          confirm: {
            label: "Remove all copies",
            run: () => {
              files.getState().dismissNotice();
              resolve(true);
            },
          },
        });
      });
    }

    async function deleteEntries(listingId: number, entryIds: number[], permanent: boolean) {
      try {
        await api.deleteEntries({ selection: { listingId, entryIds }, permanent });
      } catch (error) {
        report(error);
      }
    }

    return {
      running: [],
      outcome: null,
      clipboard: null,
      cut: null,
      deletion: null,
      closing: false,

      // If this fails, so does every operation, with the same explanation.
      watch: () => api.watchOperations(onEvent).catch(() => undefined),
      checkClipboard: async () => {
        const clipboard = await api.clipboardState().catch(() => null);
        const kept = clipboard?.cut && clipboard.sequence === get().clipboard?.sequence;
        set({ clipboard, cut: kept ? get().cut : null });
      },
      copy: async (cut) => {
        const selection = selected();
        if (!selection) return;
        try {
          const clipboard = await api.writeClipboard({ selection, cut });
          const { listingId, entryIds } = selection;
          set({ clipboard, cut: cut ? { listingId, ids: new Set(entryIds) } : null });
        } catch (error) {
          report(error);
        }
      },
      paste: async () => {
        const folder = currentPlace();
        if (!folder) return;
        await get().checkClipboard();
        const { clipboard } = get();
        if (!clipboard) return;
        const { listingId } = folder;
        const { sequence } = clipboard;
        await startTransfer(
          (allowHydration) => api.paste({ listingId, allowHydration, sequence }),
          async () => {
            await api.clearClipboard(sequence).catch(() => undefined);
            await get().checkClipboard();
          },
        );
      },
      sendToOtherPane: async (move) => {
        const selection = selected();
        const target = otherFolder(activeTab(tabs.getState()));
        if (!selection || !target) return;
        const { listingId } = target;
        await startTransfer((allowHydration) =>
          api.transferEntries({ selection, listingId, move, allowHydration }),
        );
      },
      drop: async (drag, folder) => {
        currentFolder();
        await startTransfer((allowHydration) => api.dropFiles({ drag, folder, allowHydration }));
      },
      remove: async (permanent) => {
        const selection = selected();
        const folder = currentFolder();
        if (!selection || !folder) return;
        const { listingId, entryIds } = selection;
        const files = explorer();
        if (folder.layout === "duplicates") {
          const whole = await api.wholeGroups(selection).catch(() => 0);
          if (whole > 0 && !(await confirmed(files, whole))) return;
        }
        if (!permanent) {
          await deleteEntries(listingId, entryIds, false);
          return;
        }
        let name: string | null = null;
        if (entryIds.length === 1) {
          for (const page of folder.pages.values()) {
            name ??= page.find((entry) => entry.id === entryIds[0])?.name ?? null;
          }
        }
        set({ deletion: { listingId, ids: entryIds, name } });
      },
      answerDeletion: async (confirmed) => {
        const { deletion } = get();
        set({ deletion: null });
        if (confirmed && deletion) await deleteEntries(deletion.listingId, deletion.ids, true);
      },
      createFolder: async () => {
        const folder = currentPlace();
        if (!folder) return;
        try {
          // A filter could hide the new folder.
          const { view, setFilter } = explorer().getState();
          if (view.filter) await setFilter("");
          await api.createFolder(folder.listingId);
        } catch (error) {
          report(error);
        }
      },
      rename: async (id, name) => {
        const folder = currentFolder();
        if (!folder) return false;
        try {
          await api.renameEntry({ entry: { listingId: folder.listingId, entryId: id }, name });
          return true;
        } catch (error) {
          report(error);
          return false;
        }
      },
      undo: async (id) => {
        const target = id ?? undoable.at(-1);
        if (target === undefined) return;
        undoable = undoable.filter((other) => other !== target);
        set({ outcome: null });
        try {
          undoing.set(await api.undoOperation(target), target);
        } catch (error) {
          report(error);
        }
      },
      resolve: async (operationId, conflict, action, applyToAll) => {
        // Fails only if it was answered or stopped already.
        await api
          .resolveConflict({ operationId, conflictId: conflict.id, action, applyToAll })
          .catch(() => undefined);
      },
      cancel: (id) => api.cancelOperation(id).catch(report),
      dismissOutcome: () => {
        set({ outcome: null });
      },
      answerClosing: async (confirmed) => {
        if (!confirmed) {
          set({ closing: false });
          return;
        }
        try {
          await api.closeWindow();
        } catch (error) {
          set({ closing: false });
          report(error);
        }
      },
    };
  });
}
