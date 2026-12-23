import { useSyncExternalStore } from "react";
import type { MovieCard } from "@/lib/api";

type Hidden = Pick<MovieCard, "id" | "title"> | null;

let last: Hidden = null;
const listeners = new Set<() => void>();

/** Remembers the film hidden last, so any page can offer to bring it back. */
export function setLastHidden(movie: Hidden) {
  last = movie;
  for (const listener of listeners) listener();
}

export function useLastHidden(): Hidden {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => last,
  );
}
