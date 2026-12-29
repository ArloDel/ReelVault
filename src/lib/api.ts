import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface AppError {
  code: string;
  message: string;
}

/** Calls a Rust command. Always rejects with an AppError. */
export async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    if (typeof error === "object" && error !== null && "code" in error) throw error;
    // Tauri itself rejects with a plain string, e.g. for an unknown command.
    throw { code: "INTERNAL", message: String(error) } satisfies AppError;
  }
}

export interface ExcludedFolder {
  id: string;
  /** Relative to the library folder. */
  relPath: string;
}

export interface LibraryFolder {
  id: string;
  name: string;
  /** Current path, or the last known one while the drive is away. */
  path: string;
  /** offline: the drive is away. missing: the drive is here, the folder is not. */
  status: FileStatus;
  isEnabled: boolean;
  lastScannedAt: string | null;
  excluded: ExcludedFolder[];
}

/** Resolves to the folder id. Adding a removed folder brings it back with its history. */
export const addLibraryFolder = (path: string) => call<string>("add_library_folder", { path });
export const listLibraryFolders = () => call<LibraryFolder[]>("list_library_folders");
export const removeLibraryFolder = (folderId: string) => call<void>("remove_library_folder", { folderId });
export const setFolderEnabled = (folderId: string, enabled: boolean) =>
  call<void>("set_folder_enabled", { folderId, enabled });
export const addExcludedFolder = (folderId: string, path: string) =>
  call<ExcludedFolder>("add_excluded_folder", { folderId, path });
export const removeExcludedFolder = (id: string) => call<void>("remove_excluded_folder", { id });

export interface ScanFileError {
  path: string;
  code: string;
  message: string;
}

export interface ScanSummary {
  added: number;
  updated: number;
  unchanged: number;
  moved: number;
  missing: number;
  /** Files that could not be read or probed. Their films are still added. */
  errors: ScanFileError[];
}

export interface ScanProgress {
  folderId: string;
  done: number;
  total: number;
  currentFile: string;
}

/** A folder that could not be scanned. folderId is null when the whole library failed. */
export interface FolderError {
  folderId: string | null;
  code: string;
  message: string;
}

/** Starts a scan in the background: one folder, or every enabled folder. Rejects with SCAN_RUNNING. */
export const scanLibrary = (folderId?: string) => call<void>("scan_library", { folderId: folderId ?? null });
export const cancelScan = () => call<void>("cancel_scan");
/** Resolves to the folders whose drive came back. */
export const refreshAvailability = () => call<string[]>("refresh_availability");
/** Points a missing file at the place the user found it, keeping its history. */
export const relinkMedia = (mediaId: string, path: string) => call<void>("relink_media", { mediaId, path });

const on =
  <T>(event: string) =>
  (handler: (payload: T) => void): Promise<UnlistenFn> =>
    listen<T>(event, (e) => handler(e.payload));

export const onScanStarted = on<{ automatic: boolean }>("scan_started");
export const onScanProgress = on<ScanProgress>("scan_progress");
export const onScanError = on<FolderError>("scan_error");
export const onScanCompleted = on<{ summary: ScanSummary; automatic: boolean }>("scan_completed");
/** A drive left or came back, so films changed their status. */
export const onAvailabilityChanged = on<null>("availability_changed");

/** How the database came up. Rejects with DATABASE_UNAVAILABLE when it could not open at all. */
export type Startup = "normal" | "restored" | "reset";
export const databaseStatus = () => call<Startup>("database_status");

/** A file the user may need to fix. */
export interface ProblemFile {
  id: string;
  relPath: string;
  status: FileStatus;
  /** Set when FFprobe could not read the file. */
  probeError: string | null;
  movieTitle: string;
}

/** Files of one folder that are missing or could not be read, by path. */
export const listProblemFiles = (folderId: string) => call<ProblemFile[]>("list_problem_files", { folderId });

