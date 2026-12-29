import { expect, test } from "vitest";
import type { MovieFile, PlaybackInfo } from "./api";
import { fileToPlay, neighbors, startOf, step } from "./playQueue";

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

const playing = (info: Partial<PlaybackInfo>) => ({ movieId: "b", previous: null, next: null, ...info }) as PlaybackInfo;

test("a film leads to the next title in the list", () => {
  const request = { movieId: "b", mediaId: "f", resume: true, queue: ["a", "b", "c"] };
  const film = playing({ kind: "movie" });
  expect(step(request, film, "next")).toEqual({ movieId: "c", queue: request.queue });
  expect(step(request, film, "previous")).toEqual({ movieId: "a", queue: request.queue });
  expect(step({ ...request, queue: [] }, film, "next")).toBeUndefined();
});

test("a series leads to its next episode, never to another title", () => {
  const request = { movieId: "b", resume: true, queue: ["a", "b", "c"] };
  const episode = playing({ kind: "series", previous: "e1", next: "e3" });
  expect(step(request, episode, "next")).toEqual({ movieId: "b", mediaId: "e3", queue: request.queue });
  expect(step(request, episode, "previous")).toEqual({ movieId: "b", mediaId: "e1", queue: request.queue });
  expect(step(request, playing({ kind: "series" }), "next")).toBeUndefined();
});

test("while nothing is open, only a title from a list has a next one", () => {
  const queue = ["a", "b", "c"];
  expect(step({ movieId: "b", queue }, null, "next")).toEqual({ movieId: "c", queue });
  // This may be an episode, and nobody knows yet which one is next.
  expect(step({ movieId: "b", mediaId: "e2", queue }, null, "next")).toBeUndefined();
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
