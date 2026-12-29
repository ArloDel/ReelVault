import type { Episode, EpisodeNumber, MovieFile } from "./api";
import { t } from "./i18n";

const numbers = (number: number, end: number | null) => (end === null ? String(number) : `${number}-${end}`);

/** Where an episode belongs, such as `M1 E5`. */
export function episodeCode({ season, number, numberEnd }: EpisodeNumber): string {
  return t(season === 0 ? "episode.special" : "episode.code", { season, number: numbers(number, numberEnd) });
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
  if (episode.number !== null) return t("episode.name", { number: numbers(episode.number, episode.numberEnd) });
  return files.find((file) => file.id === episode.fileIds[0])?.fileName ?? "";
}

/** This episode and all before it. Seasons follow each other; specials and extras each keep to themselves. */
export function upTo(episodes: Episode[], episode: Episode): Episode[] {
  const line = ({ season, number }: Episode) => (number === null ? "extra" : season === 0 ? "special" : "regular");
  return episodes.slice(0, episodes.indexOf(episode) + 1).filter((other) => line(other) === line(episode));
}
