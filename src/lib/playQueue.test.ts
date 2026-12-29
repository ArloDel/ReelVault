import { expect, test } from "vitest";
import type { MovieFile } from "./api";
import { fileToPlay, neighbors, startOf } from "./playQueue";

test("neighbors are the films next to this one in the list", () => {
  const queue = ["a", "b", "c"];
  expect(neighbors(queue, "a")).toEqual({ prev: undefined, next: "b" });
  expect(neighbors(queue, "b")).toEqual({ prev: "a", next: "c" });
  expect(neighbors(queue, "c")).toEqual({ prev: "b", next: undefined });
});

test("a film that is not in the list has no neighbors", () => {
  expect(neighbors(["a", "b"], "x")).toEqual({});
  expect(neighbors([], "x")).toEqual({});
});

test("the file watched last plays, unless its drive is away", () => {
  const file = (id: string, lastWatchedAt: string | null, status = "available") => ({ id, lastWatchedAt, status }) as MovieFile;
  expect(fileToPlay([file("sharp", null), file("old", "2026-01-01"), file("last", "2026-02-01")])?.id).toBe("last");
  expect(fileToPlay([file("sharp", null), file("last", "2026-02-01", "offline")])?.id).toBe("sharp");
  expect(fileToPlay([])).toBeUndefined();
});

test("a film starts where the button or the settings say", () => {
  // A button that names a place goes there.
  expect(startOf(600, true, "never")).toBe(600);
  expect(startOf(0, false, "ask")).toBe(0);
  // Any other Play button follows the settings.
  expect(startOf(600, undefined, "always")).toBe(600);
  expect(startOf(600, undefined, "never")).toBe(0);
  expect(startOf(600, undefined, "ask")).toBe("ask");
  expect(startOf(0, undefined, "ask")).toBe(0);
});
