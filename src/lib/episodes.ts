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
