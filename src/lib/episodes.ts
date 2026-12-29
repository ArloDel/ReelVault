import type { Episode, EpisodeNumber, MovieFile } from "./api";
import { t } from "./i18n";

type Place = EpisodeNumber | Pick<Episode, "season" | "number" | "numberEnd">;

/** The number, or `5-6` when a file holds more than one. Empty for an extra. */
export function episodeNumber({ number, numberEnd }: Place): string {
  return [number, numberEnd].filter((n) => n !== null).join("-");
}

/** Where an episode belongs, such as `M1 E5`. Empty for an extra. */
export function episodeCode(place: Place): string {
  const { season, number } = place;
  if (season === null || number === null) return "";
  return t(season === 0 ? "episode.special" : "episode.code", { season, number: episodeNumber(place) });
}

export interface Season {
  /** 0 holds the specials, null the extras. */
  season: number | null;
  episodes: Episode[];
}

/** The episodes per season. Keeps their order: seasons first, then specials, then extras. */
export function groupSeasons(episodes: Episode[]): Season[] {
  const seasons: Season[] = [];
  for (const episode of episodes) {
    const season = episode.number === null ? null : episode.season;
    const last = seasons[seasons.length - 1];
    if (last?.season === season) last.episodes.push(episode);
    else seasons.push({ season, episodes: [episode] });
  }
  return seasons;
}

export function seasonName(season: number | null): string {
  if (season === null) return t("season.extras");
  return season === 0 ? t("season.specials") : t("season.name", { season });
}

/** The title from TMDB, else the number. An extra goes by its file name. */
export function episodeName(episode: Episode, files: MovieFile[]): string {
  if (episode.title) return episode.title;
  if (episode.number !== null) return t("episode.name", { number: episodeNumber(episode) });
  return files.find((file) => file.id === episode.fileIds[0])?.fileName ?? "";
}

/** This episode and all before it. Seasons follow each other; specials keep to themselves. */
export function upTo(episodes: Episode[], episode: Episode): Episode[] {
  const special = episode.season === 0;
  return episodes.slice(0, episodes.indexOf(episode) + 1).filter((other) => (other.season === 0) === special);
}

/** What a correction covers: the episode, all from it on, or its whole season. */
export type Scope = "one" | "rest" | "season";

/** Takes the episodes of one season. */
export function inScope(episodes: Episode[], index: number, scope: Scope): Episode[] {
  if (scope === "season") return episodes;
  return episodes.slice(index, scope === "one" ? index + 1 : undefined);
}

/** The files a correction covers, in the order of the episodes. */
export function scopeFiles(episodes: Episode[], index: number, scope: Scope): string[] {
  return inScope(episodes, index, scope).flatMap((episode) => episode.fileIds);
}

/** `M1 E25–E36`, or `M1 E5` when it is only one. */
export function episodeRange(season: number, first: number, last: number): string {
  const code = episodeCode({ season, number: first, numberEnd: null });
  return first === last ? code : `${code}–${season === 0 ? "" : "E"}${last}`;
}

/** The number after the last one of a season. */
export function freeNumber(episodes: Episode[], season: number): number {
  const taken = episodes.filter((episode) => episode.season === season).map((e) => e.numberEnd ?? e.number ?? 0);
  return Math.max(0, ...taken) + 1;
}

/** The episodes that already have a number from `first` to `last` in a season. */
export function taken(episodes: Episode[], season: number, first: number, last: number): Episode[] {
  return episodes.filter(
    ({ season: s, number, numberEnd }) =>
      s === season && number !== null && number <= last && (numberEnd ?? number) >= first,
  );
}

/** False when a number is missing in between, or a file holds two. New numbers have neither. */
export function inRow(episodes: Episode[]): boolean {
  const first = episodes[0]?.number ?? null;
  return first === null || episodes.every(({ number, numberEnd }, i) => number === first + i && numberEnd === null);
}
