import { expect, test } from "vitest";
import { setLanguage, t } from "./i18n";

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