export type FileStatus = "available" | "offline" | "missing";
export type Kind = "movie" | "series";
export type Resolution = "sd" | "hd" | "fhd" | "uhd";
export type MovieSort =
  | "title_asc"
  | "title_desc"
  | "added_desc"
  | "added_asc"
  | "year_desc"
  | "rating_desc"
  | "watched_desc";

/** What to list. Filters combine with AND; anything left out does not limit the result. */
export interface MovieQuery {
  /** Every word must match the start of a word in title, year, genre, director or cast. */
  text?: string;
  /** Films with at least one of these genres. */
  genreIds?: string[];
  yearMin?: number;
  yearMax?: number;
  ratingMin?: number;
  /** Minutes. */
  runtimeMin?: number;
  runtimeMax?: number;
  resolution?: Resolution;
  favorites?: boolean;
  watchlist?: boolean;
  /** Played at least once, however long ago. */
  recentlyWatched?: boolean;
  /** Added in the last 30 days. */
  recentlyAdded?: boolean;
  /** Films the lookup could not settle: several results fit, or none. */
  needsReview?: boolean;
  /** Default: films and series. */
  kind?: Kind;
  /** Default: title_asc. */
  sort?: MovieSort;
  /** Default: every film. */
  limit?: number;
  offset?: number;
}

export interface EpisodeNumber {
  /** 0 holds the specials. */
  season: number;
  number: number;
  /** The last one, when a file holds more than one. */
  numberEnd: number | null;
}

export interface MovieCard {
  id: string;
  kind: Kind;
  title: string;
  releaseYear: number | null;
  /** Minutes. */
  runtime: number | null;
  rating: number | null;
  posterPath: string | null;
  /** Of the best file: available, else offline, else missing. */
  status: FileStatus;
  /** Of the file watched last. Null when the film was never played. For a series: of the next episode. */
  positionSec: number | null;
  durationSec: number | null;
  /** For a series: every regular episode is. */
  completed: boolean;
  favorite: boolean;
  inWatchlist: boolean;
  /** Without specials and extras. 0 for a film. */
  episodeCount: number;
  watchedCount: number;
  /** Null for a film, and for a series with nothing but extras. */
  nextEpisode: EpisodeNumber | null;
}

export interface MoviePage {
  items: MovieCard[];
  /** All matches, not only this page. */
  total: number;
}

export interface Genre {
  id: string;
  name: string;
}

export interface MovieFile {
  id: string;
  folderId: string;
  /** Current place, or the last known one while the drive is away. */
  path: string;
  fileName: string;
  fileSize: number;
  modifiedAt: string;
  container: string | null;
  durationSec: number | null;
  width: number | null;
  height: number | null;
  videoCodec: string | null;
  audioCodec: string | null;
  status: FileStatus;
  probeError: string | null;
  /** Null when this file was never played. */
  positionSec: number | null;
  completed: boolean;
  lastWatchedAt: string | null;
}

/** One episode with all its files, or one extra. */
export interface Episode {
  /** 0 holds the specials. Null for most extras. */
  season: number | null;
  /** Null for an extra. */
  number: number | null;
  numberEnd: number | null;
  title: string | null;
  synopsis: string | null;
  /** Best file first, as in MovieDetail.files. */
  fileIds: string[];
  /** Of the best file. */
  status: FileStatus;
  /** Of the file watched last. Null when the episode was never played. */
  positionSec: number | null;
  durationSec: number | null;
  /** One finished file is enough. */
  completed: boolean;
  lastWatchedAt: string | null;
}

