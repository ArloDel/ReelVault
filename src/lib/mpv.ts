// The only file that talks to MPV. docs/spike-mpv.md says why it is written this way:
// never read with format "node", change properties with the "set" command, never overlap init and destroy.
import { useSyncExternalStore } from "react";
import { command, destroy, init, listenEvents, type MpvObservableProperty } from "tauri-plugin-libmpv-api";
import { getSettings, type Settings } from "./api";

export interface Track {
  id: number;
  title?: string;
  /** Language code as the file has it, e.g. `eng`. */
  lang?: string;
  selected: boolean;
}

export interface Tracks {
  audio: Track[];
  subtitles: Track[];
}

/** Sorts MPV's own track list. */
export function parseTracks(trackList: unknown): Tracks {
  const all = Array.isArray(trackList) ? (trackList as (Track & { type: string })[]) : [];
  const ofType = (type: string) =>
    all.filter((track) => track.type === type).map(({ id, title, lang, selected }) => ({ id, title, lang, selected }));
  return { audio: ofType("audio"), subtitles: ofType("sub") };
}

/** The track of another file that is most like the picked one. */
export function sameTrack(tracks: Track[], picked: Track): Track | undefined {
  const sameLanguage = tracks.filter((track) => track.lang === picked.lang);
  const same = sameLanguage.filter((track) => track.title === picked.title);
  const alike = same.length > 0 || !picked.lang ? same : sameLanguage;
  return alike.find((track) => track.id === picked.id) ?? alike[0];
}

export interface PlayerState {
  /** Whole seconds. Null until the film is open. */
  position: number | null;
  duration: number | null;
  paused: boolean;
  /** The last frame is on screen. */
  ended: boolean;
  /** The first picture is there. */
  ready: boolean;
  /** MPV could not play the file. */
  failed: boolean;
  /** 0 to 100. */
  volume: number;
  muted: boolean;
  speed: number;
  tracks: Tracks;
  /** The film is open, so positions are its own and not of the film before. */
  loaded: boolean;
  /** How often the user went to another place in a film. */
  jumps: number;
}

const noFilm = {
  position: null,
  duration: null,
  ended: false,
  ready: false,
  failed: false,
  tracks: { audio: [], subtitles: [] },
  loaded: false,
};

export const initial: PlayerState = { ...noFilm, paused: false, volume: 100, muted: false, speed: 1, jumps: 0 };

/** An event from MPV, or `loading`: this app is about to change the film. */
export type PlayerEvent = { event: string; name?: string; data?: unknown; reason?: string };

export function playerReducer(state: PlayerState, { event, name, data, reason }: PlayerEvent): PlayerState {
  if (event === "loading") return { ...state, ...noFilm };
  if (event === "file-loaded") return { ...state, loaded: true };
  if (event === "playback-restart") return state.ready || !state.loaded ? state : { ...state, ready: true };
  if (event === "seek") return state.loaded ? { ...state, jumps: state.jumps + 1 } : state;
  if (event === "end-file") return reason === "error" ? { ...state, failed: true } : state;
  if (event !== "property-change") return state;
  switch (name) {
    case "time-pos": {
      // Comes with every picture. Only a new second is worth drawing.
      if (!state.loaded || typeof data !== "number") return state;
      const position = Math.max(0, Math.floor(data));
      return position === state.position ? state : { ...state, position };
    }
    case "duration":
      return { ...state, duration: typeof data === "number" ? data : null };
    case "pause":
      return { ...state, paused: data === true };
    case "eof-reached":
      return { ...state, ended: data === true && state.loaded };
    case "volume":
      return typeof data === "number" ? { ...state, volume: Math.round(data) } : state;
    case "mute":
      return { ...state, muted: data === true };
    case "speed":
      return typeof data === "number" ? { ...state, speed: data } : state;
    case "track-list":
      return { ...state, tracks: parseTracks(data) };
    default:
      return state;
  }
}

const OBSERVED: MpvObservableProperty[] = [
  ["time-pos", "double", "none"],
  ["duration", "double", "none"],
  ["pause", "flag"],
  ["eof-reached", "flag", "none"],
  ["volume", "double"],
  ["mute", "flag"],
  ["speed", "double"],
  ["track-list", "node"],
];

let state = initial;

/** What the user picked since the player opened. The next file gets the same. Null means no subtitles. */
let picked: { audio?: Track; subtitles?: Track | null } = {};
/** What MPV does with subtitles when the user picked none. */
let subtitleSetting = "auto";
/** A file just opened, and its tracks are not looked at yet. */
let fresh = false;

/** MPV only keeps a choice when the next file has the very same tracks, so this looks for it. */
function pickAgain() {
  const { audio, subtitles } = state.tracks;
  if (!fresh || audio.length + subtitles.length === 0) return;
  fresh = false;
  const sound = picked.audio && sameTrack(audio, picked.audio);
  if (sound && !sound.selected) quietly(set("aid", sound.id));
  const text = picked.subtitles && sameTrack(subtitles, picked.subtitles);
  if (text && !text.selected) quietly(set("sid", text.id));
}

const listeners = new Set<() => void>();

function dispatch(event: PlayerEvent) {
  if (event.event === "file-loaded") fresh = true;
  const next = playerReducer(state, event);
  if (next === state) return;
  if (next.volume !== state.volume) localStorage.setItem("volume", String(next.volume));
  state = next;
  if (state.loaded) pickAgain();
  for (const listener of listeners) listener();
}

/** What the player is doing right now. */
export const playerState = () => state;

