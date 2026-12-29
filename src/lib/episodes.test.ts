import { beforeEach, expect, test } from "vitest";
import type { Episode, MovieFile } from "./api";
import {
  episodeCode,
  episodeName,
  episodeNumber,
  episodeRange,
  freeNumber,
  groupSeasons,
  inRow,
  scopeFiles,
  seasonName,
  taken,
  upTo,
} from "./episodes";
import { setLanguage } from "./i18n";

const episode = (season: number | null, number: number | null, rest: Partial<Episode> = {}): Episode => ({
  season,
  number,
  numberEnd: null,
  title: null,
  synopsis: null,
  fileIds: [`${season}x${number}`],
  status: "available",
  positionSec: null,
  durationSec: null,
  completed: false,
  lastWatchedAt: null,
  ...rest,
});

beforeEach(() => setLanguage("id"));

test("a code names the season and the episode", () => {
  expect(episodeCode({ season: 1, number: 5, numberEnd: null })).toBe("M1 E5");
  expect(episodeCode({ season: 1, number: 5, numberEnd: 6 })).toBe("M1 E5-6");
  expect(episodeCode({ season: 0, number: 3, numberEnd: null })).toBe("Spesial 3");
  expect(episodeCode({ season: null, number: null, numberEnd: null })).toBe("");
  setLanguage("en");
  expect(episodeCode({ season: 1, number: 5, numberEnd: null })).toBe("S1 E5");
});

test("episodes are grouped by season, with specials and extras last", () => {
  // As the backend sends them. An extra may still know its season.
  const all = [episode(1, 1), episode(1, 2), episode(2, 1), episode(0, 1), episode(1, null), episode(null, null)];
  expect(groupSeasons(all)).toEqual([
    { season: 1, episodes: [all[0], all[1]] },
    { season: 2, episodes: [all[2]] },
    { season: 0, episodes: [all[3]] },
    { season: null, episodes: [all[4], all[5]] },
  ]);
  expect(groupSeasons(all).map((group) => seasonName(group.season))).toEqual(["Musim 1", "Musim 2", "Spesial", "Lainnya"]);
});

test("an episode is called by its title, else its number, and an extra by its file", () => {
  const files = [{ id: "nullxnull", fileName: "Trailer.mkv" }] as MovieFile[];
  expect(episodeName(episode(1, 5, { title: "Badai" }), files)).toBe("Badai");
  expect(episodeName(episode(1, 5), files)).toBe("Episode 5");
  expect(episodeName(episode(1, 5, { numberEnd: 6 }), files)).toBe("Episode 5-6");
  expect(episodeName(episode(null, null), files)).toBe("Trailer.mkv");
});

test("up to an episode counts earlier seasons, but not specials", () => {
  const all = [episode(1, 1), episode(1, 2), episode(2, 1), episode(2, 2), episode(0, 1), episode(0, 2)];
  expect(upTo(all, all[2])).toEqual([all[0], all[1], all[2]]);
  expect(upTo(all, all[5])).toEqual([all[4], all[5]]);
});

test("a correction covers one episode, the rest of its season, or all of it", () => {
  const season = [episode(1, 1), episode(1, 2, { fileIds: ["hd", "sd"] }), episode(1, 3)];
  expect(scopeFiles(season, 1, "one")).toEqual(["hd", "sd"]);
  expect(scopeFiles(season, 1, "rest")).toEqual(["hd", "sd", "1x3"]);
  expect(scopeFiles(season, 1, "season")).toEqual(["1x1", "hd", "sd", "1x3"]);
});

test("a run of episodes is named by its ends", () => {
  expect(episodeRange(1, 25, 36)).toBe("M1 E25–E36");
  expect(episodeRange(1, 5, 5)).toBe("M1 E5");
  expect(episodeRange(0, 1, 3)).toBe("Spesial 1–3");
});

test("the free number comes after the last one of the season", () => {
  const all = [episode(1, 1), episode(1, 5, { numberEnd: 6 }), episode(2, 9), episode(1, null)];
  expect(freeNumber(all, 1)).toBe(7);
  expect(freeNumber(all, 2)).toBe(10);
  expect(freeNumber(all, 3)).toBe(1);
});

test("numbers that are already in use are found", () => {
  const all = [episode(1, 1), episode(1, 5, { numberEnd: 6 }), episode(2, 6), episode(1, null)];
  expect(taken(all, 1, 6, 8)).toEqual([all[1]]);
  expect(taken(all, 1, 1, 5)).toEqual([all[0], all[1]]);
  expect(taken(all, 1, 2, 4)).toEqual([]);
});

test("episodes are in a row when no number is missing or double", () => {
  expect(inRow([episode(1, 25), episode(1, 26), episode(1, 27)])).toBe(true);
  expect(inRow([episode(1, 25), episode(1, 27)])).toBe(false);
  expect(inRow([episode(1, 5, { numberEnd: 6 })])).toBe(false);
  expect(inRow([episode(null, null), episode(null, null)])).toBe(true);
});

test("an episode shows its number, or both when a file holds two", () => {
  expect(episodeNumber(episode(1, 5))).toBe("5");
  expect(episodeNumber(episode(1, 5, { numberEnd: 6 }))).toBe("5-6");
  expect(episodeNumber(episode(null, null))).toBe("");
});
