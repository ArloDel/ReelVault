import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  getMovieDetail,
  getMovies,
  listGenres,
  type AppError,
  type MovieDetail,
  type MoviePage,
  type MovieQuery,
} from "@/lib/api";
import { useScan } from "./useScan";

/** Every film that matches. The old list stays on screen until the new one is here. */
// ponytail: loads the whole list at once, about 0.3 s for 10,000 films in a debug build. Ask for pages if that grows.
export function useMovies(query: MovieQuery) {
  const scan = useScan();
  return useQuery<MoviePage, AppError>({
    queryKey: ["movies", query],
    queryFn: () => getMovies(query),
    placeholderData: keepPreviousData,
    // Films show up while a first scan is still going.
    refetchInterval: scan.running ? 5000 : false,
  });
}

/** Every genre that has a film to show. */
export function useGenres() {
  return useQuery<Awaited<ReturnType<typeof listGenres>>, AppError>({ queryKey: ["genres"], queryFn: listGenres });
}

/** Everything about one film. */
export function useMovie(id: string) {
  return useQuery<MovieDetail, AppError>({
    queryKey: ["movie", id],
    queryFn: () => getMovieDetail(id),
    retry: (count, error) => error.code !== "MOVIE_UNKNOWN" && count < 3,
  });
}

/** Runs a step that changes films, then refreshes every place that shows them. */
export function useMovieAction() {
  const queryClient = useQueryClient();
  return useMutation<unknown, AppError, () => Promise<unknown>>({
    mutationFn: (step) => step(),
    onSettled: () =>
      Promise.all(["movies", "movie", "genres"].map((key) => queryClient.invalidateQueries({ queryKey: [key] }))),
  });
}