export function usePlayer(): PlayerState {
  return useSyncExternalStore((listener) => {
    listeners.add(listener);
    return () => listeners.delete(listener);
  }, playerState);
}

let queue: Promise<unknown> = Promise.resolve();
function enqueue(run: () => Promise<unknown>): Promise<void> {
  const done = queue.catch(() => {}).then(run);
  queue = done;
  return done.then(() => {});
}

export const SPEEDS = [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2];

/** Languages to choose from, with every code that files use for them. */
export const LANGUAGES: Record<string, string> = {
  ar: "ar,ara",
  de: "de,deu,ger",
  en: "en,eng",
  es: "es,spa",
  fr: "fr,fra,fre",
  hi: "hi,hin",
  id: "id,ind,in",
  it: "it,ita",
  ja: "ja,jpn",
  ko: "ko,kor",
  ms: "ms,msa,may",
  pt: "pt,por",
  ru: "ru,rus",
  th: "th,tha",
  tr: "tr,tur",
  vi: "vi,vie",
  zh: "zh,zho,chi",
};
const codes = (language: string) => LANGUAGES[language] ?? language;

/** What the user's settings mean to MPV. */
export function settingOptions(settings: Settings): Record<string, string | number> {
  const { audioLanguage, subtitleLanguage, language, hardwareDecoding, playbackSpeed } = settings;
  return {
    hwdec: hardwareDecoding ? "auto-safe" : "no",
    speed: playbackSpeed,
    ...(audioLanguage !== "file" && { alang: codes(audioLanguage) }),
    ...(subtitleLanguage === "off"
      ? { sid: "no" }
      : { slang: codes(subtitleLanguage === "app" ? language : subtitleLanguage) }),
  };
}

let listening: Promise<unknown> | undefined;
let open = false;
/** Whether MPV runs. While it does, the plugin closes it before it lets the window close. */
export const isOpen = () => open;

export function start(): Promise<void> {
  return enqueue(async () => {
    await (listening ??= listenEvents(dispatch as Parameters<typeof listenEvents>[0]));
    const options = settingOptions(await getSettings());
    subtitleSetting = String(options.sid ?? "auto");
    picked = {};
    await init({
      initialOptions: {
        vo: "gpu-next",
        "keep-open": "yes",
        "force-window": "yes",
        "osd-level": 0,
        "sub-auto": "exact",
        "volume-max": 100,
        volume: Number(localStorage.getItem("volume") ?? 100),
        ...options,
      },
      observedProperties: OBSERVED,
    });
    open = true;
  });
}

export function stop(): Promise<void> {
  return enqueue(() => {
    open = false;
    return destroy();
  });
}

/** Opens a film at a second. */
export function load(path: string, startSec: number): Promise<void> {
  dispatch({ event: "loading" });
  return enqueue(async () => {
    await set("video-aspect-override", "no");
    await set("panscan", 0);
    await set("pause", false);
    await set("sid", picked.subtitles === null ? "no" : subtitleSetting);
    await command("loadfile", [path, "replace", "-1", `start=${startSec}`]);
  });
}

/** Stops the film but keeps MPV for the next one. */
export function unload(): void {
  dispatch({ event: "loading" });
  enqueue(() => command("stop")).catch(() => {});
}

async function set(property: string, value: string | number | boolean) {
  await command("set", [property, typeof value === "boolean" ? (value ? "yes" : "no") : String(value)]);
}

/** For buttons and keys. MPV refuses some while no film is open, and then there is nothing to do. */
const quietly = (action: Promise<unknown>) => void action.catch(() => {});

export function togglePause() {
  if (state.ended) {
    seek(0);
    quietly(set("pause", false));
  } else quietly(command("cycle", ["pause"]));
}

export function seek(seconds: number) {
  if (!state.loaded) return;
  const target = Math.min(Math.max(seconds, 0), state.duration ?? seconds);
  // Shown at once, so the slider does not jump back under the pointer.
  dispatch({ event: "property-change", name: "time-pos", data: target });
  quietly(command("seek", [String(target), "absolute"]));
}

export const skip = (seconds: number) => seek((state.position ?? 0) + seconds);

export function setVolume(volume: number) {
  quietly(set("volume", Math.min(Math.max(volume, 0), 100)));
  if (state.muted) quietly(set("mute", false));
}

export const toggleMute = () => quietly(command("cycle", ["mute"]));
export const setSpeed = (speed: number) => quietly(set("speed", speed));
export function selectAudio(id: number) {
  picked.audio = state.tracks.audio.find((track) => track.id === id);
  quietly(set("aid", id));
}
/** Null turns subtitles off. */
export function selectSubtitle(id: number | null) {
  picked.subtitles = id === null ? null : state.tracks.subtitles.find((track) => track.id === id);
  quietly(set("sid", id ?? "no"));
}
/** The next file does not have this one, so there the settings decide. */
export function addSubtitle(path: string) {
  picked.subtitles = undefined;
  return command("sub-add", [path, "select"]);
}

/** Lifts subtitles above the controls while those are on screen. */
export const raiseSubtitles = (raised: boolean) => quietly(set("sub-pos", raised ? 84 : 100));

/** The film's own shape, the whole window with the edges cut off, or a fixed shape such as `16:9`. */
export function setAspect(aspect: string) {
  quietly(set("panscan", aspect === "fill" ? 1 : 0));
  quietly(set("video-aspect-override", aspect === "fill" || aspect === "original" ? "no" : aspect));
}
