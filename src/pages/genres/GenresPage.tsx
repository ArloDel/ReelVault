import { useQuery } from "@tanstack/react-query";
import { Clapperboard } from "lucide-react";
import { Link } from "react-router";
import { EmptyState } from "@/components/common/EmptyState";
import { ErrorState } from "@/components/common/ErrorState";
import { Button } from "@/components/ui/button";
import { listGenres, type AppError } from "@/lib/api";
import { errorText, t } from "@/lib/i18n";

/** Every genre in the library. Each one opens the films page with that genre picked. */
export function GenresPage() {
  const genres = useQuery<Awaited<ReturnType<typeof listGenres>>, AppError>({
    queryKey: ["genres"],
    queryFn: listGenres,
  });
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
              to={`/movies?genre=${encodeURIComponent(genre.id)}`}
              className="flex items-baseline justify-between gap-4 rounded-md px-2 py-4 outline-none hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring"
            >
              <span className="text-xl font-medium tracking-tight">{genre.name}</span>
              <span className="text-sm text-muted-foreground tabular-nums">
                {t(genre.movieCount === 1 ? "movies.one" : "movies.count", { count: genre.movieCount })}
              </span>
            </Link>
          </li>
        ))}
      </ul>
    </>
  );
}
