import { expect, test } from "vitest";
import type { MovieDetail } from "./api";
import { fieldError, toForm, toPatch } from "./metadataForm";

test("a title is required", () => {
  expect(fieldError("title", "")).toBe("edit.error.title");
  expect(fieldError("title", "  ")).toBe("edit.error.title");
  expect(fieldError("title", "Dune")).toBeNull();
});

test("a year outside 1888 to 2100 is rejected", () => {
  for (const year of ["1887", "2101", "-1999", "19.5", "1e3", "soon"]) {
    expect(fieldError("releaseYear", year), year).toBe("edit.error.releaseYear");
  }
  for (const year of ["1888", "2100", " 1999 ", ""]) expect(fieldError("releaseYear", year), year).toBeNull();
});

test("a rating outside 0 to 10 is rejected", () => {
  for (const rating of ["-1", "10.1", "7.5.1", "good", "."]) {
    expect(fieldError("rating", rating), rating).toBe("edit.error.rating");
  }
  for (const rating of ["0", "10", "7.5", "7,5", ""]) expect(fieldError("rating", rating), rating).toBeNull();
});

test("a length is at least one whole minute", () => {
  for (const runtime of ["0", "1.5", "-90", "2h"]) {
    expect(fieldError("runtime", runtime), runtime).toBe("edit.error.runtime");
  }
  for (const runtime of ["1", "155", ""]) expect(fieldError("runtime", runtime), runtime).toBeNull();
});

test("other fields take any text", () => {
  expect(fieldError("synopsis", "")).toBeNull();
  expect(fieldError("cast", "Anyone\n\n")).toBeNull();
});

test("only given fields end up in the patch, and empty ones are cleared", () => {
  expect(toPatch({})).toEqual({});
  expect(toPatch({ releaseYear: "", synopsis: " ", originalTitle: "" })).toEqual({
    releaseYear: null,
    synopsis: null,
    originalTitle: null,
  });
  expect(toPatch({ title: " Dune ", releaseYear: "2021", rating: "7,5", runtime: "155" })).toEqual({
    title: "Dune",
    releaseYear: 2021,
    rating: 7.5,
    runtime: 155,
  });
  expect(toPatch({ genres: "Drama\n\n Science Fiction \r\n", cast: "" })).toEqual({
    genres: ["Drama", "Science Fiction"],
    cast: [],
  });
});

test("a film goes into the form and back unchanged", () => {
  const values = {
    title: "Dune",
    originalTitle: null,
    releaseYear: 2021,
    synopsis: "Sand.\n\nMore sand.",
    runtime: 155,
    rating: 7.8,
    directors: ["Denis Villeneuve"],
    cast: ["Robert Downey, Jr.", "Zendaya"],
  };
  const movie = { ...values, genres: [{ id: "1", name: "Drama" }] } as MovieDetail;
  expect(toPatch(toForm(movie))).toEqual({ ...values, genres: ["Drama"] });
});
