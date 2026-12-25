import type { MovieCard } from "./api";

/** FNV-1a: spreads texts evenly over 32 bits. */
function hash(text: string): number {
  let value = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) value = Math.imul(value ^ text.charCodeAt(i), 0x01000193);
  return value >>> 0;
}

/**
 * The film of the day at the top of Home. Each film draws a number for the day and the highest one wins,
 * so films that come and go do not change the pick unless they win themselves.
 */
export function pickHero(movies: MovieCard[], date: Date): MovieCard | null {
  const playable = movies.filter((movie) => movie.status === "available");
  const withArt = playable.filter((movie) => movie.posterPath);
  const day = date.toDateString();
  let best: MovieCard | null = null;
  let highest = -1;
  for (const movie of withArt.length > 0 ? withArt : playable) {
    const number = hash(day + movie.id);
    if (number > highest) [best, highest] = [movie, number];
  }
  return best;
}
