import { afterEach, expect, test } from "vitest";
import { formatClock, formatRuntime, formatSize } from "./format";
import { setLanguage } from "./i18n";

afterEach(() => setLanguage("en"));

test("runtime in hours and minutes, per language", () => {
  setLanguage("id");
  expect(formatRuntime(169)).toBe("2j 49m");
  setLanguage("en");
  expect(formatRuntime(169)).toBe("2h 49m");
  expect(formatRuntime(120)).toBe("2h");
  expect(formatRuntime(45)).toBe("45m");
  expect(formatRuntime(null)).toBe("");
});

test("file size in the largest fitting unit", () => {
  expect(formatSize(1610612736)).toBe("1.5 GB");
  expect(formatSize(734003200)).toBe("700.0 MB");
  expect(formatSize(1536)).toBe("1.5 KB");
  expect(formatSize(12)).toBe("12 B");
  expect(formatSize(5 * 1024 ** 4)).toBe("5.0 TB");
});

test("position in a film as a clock", () => {
  expect(formatClock(65)).toBe("1:05");
  expect(formatClock(3725)).toBe("1:02:05");
  expect(formatClock(0)).toBe("0:00");
});
