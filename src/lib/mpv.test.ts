import { expect, test } from "vitest";
import type { Settings } from "./api";
import { initial, parseTracks, playerReducer, sameTrack, settingOptions, type PlayerEvent } from "./mpv";

const list = [
  { id: 1, type: "video", codec: "h264", selected: true },
  { id: 1, type: "audio", lang: "eng", codec: "aac", selected: false },
  { id: 2, type: "audio", lang: "ind", title: "Dub", codec: "aac", selected: true },
  { id: 1, type: "sub", lang: "eng", codec: "subrip", selected: true },
  { id: 2, type: "sub", title: "Dune.id.srt", codec: "subrip", external: true, selected: false },
];

test("tracks are split into audio and subtitles, with the active one marked", () => {
  expect(parseTracks(list)).toEqual({
    audio: [
      { id: 1, lang: "eng", title: undefined, selected: false },
      { id: 2, lang: "ind", title: "Dub", selected: true },
    ],
    subtitles: [
      { id: 1, lang: "eng", title: undefined, selected: true },
      { id: 2, lang: undefined, title: "Dune.id.srt", selected: false },
    ],
  });
});

test("the track of the last episode is found again in the next one", () => {
  const track = (id: number, lang?: string, title?: string) => ({ id, lang, title, selected: false });
  const picked = track(2, "ind", "Full");
  // The order differs per file, so the number says little.
  expect(sameTrack([track(1, "ind", "Signs"), track(2, "eng"), track(3, "ind", "Full")], picked)?.id).toBe(3);
  expect(sameTrack([track(1, "eng"), track(2, "jpn"), track(3, "ind", "Samudra 02")], picked)?.id).toBe(3);
  // Tracks that cannot be told apart: the number is all there is.
  expect(sameTrack([track(1), track(2)], track(2))?.id).toBe(2);
  expect(sameTrack([track(1, "ind"), track(2, "ind")], picked)?.id).toBe(2);
  expect(sameTrack([track(1, "eng"), track(2)], picked)).toBeUndefined();
  expect(sameTrack([track(1, "eng"), track(2, undefined, "Commentary")], track(2))).toBeUndefined();
});

test("no film means no tracks", () => {
  expect(parseTracks(null)).toEqual({ audio: [], subtitles: [] });
});

const change = (name: string, data: unknown) => ({ event: "property-change", name, data }) as PlayerEvent;
const run = (...events: PlayerEvent[]) => events.reduce(playerReducer, initial);
const loaded = { event: "file-loaded" } as PlayerEvent;

test("the position of the film before is not taken for the new one", () => {
  const before = run({ event: "loading" }, loaded, change("time-pos", 3600.7));
  expect(before.position).toBe(3600);
  const switching = [{ event: "loading" } as PlayerEvent, change("time-pos", 3601)].reduce(playerReducer, before);
  expect(switching.position).toBeNull();
  expect(playerReducer(playerReducer(switching, loaded), change("time-pos", 0.2)).position).toBe(0);
});

test("nothing changes within the same second", () => {
  const state = run({ event: "loading" }, loaded, change("time-pos", 5.1));
  expect(playerReducer(state, change("time-pos", 5.9))).toBe(state);
});

test("a file that cannot be played is reported, stopping one is not", () => {
  const end = (reason: string) => ({ event: "end-file", reason }) as PlayerEvent;
  expect(run({ event: "loading" }, end("error")).failed).toBe(true);
  expect(run({ event: "loading" }, end("stop")).failed).toBe(false);
  expect(run({ event: "loading" }, end("error"), { event: "loading" }).failed).toBe(false);
});

test("volume and speed stay when another film opens", () => {
  const state = run(change("volume", 40), change("speed", 1.5), change("duration", 7200), { event: "loading" });
  expect(state).toMatchObject({ volume: 40, speed: 1.5, duration: null });
});

test("jumps are counted, but not the one that opens the film", () => {
  const seek = { event: "seek" };
  expect(run({ event: "loading" }, seek, loaded, seek, seek).jumps).toBe(2);
});

const settings: Settings = {
  metadataEnabled: true,
  hasTmdbKey: false,
  language: "id",
  theme: "dark",
  landingPage: "home",
  autoNext: true,
  scanOnStart: true,
  scanOnReturn: true,
  playbackSpeed: 1,
  audioLanguage: "file",
  subtitleLanguage: "app",
  resume: "always",
  hardwareDecoding: true,
};

test("the player starts the way the user set it up", () => {
  const usual = settingOptions(settings);
  expect(usual).toEqual({ hwdec: "auto-safe", speed: 1, slang: "id,ind,in" });
  expect(settingOptions({ ...settings, language: "en" }).slang).toBe("en,eng");

  const changed = { ...settings, hardwareDecoding: false, playbackSpeed: 1.5, audioLanguage: "ja", subtitleLanguage: "off" };
  expect(settingOptions(changed)).toEqual({ hwdec: "no", speed: 1.5, alang: "ja,jpn", sid: "no" });
  expect(settingOptions({ ...settings, subtitleLanguage: "ko" }).slang).toBe("ko,kor");
  // A language this list does not know still works by its own code.
  expect(settingOptions({ ...settings, subtitleLanguage: "sv" }).slang).toBe("sv");
});