export interface MovieDetail {
  id: string;
  kind: Kind;
  title: string;
  originalTitle: string | null;
  releaseYear: number | null;
  synopsis: string | null;
  /** Minutes. */
  runtime: number | null;
  rating: number | null;
  genres: Genre[];
  directors: string[];
  cast: string[];
  posterPath: string | null;
  backdropPath: string | null;
  tmdbId: string | null;
  matchState: "pending" | "matched" | "needs_review" | "not_found" | "manual";
  /** Fields the user edited, which metadata lookups leave alone. */
  lockedFields: LockedField[];
  favorite: boolean;
  inWatchlist: boolean;
  hidden: boolean;
  addedAt: string;
  /** Playable files first, then the sharpest. */
  files: MovieFile[];
  /** Seasons first, then specials, then extras. Empty for a film. */
  episodes: Episode[];
  /** The one that Play starts. */
  nextEpisodeIndex: number | null;
}

export const getMovies = (query: MovieQuery) => call<MoviePage>("get_movies", { query });
export const getMovieDetail = (movieId: string) => call<MovieDetail>("get_movie_detail", { movieId });
/** Genres that have a film to show, by name. */
export const listGenres = () => call<(Genre & { movieCount: number })[]>("list_genres");
export const setFavorite = (movieId: string, value: boolean) => call<void>("set_favorite", { movieId, value });
export const setWatchlist = (movieId: string, value: boolean) => call<void>("set_watchlist", { movieId, value });
/** Takes a film out of every list. Its files and history stay. */
export const hideMovie = (movieId: string) => call<void>("hide_movie", { movieId });
export const unhideMovie = (movieId: string) => call<void>("unhide_movie", { movieId });
export const listHiddenMovies = () => call<MovieCard[]>("list_hidden_movies");

/** What the player needs to open a film. */
export interface PlaybackInfo {
  mediaFileId: string;
  movieId: string;
  kind: Kind;
  title: string;
  path: string;
  startSec: number;
  /** Null when nobody could tell yet. */
  durationSec: number | null;
  /** Null for a film, and for an extra of a series. */
  episode: (EpisodeNumber & { title: string | null }) | null;
  /** Files of the episodes around this one, for preparePlayback. */
  previous: string | null;
  next: string | null;
}

/**
 * Picks a file: the one asked for, else the one watched last (resume) or the sharpest (play).
 * Of a series, the episode that is next.
 * A running scan waits until endPlayback(). Rejects with DRIVE_OFFLINE or FILE_MISSING.
 */
export const preparePlayback = (movieId: string, resume: boolean, mediaId?: string) =>
  call<PlaybackInfo>("prepare_playback", { movieId, mediaId: mediaId ?? null, resume });
/** Takes the player's own numbers. The backend counts whole seconds. */
export const saveWatchProgress = (mediaId: string, positionSec: number, durationSec: number | null) =>
  call<void>("save_watch_progress", {
    mediaId,
    positionSec: Math.floor(positionSec),
    durationSec: durationSec === null ? null : Math.floor(durationSec),
  });
export const endPlayback = () => call<void>("end_playback");
/** Forgets how far a file was played. */
export const resetProgress = (mediaId: string) => call<void>("reset_progress", { mediaId });
/** Marks files as watched to the end, or as never played. */
export const setWatched = (mediaIds: string[], watched: boolean) => call<void>("set_watched", { mediaIds, watched });
/**
 * Puts files into a series, numbered from `first` in the order given. Files that are one episode now
 * stay one. Scans and lookups leave them there. Returns the id of the series.
 */
export const placeEpisodes = (
  mediaIds: string[],
  target: { seriesId: string } | { newTitle: string },
  season: number,
  first: number,
) => call<string>("place_episodes", { mediaIds, target, season, first });
/** Takes a file out of its series, as a film named after the file. Returns the id of the film. */
export const makeFilm = (mediaId: string) => call<string>("make_film", { mediaId });

/** Films started but not finished, the latest first. A series stays while an episode is left. */
export const getContinueWatching = () => call<MovieCard[]>("get_continue_watching");

