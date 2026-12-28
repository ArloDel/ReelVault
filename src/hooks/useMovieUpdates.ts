import { useEffect } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { onAvailabilityChanged, onMovieUpdated } from "@/lib/api";

const LIST_DELAY = 3000;

/** Shows what a background lookup or drive check found, whichever page is open. */
export function useMovieUpdates() {
  const queryClient = useQueryClient();
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const listening = onMovieUpdated(({ movieId }) => {
      void queryClient.invalidateQueries({ queryKey: ["movie", movieId] });
      // A long queue changes a film every second. Lists follow at a calmer pace.
      timer ??= setTimeout(() => {
        timer = undefined;
        for (const key of ["movies", "genres"]) void queryClient.invalidateQueries({ queryKey: [key] });
      }, LIST_DELAY);
    });
    const drives = onAvailabilityChanged(() => void queryClient.invalidateQueries());
    return () => {
      clearTimeout(timer);
      void listening.then((stop) => stop());
      void drives.then((stop) => stop());
    };
  }, [queryClient]);
}
