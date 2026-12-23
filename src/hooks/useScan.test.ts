import { expect, test } from "vitest";
import type { ScanSummary } from "@/lib/api";
import { idle, scanReducer, type ScanEvent } from "./useScan";

const summary: ScanSummary = { added: 2, updated: 0, unchanged: 5, moved: 1, missing: 0, errors: [] };
const play = (events: ScanEvent[], from = idle) => events.reduce(scanReducer, from);

test("follows a scan from start to finish and keeps its summary", () => {
  const started = play([{ type: "started" }]);
  expect(started).toMatchObject({ running: true, done: 0, total: 0, summary: null });

  const midway = play([{ type: "progress", progress: { folderId: "f", done: 3, total: 8, currentFile: "Dune.mkv" } }], started);
  expect(midway).toMatchObject({ running: true, done: 3, total: 8, currentFile: "Dune.mkv" });

  const error = { folderId: "g", code: "DRIVE_OFFLINE", message: "gone" };
  const finished = play([{ type: "error", error }, { type: "completed", summary }], midway);
  expect(finished).toMatchObject({ running: false, summary, folderErrors: [error] });
});

test("a new scan forgets the last one", () => {
  const error = { folderId: "g", code: "DRIVE_OFFLINE", message: "gone" };
  const last = play([{ type: "started" }, { type: "error", error }, { type: "completed", summary }]);
  expect(play([{ type: "started" }], last)).toEqual({ ...idle, running: true });
});

test("progress alone shows a scan that started before the window listened", () => {
  const progress = { folderId: "f", done: 1, total: 4, currentFile: "Heat.mkv" };
  expect(play([{ type: "progress", progress }])).toMatchObject({ running: true, done: 1, total: 4 });
});