export interface Settings {
  metadataEnabled: boolean;
  /** The key itself never leaves the backend. */
  hasTmdbKey: boolean;
  language: "id" | "en";
  theme: "dark" | "light";
  /** The page the app opens with. */
  landingPage: "home" | "movies" | "watchlist" | "favorites";
  scanOnStart: boolean;
  /** Scan when a drive is connected again. */
  scanOnReturn: boolean;
  playbackSpeed: number;
  /** A language code, or `file` for the track the file starts with. */
  audioLanguage: string;
  /** A language code, `app` for the language of the app, or `off`. */
  subtitleLanguage: string;
  /** What Play does with a film that was started. */
  resume: "always" | "ask" | "never";
  hardwareDecoding: boolean;
  /** Go on with the next episode when one ends. */
  autoNext: boolean;
}

export const getSettings = () => call<Settings>("get_settings");
/** Null goes back to the default, or removes the key. */
export const updateSetting = (
  key: Exclude<keyof Settings, "hasTmdbKey"> | "tmdbApiKey",
  value: string | number | boolean | null,
) =>
  call<void>("update_setting", { key, value });

/** Whether Windows opens the app when the user signs in. */
export const getOpenAtLogin = () => call<boolean>("get_open_at_login");
export const setOpenAtLogin = (on: boolean) => call<void>("set_open_at_login", { on });

export interface StorageInfo {
  databasePath: string;
  databaseBytes: number;
  /** Downloaded pictures. */
  cachePath: string;
  cacheBytes: number;
  lastBackupAt: string | null;
}

export const getStorageInfo = () => call<StorageInfo>("get_storage_info");
/** Shows the folder of the downloaded pictures, or of the database, in Explorer. */
export const openStorageFolder = (cache: boolean) => call<void>("open_storage_folder", { cache });
export const exportLibrary = (path: string) => call<void>("export_library", { path });
/** Films of the export that are not in this library are counted and left out. */
export const importLibrary = (path: string) =>
  call<{ matched: number; unmatched: number }>("import_library", { path });

/** A film TMDB found for a title. */
export interface Candidate {
  id: string;
  title: string;
  originalTitle: string | null;
  year: number | null;
  overview: string | null;
  posterUrl: string | null;
}

/** Edits to a film. A field left out stays as it is, null empties it. Changed fields are locked. */
export interface MoviePatch {
  title?: string;
  originalTitle?: string | null;
  releaseYear?: number | null;
  synopsis?: string | null;
  /** Minutes. */
  runtime?: number | null;
  rating?: number | null;
  genres?: string[];
  directors?: string[];
  cast?: string[];
}

export type ArtworkKind = "poster" | "backdrop";
export type LockedField = keyof MoviePatch | ArtworkKind;

/** Looks one film up right away, or puts the whole library in the queue. */
export const refreshMetadata = (movieId?: string) => call<void>("refresh_metadata", { movieId: movieId ?? null });
export const searchCandidates = (kind: Kind, title: string, year: number | null) =>
  call<Candidate[]>("search_candidates", { kind, title, year });
/** Other films that turn out to be the same one are merged into this film. */
export const applyCandidate = (movieId: string, candidateId: string) =>
  call<void>("apply_candidate", { movieId, candidateId });
export const updateMovieMetadata = (movieId: string, patch: MoviePatch) =>
  call<void>("update_movie_metadata", { movieId, patch });
/** Lets lookups change a field again. Its TMDB value comes back soon after. */
export const unlockField = (movieId: string, field: LockedField) => call<void>("unlock_field", { movieId, field });
/** Copies a JPG, PNG or WebP image of at most 10 MB. */
export const setCustomArtwork = (movieId: string, kind: ArtworkKind, path: string) =>
  call<void>("set_custom_artwork", { movieId, kind, path });
/** Deletes downloaded images. refreshMetadata() brings them back. */
export const clearArtworkCache = () => call<void>("clear_artwork_cache");

/** The queue ended when done equals total, or when there is an error. */
export const onMetadataProgress = on<{ done: number; total: number; error: AppError | null }>("metadata_progress");
export const onMovieUpdated = on<{ movieId: string }>("movie_updated");
