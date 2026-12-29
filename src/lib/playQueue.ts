import { useNavigate } from "react-router";
import type { MovieFile, PlaybackInfo, Settings } from "./api";

export interface PlayRequest {
  movieId: string;
  /** One of the film's files. Left out, the backend picks the best one that is there. */
  mediaId?: string;
  /** Go on where the film was left, or start over. Left out, the user's settings decide. */
  resume?: boolean;
  /** Films of the list the user came from, for previous and next. */
  queue: string[];
}

/** The file watched last goes on, if it can play. Otherwise the first one: playable and sharpest. */
export function fileToPlay(files: MovieFile[]): MovieFile | undefined {
  const watched = files
    .filter((file) => file.lastWatchedAt && file.status === "available")
    .sort((a, b) => b.lastWatchedAt!.localeCompare(a.lastWatchedAt!));
  return watched[0] ?? files[0];
}

/** The second to start at, or `ask` when the user wants to choose each time. */
export function startOf(saved: number, resume: boolean | undefined, setting: Settings["resume"]): number | "ask" {
  if (resume !== undefined || saved === 0 || setting === "always") return saved;
  return setting === "ask" ? "ask" : 0;
}

/** The films before and after this one. */
export function neighbors(queue: string[], id: string): { prev?: string; next?: string } {
  const index = queue.indexOf(id);
  return index < 0 ? {} : { prev: queue[index - 1], next: queue[index + 1] };
}

/**
 * What the previous or next button opens. A series stays with its episodes, a film follows the list.
 * `info` is what plays now, or null while nobody knows yet.
 */
export function step(request: PlayRequest, info: PlaybackInfo | null, to: "previous" | "next"): PlayRequest | undefined {
  const { queue, movieId } = request;
  if (info?.kind === "series") {
    const mediaId = info[to];
    return mediaId === null ? undefined : { movieId, mediaId, queue };
  }
  // A single file may be an episode.
  if (!info && request.mediaId) return undefined;
  const { prev, next } = neighbors(queue, movieId);
  const title = to === "next" ? next : prev;
  return title === undefined ? undefined : { movieId: title, queue };
}

/** Opens the player. `replace` swaps the film, so Back still leads to where the first one was opened. */
export function useOpenPlayer() {
  const navigate = useNavigate();
  return (request: PlayRequest, replace = false) => void navigate("/player", { state: request, replace });
}
