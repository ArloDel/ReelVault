import type { MovieDetail, MoviePatch } from "./api";

/** The editable details of a film as the user types them. Lists have one name per line. */
export type MetadataForm = Record<keyof MoviePatch, string>;

export function toForm(movie: MovieDetail): MetadataForm {
  return {
    title: movie.title,
    originalTitle: movie.originalTitle ?? "",
    releaseYear: String(movie.releaseYear ?? ""),
    runtime: String(movie.runtime ?? ""),
    rating: String(movie.rating ?? ""),
    synopsis: movie.synopsis ?? "",
    genres: movie.genres.map((genre) => genre.name).join("\n"),
    directors: movie.directors.join("\n"),
    cast: movie.cast.join("\n"),
  };
}

/** Null when empty, NaN when it is not a plain number. A decimal comma is fine. */
function toNumber(text: string, form: RegExp): number | null {
  const value = text.trim();
  if (!value) return null;
  return form.test(value) ? Number(value.replace(",", ".")) : NaN;
}
export const whole = (text: string) => toNumber(text, /^\d{1,5}$/);
const decimal = (text: string) => toNumber(text, /^\d+([.,]\d+)?$/);
const within = (value: number | null, min: number, max: number) => value === null || (value >= min && value <= max);

/** The text key of what is wrong with a value, or null. The backend has the same limits. */
export function fieldError(field: keyof MetadataForm, value: string): string | null {
  const valid =
    field === "title"
      ? value.trim() !== ""
      : field === "releaseYear"
        ? within(whole(value), 1888, 2100)
        : field === "runtime"
          ? within(whole(value), 1, Infinity)
          : field === "rating"
            ? within(decimal(value), 0, 10)
            : true;
  return valid ? null : `edit.error.${field}`;
}

const line = (text: string) => text.trim() || null;
const lines = (text: string) =>
  text
    .split("\n")
    .map((name) => name.trim())
    .filter(Boolean);

/** Checked values as the backend takes them. Fields left out stay as they are. */
export function toPatch(form: Partial<MetadataForm>): MoviePatch {
  const patch: MoviePatch = {};
  if (form.title !== undefined) patch.title = form.title.trim();
  if (form.originalTitle !== undefined) patch.originalTitle = line(form.originalTitle);
  if (form.releaseYear !== undefined) patch.releaseYear = whole(form.releaseYear);
  if (form.runtime !== undefined) patch.runtime = whole(form.runtime);
  if (form.rating !== undefined) patch.rating = decimal(form.rating);
  if (form.synopsis !== undefined) patch.synopsis = line(form.synopsis);
  if (form.genres !== undefined) patch.genres = lines(form.genres);
  if (form.directors !== undefined) patch.directors = lines(form.directors);
  if (form.cast !== undefined) patch.cast = lines(form.cast);
  return patch;
}
