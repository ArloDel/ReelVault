import { invoke } from "@tauri-apps/api/core";

export interface AppError {
  code: string;
  message: string;
}

/** Calls a Rust command. Always rejects with an AppError. */
export async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    if (typeof error === "object" && error !== null && "code" in error) throw error;
    // Tauri itself rejects with a plain string, e.g. for an unknown command.
    throw { code: "INTERNAL", message: String(error) } satisfies AppError;
  }
}

export interface ExcludedFolder {
  id: string;
  /** Relative to the library folder. */
  relPath: string;
}

export interface LibraryFolder {
  id: string;
  name: string;
  /** Current path, or the last known one while the drive is away. */
  path: string;
  /** offline: the drive is away. missing: the drive is here, the folder is not. */
  status: "available" | "offline" | "missing";
  isEnabled: boolean;
  lastScannedAt: string | null;
  excluded: ExcludedFolder[];
}

/** Resolves to the folder id. Adding a removed folder brings it back with its history. */
export const addLibraryFolder = (path: string) => call<string>("add_library_folder", { path });
export const listLibraryFolders = () => call<LibraryFolder[]>("list_library_folders");
export const removeLibraryFolder = (folderId: string) => call<void>("remove_library_folder", { folderId });
export const setFolderEnabled = (folderId: string, enabled: boolean) =>
  call<void>("set_folder_enabled", { folderId, enabled });
export const addExcludedFolder = (folderId: string, path: string) =>
  call<ExcludedFolder>("add_excluded_folder", { folderId, path });
export const removeExcludedFolder = (id: string) => call<void>("remove_excluded_folder", { id });
