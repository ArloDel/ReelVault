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

export const initial: PlayerState = { ...noFilm, paused: false, volume: 100, muted: false, speed: 1 };

/** An event from MPV, or `loading`: this app is about to change the film. */
export type PlayerEvent = { event: string; name?: string; data?: unknown; reason?: string };

export function playerReducer(state: PlayerState, { event, name, data, reason }: PlayerEvent): PlayerState {
  if (event === "loading") return { ...state, ...noFilm };
  if (event === "file-loaded") return { ...state, loaded: true };
  if (event === "playback-restart") return state.ready || !state.loaded ? state : { ...state, ready: true };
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
