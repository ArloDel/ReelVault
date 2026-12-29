import { Clapperboard } from "lucide-react";
import { Link, useParams } from "react-router";
import { EmptyState } from "@/components/common/EmptyState";
import { ErrorState } from "@/components/common/ErrorState";
import { Button } from "@/components/ui/button";
import { useGenres } from "@/hooks/useMovies";
import { errorText, t } from "@/lib/i18n";
import { MoviesPage } from "@/pages/movies/MoviesPage";

/** Every genre in the library. Each one opens its own list. */
export function GenresPage() {
  const genres = useGenres();
  return (
    <>
      <h1 className="text-2xl font-semibold tracking-tight">{t("nav.genres")}</h1>
      {genres.isError && (
        <ErrorState title={t("genres.loadFailed")} description={errorText(genres.error)}>
          <Button variant="outline" onClick={() => void genres.refetch()}>
            {t("common.retry")}
          </Button>
        </ErrorState>
      )}
      {genres.data?.length === 0 && (
        <EmptyState icon={Clapperboard} title={t("genres.empty")} description={t("genres.emptyHint")} />
      )}
      <ul className="mt-6 grid grid-cols-[repeat(auto-fill,minmax(16rem,1fr))] gap-x-10">
        {genres.data?.map((genre) => (
          <li key={genre.id} className="border-b">
            <Link
              to={`/genres/${encodeURIComponent(genre.id)}`}
              className="flex items-baseline justify-between gap-4 rounded-md px-2 py-4 outline-none hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring"
            >
              <span className="text-xl font-medium tracking-tight">{genre.name}</span>
              <span className="text-sm text-muted-foreground tabular-nums">
                {t(genre.movieCount === 1 ? "titles.one" : "titles.count", { count: genre.movieCount })}
              </span>
            </Link>
          </li>
        ))}
      </ul>
    </>
  );
}

/** The films and series of one genre. */
export function GenrePage() {
  const { genreId = "" } = useParams();
  const genre = useGenres().data?.find(({ id }) => id === genreId);
  return (
    <MoviesPage
      key={genreId}
      // A name has no text of its own, so it shows as it is.
      title={genre?.name ?? ""}
      base={{ genreIds: [genreId] }}
      icon={Clapperboard}
      emptyTitle="genre.empty"
      emptyText="genre.emptyHint"
    />
  );
}
