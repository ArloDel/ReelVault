import { useSyncExternalStore } from "react";

/** edit: change the details by hand. match: pick the film on TMDB. */
type Dialog = { kind: "edit" | "match"; movieId: string } | null;

let current: Dialog = null;
const listeners = new Set<() => void>();

/** Opens a dialog about a film over whichever page is open, or closes it with null. */
export function setMovieDialog(dialog: Dialog) {
  current = dialog;
  for (const listener of listeners) listener();
}

export function useMovieDialog(): Dialog {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => current,
  );
}
