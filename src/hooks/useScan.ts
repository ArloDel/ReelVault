import { useSyncExternalStore } from "react";
import {
  onScanCompleted,
  onScanError,
  onScanProgress,
  onScanStarted,
  type FolderError,
  type ScanProgress,
  type ScanSummary,
} from "@/lib/api";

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

let state = idle;
const listeners = new Set<() => void>();
let listening = false;

function dispatch(event: ScanEvent) {
  state = scanReducer(state, event);
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void) {
  // One set of event listeners for the whole app, kept for its lifetime.
  if (!listening) {
    listening = true;
    void onScanStarted(() => dispatch({ type: "started" }));
    void onScanProgress((progress) => dispatch({ type: "progress", progress }));
    void onScanError((error) => dispatch({ type: "error", error }));
    void onScanCompleted(({ summary }) => dispatch({ type: "completed", summary }));
  }
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** The scan running in the background, shared by every page. */
export function useScan(): ScanState {
  return useSyncExternalStore(subscribe, () => state);
}
