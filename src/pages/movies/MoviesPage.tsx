import type { LucideIcon } from "lucide-react";
import { CircleCheck, SearchX } from "lucide-react";
import { useSearchParams } from "react-router";
import { EmptyState } from "@/components/common/EmptyState";
import { ClearFilters, FilterBar } from "@/components/common/FilterBar";
import { MovieGrid } from "@/components/common/MovieGrid";
import { useMovies } from "@/hooks/useMovies";
import type { MovieQuery } from "@/lib/api";
import { t } from "@/lib/i18n";
import { FILTER_KEYS, toMovieQuery } from "@/lib/movieFilters";
import { NeedsReview } from "./NeedsReview";

/** A searchable wall of films: all of them, or the part that `base` picks, such as the watchlist. */
export function MoviesPage({
  title,
  base = {},
  icon,
  emptyTitle,
  emptyText,
}: {
  title: string;
  base?: MovieQuery;
  icon: LucideIcon;
  emptyTitle: string;
  emptyText: string;
}) {
  const [params] = useSearchParams();
  const query = { ...base, ...toMovieQuery(params) };
  const total = useMovies(query).data?.total;

  return (
    <div className="flex h-full flex-col gap-6">
      <header className="flex items-baseline gap-3">
        <h1 className="text-2xl font-semibold tracking-tight">{t(title)}</h1>
        {total !== undefined && (
          <p role="status" className="text-sm text-muted-foreground tabular-nums">
            {t(total === 1 ? "movies.one" : "movies.count", { count: total })}
          </p>
        )}
        <NeedsReview base={base} />
      </header>
      <FilterBar base={base} />
      <MovieGrid
        query={query}
        empty={
          FILTER_KEYS.filter((key) => params.has(key)).join() === "review" ? (
            <EmptyState icon={CircleCheck} title={t("review.empty")} description={t("review.emptyHint")}>
              <ClearFilters />
            </EmptyState>
          ) : FILTER_KEYS.some((key) => params.has(key)) ? (
            <EmptyState icon={SearchX} title={t("movies.noMatch")} description={t("movies.noMatchHint")}>
              <ClearFilters />
            </EmptyState>
          ) : (
            <EmptyState icon={icon} title={t(emptyTitle)} description={t(emptyText)} />
          )
        }
      />
    </div>
  );
}
