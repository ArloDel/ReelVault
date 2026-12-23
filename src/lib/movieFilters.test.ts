import { expect, test } from "vitest";
import { toMovieQuery } from "./movieFilters";

const read = (search: string) => toMovieQuery(new URLSearchParams(search));

test("an empty address filters nothing", () => {
  expect(read("")).toEqual({});
});

test("reads every filter from the address", () => {
  expect(read("q=dune&genre=g1&rating=7&resolution=uhd&sort=added_desc&favorites=1&watched=1&added=1&review=1")).toEqual({
    text: "dune",
    genreIds: ["g1"],
    ratingMin: 7,
    resolution: "uhd",
    sort: "added_desc",
    favorites: true,
    recentlyWatched: true,
    recentlyAdded: true,
    needsReview: true,
  });
});

test("a decade is ten years, and the oldest one is open", () => {
  expect(read("decade=1990")).toEqual({ yearMin: 1990, yearMax: 1999 });
  expect(read("decade=older")).toEqual({ yearMax: 1949 });
});

test("a length is a range of minutes", () => {
  expect(read("length=short")).toEqual({ runtimeMax: 89 });
  expect(read("length=medium")).toEqual({ runtimeMin: 90, runtimeMax: 120 });
  expect(read("length=long")).toEqual({ runtimeMin: 121 });
});

test("ignores values it does not know", () => {
  expect(read("rating=lots&resolution=8k&sort=random&decade=soon&length=huge&q=%20")).toEqual({});
});
