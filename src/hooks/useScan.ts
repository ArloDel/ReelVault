import type { FolderError, ScanProgress, ScanSummary } from "@/lib/api";

export interface ScanState {
  running: boolean;
  /** Files handled in the folder being scanned. */
  done: number;
  total: number;
  currentFile: string;
  /** Totals of the last finished scan. */
  summary: ScanSummary | null;
  /** Folders the last scan could not read. */
  folderErrors: FolderError[];
}

export type ScanEvent =
  | { type: "started" }
  | { type: "progress"; progress: ScanProgress }
  | { type: "error"; error: FolderError }
  | { type: "completed"; summary: ScanSummary };

export const idle: ScanState = {
  running: false,
  done: 0,
  total: 0,
  currentFile: "",
  summary: null,
  folderErrors: [],
};

export function scanReducer(state: ScanState, event: ScanEvent): ScanState {
  switch (event.type) {
    case "started":
      return { ...idle, running: true };
    case "progress": {
      const { done, total, currentFile } = event.progress;
      return { ...state, running: true, done, total, currentFile };
    }
    case "error":
      return { ...state, folderErrors: [...state.folderErrors, event.error] };
    case "completed":
      return { ...state, running: false, summary: event.summary };
  }
}
