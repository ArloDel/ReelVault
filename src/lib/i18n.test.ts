import { expect, test } from "vitest";
import { errorText, setLanguage, t, tKind } from "./i18n";

test("translates per language and falls back to the key", () => {
  setLanguage("id");
  expect(t("nav.home")).toBe("Beranda");
  setLanguage("en");
  expect(t("nav.home")).toBe("Home");
  expect(t("no.such.key")).toBe("no.such.key");
});

test("fills values into the text", () => {
  setLanguage("en");
  expect(t("scan.progress", { done: 3, total: 8 })).toBe("3 of 8");
  expect(t("no.such.key", { done: 3 })).toBe("no.such.key");
});

test("names an error by its code, else keeps its message", () => {
  setLanguage("en");
  expect(errorText({ code: "SCAN_RUNNING", message: "x" })).toBe(t("error.SCAN_RUNNING"));
  expect(errorText({ code: "SOMETHING_NEW", message: "Disk on fire" })).toBe("Disk on fire");
});

test("a text reads differently for a series only where it has to", () => {
  setLanguage("id");
  expect(tKind("movie", "detail.director")).toBe("Sutradara");
  expect(tKind("series", "detail.director")).toBe("Kreator");
  expect(tKind("series", "detail.cast")).toBe("Pemeran");
});
