import { beforeEach, expect, test } from "vitest";
import { setLanguage } from "./i18n";
import { trackLabels } from "./trackLabels";

beforeEach(() => setLanguage("en"));
const track = (id: number, lang?: string, title?: string) => ({ id, lang, title, selected: false });

test("a track is named by its language and title", () => {
  expect(trackLabels([track(1, "eng"), track(2, "ind", "Dub"), track(3, undefined, "Commentary")])).toEqual([
    { value: 1, label: "English" },
    { value: 2, label: "Indonesian, Dub" },
    { value: 3, label: "Commentary" },
  ]);
});

test("a track without a usable name gets its number", () => {
  const labels = trackLabels([track(1), track(2, "und"), track(3, "not a code")]);
  expect(labels.map((l) => l.label)).toEqual(["Track 1", "Track 2", "not a code"]);
});

test("tracks with the same name can be told apart", () => {
  const labels = trackLabels([track(1, "eng"), track(2, "en"), track(3, "ind")]);
  expect(labels.map((l) => l.label)).toEqual(["English (1)", "English (2)", "Indonesian"]);
});
