import { useNavigate } from "react-router";
import type { Settings } from "./api";

export interface PlayRequest {
  movieId: string;
  /** One of the film's files. Left out, the backend picks the best one that is there. */
  mediaId?: string;
  /** Go on where the film was left, or start over. Left out, the user's settings decide. */
  resume?: boolean;
  /** Films of the list the user came from, for previous and next. */
  queue: string[];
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

/** Opens the player. `replace` swaps the film, so Back still leads to where the first one was opened. */
export function useOpenPlayer() {
  const navigate = useNavigate();
  return (request: PlayRequest, replace = false) => void navigate("/player", { state: request, replace });
}
