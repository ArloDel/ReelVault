import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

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

export interface ScanFileError {
  path: string;
  code: string;
  message: string;
}

export interface ScanSummary {
  added: number;
  updated: number;
  unchanged: number;
  moved: number;
  missing: number;
  /** Files that could not be read or probed. Their films are still added. */
  errors: ScanFileError[];
}

export interface ScanProgress {
  folderId: string;
  done: number;
  total: number;
  currentFile: string;
}

/** A folder that could not be scanned. folderId is null when the whole library failed. */
export interface FolderError {
  folderId: string | null;
  code: string;
  message: string;
}

/** Starts a scan in the background: one folder, or every enabled folder. Rejects with SCAN_RUNNING. */
export const scanLibrary = (folderId?: string) => call<void>("scan_library", { folderId: folderId ?? null });
export const cancelScan = () => call<void>("cancel_scan");
/** Resolves to the folders whose drive came back. */
export const refreshAvailability = () => call<string[]>("refresh_availability");
/** Points a missing file at the place the user found it, keeping its history. */
export const relinkMedia = (mediaId: string, path: string) => call<void>("relink_media", { mediaId, path });

const on =
  <T>(event: string) =>
  (handler: (payload: T) => void): Promise<UnlistenFn> =>
    listen<T>(event, (e) => handler(e.payload));

export const onScanStarted = on<null>("scan_started");
export const onScanProgress = on<ScanProgress>("scan_progress");
export const onScanError = on<FolderError>("scan_error");
export const onScanCompleted = on<{ summary: ScanSummary }>("scan_completed");

/** How the database came up. Rejects with DATABASE_UNAVAILABLE when it could not open at all. */
export type Startup = "normal" | "restored" | "reset";
export const databaseStatus = () => call<Startup>("database_status");

/** A file the user may need to fix. */
export interface ProblemFile {
  id: string;
  relPath: string;
  status: "available" | "offline" | "missing";
  /** Set when FFprobe could not read the file. */
  probeError: string | null;
  movieTitle: string;
}

/** Files of one folder that are missing or could not be read, by path. */
export const listProblemFiles = (folderId: string) => call<ProblemFile[]>("list_problem_files", { folderId });
