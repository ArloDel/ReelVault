import { expect, test } from "vitest";
import { neighbors, startOf } from "./playQueue";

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
