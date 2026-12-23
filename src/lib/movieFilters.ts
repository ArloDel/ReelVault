import type { MovieQuery, MovieSort, Resolution } from "./api";

export const SORTS: MovieSort[] = [
  "title_asc",
  "title_desc",
  "added_desc",
  "added_asc",
  "year_desc",
  "rating_desc",
  "watched_desc",
];
export const RESOLUTIONS: Resolution[] = ["uhd", "fhd", "hd", "sd"];
export const RATINGS = [9, 8, 7, 6, 5];
/** Minutes, both ends included. */
export const LENGTHS = {
  short: { runtimeMax: 89 },
  medium: { runtimeMin: 90, runtimeMax: 120 },
  long: { runtimeMin: 121 },
} satisfies Record<string, MovieQuery>;

const OLDEST_DECADE = 1950;
/** Newest first. `older` covers everything before the last one. */
export const DECADES: string[] = [];
for (let year = Math.floor(new Date().getFullYear() / 10) * 10; year >= OLDEST_DECADE; year -= 10) {
  DECADES.push(String(year));
}
DECADES.push("older");

/** Address parameters that narrow the list. Sorting does not. */
export const FILTER_KEYS = ["q", "genre", "decade", "rating", "length", "resolution", "favorites", "watched", "added", "review"];

/** The filters live in the address, so Back brings them back. Unknown values are ignored. */
export function toMovieQuery(params: URLSearchParams): MovieQuery {
  const query: MovieQuery = {};
  const known = <T>(values: readonly T[], key: string) => values.find((value) => String(value) === params.get(key));

  const text = params.get("q")?.trim();
  if (text) query.text = text;
  const genre = params.get("genre");
  if (genre) query.genreIds = [genre];

  const decade = known(DECADES, "decade");
  if (decade === "older") query.yearMax = OLDEST_DECADE - 1;
  else if (decade) {
    query.yearMin = Number(decade);
    query.yearMax = Number(decade) + 9;
  }
  const rating = known(RATINGS, "rating");
  if (rating) query.ratingMin = rating;
  const length = known(Object.keys(LENGTHS) as (keyof typeof LENGTHS)[], "length");
  if (length) Object.assign(query, LENGTHS[length]);
  const resolution = known(RESOLUTIONS, "resolution");
  if (resolution) query.resolution = resolution;

  if (params.has("favorites")) query.favorites = true;
  if (params.has("watched")) query.recentlyWatched = true;
  if (params.has("added")) query.recentlyAdded = true;
  if (params.has("review")) query.needsReview = true;
  const sort = known(SORTS, "sort");
  if (sort) query.sort = sort;
  return query;
}
