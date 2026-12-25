import { invoke } from "@tauri-apps/api/core";
import type {
  DirectoryPage,
  ListRequest,
  NexusError,
  OpenRequest,
  PageRequest,
  Places,
} from "./types";

/** Everything the interface may ask of the engine. */
export interface NexusApi {
  listDirectory(request: ListRequest): Promise<DirectoryPage>;
  listPage(request: PageRequest): Promise<DirectoryPage>;
  cancelRequest(requestId: string): Promise<void>;
  openEntry(request: OpenRequest): Promise<void>;
  places(): Promise<Places>;
}

export const tauriApi: NexusApi = {
  listDirectory: (request) => invoke("list_directory", { request }),
  listPage: (request) => invoke("list_page", { request }),
  cancelRequest: (requestId) => invoke("cancel_request", { requestId }),
  openEntry: (request) => invoke("open_entry", { request }),
  places: () => invoke("places"),
};

export function toNexusError(error: unknown): NexusError {
  if (typeof error === "object" && error !== null && "code" in error && "message" in error) {
    return error as NexusError;
  }
  return { code: "IO_ERROR", message: "Nexus could not complete the request." };
}
