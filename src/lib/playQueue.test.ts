import { expect, test } from "vitest";
import { neighbors } from "./playQueue";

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
