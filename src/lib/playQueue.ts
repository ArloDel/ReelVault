import { useNavigate } from "react-router";

export interface PlayRequest {
  movieId: string;
  /** One of the film's files. Left out, the backend picks the best one that is there. */
  mediaId?: string;
  /** Go on where the film was left, or start over. */
  resume: boolean;
  /** Films of the list the user came from, for previous and next. */
  queue: string[];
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
