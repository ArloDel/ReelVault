import { expect, test } from "vitest";
import { setLanguage, t } from "./i18n";

test("translates per language and falls back to the key", () => {
  setLanguage("id");
  expect(t("nav.home")).toBe("Beranda");
  setLanguage("en");
  expect(t("nav.home")).toBe("Home");
  expect(t("no.such.key")).toBe("no.such.key");
});
