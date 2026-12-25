import { expect, test } from "vitest";
import type { ScanSummary } from "@/lib/api";
import { idle, isSilent, scanReducer, type ScanEvent } from "./useScan";

const summary: ScanSummary = { added: 2, updated: 0, unchanged: 5, moved: 1, missing: 0, errors: [] };
const play = (events: ScanEvent[], from = idle) => events.reduce(scanReducer, from);

test("follows a scan from start to finish and keeps its summary", () => {
  const started = play([{ type: "started", automatic: false }]);
  expect(started).toMatchObject({ running: true, done: 0, total: 0, summary: null });

  const midway = play([{ type: "progress", progress: { folderId: "f", done: 3, total: 8, currentFile: "Dune.mkv" } }], started);
  expect(midway).toMatchObject({ running: true, done: 3, total: 8, currentFile: "Dune.mkv" });

  const error = { folderId: "g", code: "DRIVE_OFFLINE", message: "gone" };
  const finished = play([{ type: "error", error }, { type: "completed", summary, automatic: false }], midway);
  expect(finished).toMatchObject({ running: false, summary, folderErrors: [error] });
});

test("a new scan forgets the last one", () => {
  const error = { folderId: "g", code: "DRIVE_OFFLINE", message: "gone" };
  const last = play([{ type: "started", automatic: false }, { type: "error", error }, { type: "completed", summary, automatic: false }]);
  expect(play([{ type: "started", automatic: false }], last)).toEqual({ ...idle, running: true });
});

test("progress alone shows a scan that started before the window listened", () => {
  const progress = { folderId: "f", done: 1, total: 4, currentFile: "Heat.mkv" };
  expect(play([{ type: "progress", progress }])).toMatchObject({ running: true, done: 1, total: 4 });
});

test("a scan nobody asked for is silent until it has something to say", () => {
  const nothing: ScanSummary = { ...summary, added: 0, moved: 0 };
  const error = { folderId: "g", code: "DRIVE_OFFLINE", message: "gone" };
  const end = (automatic: boolean, summary: ScanSummary, events: ScanEvent[] = []) =>
    isSilent(play([...events, { type: "completed", summary, automatic }]));
  expect(isSilent(play([{ type: "started", automatic: true }]))).toBe(true);
  expect(isSilent(play([{ type: "started", automatic: false }]))).toBe(false);
  expect(isSilent(play([{ type: "progress", progress: { folderId: "f", done: 0, total: 4, currentFile: "" } }]))).toBe(false);
  expect(end(true, nothing)).toBe(true);
  expect(end(false, nothing)).toBe(false);
  expect(end(true, summary)).toBe(false);
  expect(end(true, { ...nothing, missing: 1 })).toBe(false);
  expect(end(true, nothing, [{ type: "error", error }])).toBe(false);
});
