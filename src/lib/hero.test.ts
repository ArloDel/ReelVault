import { expect, test } from "vitest";
import type { MovieCard } from "./api";
import { pickHero } from "./hero";

const film = (id: string, changes: Partial<MovieCard> = {}): MovieCard => ({
  id,
  kind: "movie",
  title: id,
  releaseYear: null,
  runtime: null,
  rating: null,
  posterPath: "poster.jpg",
  status: "available",
  positionSec: null,
  durationSec: null,
  completed: false,
  favorite: false,
  inWatchlist: false,
  episodeCount: 0,
  watchedCount: 0,
  nextEpisode: null,
  ...changes,
});
const films = Array.from({ length: 10 }, (_, i) => film(`film-${i}`));
const day = (n: number, hour = 12) => new Date(2026, 11, n, hour);

test("the pick stays the same all day, in any order", () => {
  const pick = pickHero(films, day(25, 0));
  expect(pick).not.toBeNull();
  expect(pickHero(films, day(25, 23))).toBe(pick);
  expect(pickHero([...films].reverse(), day(25))).toBe(pick);
});

test("other films do not push the pick away when they leave", () => {
  const pick = pickHero(films, day(25))!;
  for (const other of films.filter((f) => f !== pick)) {
    expect(pickHero(films.filter((f) => f !== other), day(25))).toBe(pick);
  }
});

test("another day brings another film", () => {
  const picks = new Set(Array.from({ length: 30 }, (_, i) => pickHero(films, day(i + 1))!.id));
  expect(picks.size).toBeGreaterThan(5);
});

test("only a film that can play is picked", () => {
  const away = [film("a", { status: "offline" }), film("b", { status: "missing" })];
  expect(pickHero([...away, film("c")], day(25))!.id).toBe("c");
  expect(pickHero(away, day(25))).toBeNull();
});

test("a film without artwork is picked only when no other has any", () => {
  const plain = films.map((f) => ({ ...f, id: `plain-${f.id}`, posterPath: null }));
  expect(pickHero([...plain, film("with-art")], day(25))!.id).toBe("with-art");
  expect(pickHero(plain, day(25))).not.toBeNull();
});

test("an empty library has no pick", () => {
  expect(pickHero([], day(25))).toBeNull();
});
