import { useQuery } from "@tanstack/react-query";
import { Film } from "lucide-react";
import { Link } from "react-router";
import { Carousel } from "@/components/carousel/Carousel";
import { EmptyState } from "@/components/common/EmptyState";
import { ErrorState } from "@/components/common/ErrorState";
import { MovieCard } from "@/components/movie-card/MovieCard";
import { Button } from "@/components/ui/button";
import { useGenres, useMovies } from "@/hooks/useMovies";
import { useScrollMemory } from "@/hooks/useScrollMemory";
import { getContinueWatching, type AppError, type Genre, type MovieCard as Movie } from "@/lib/api";
import { pickHero } from "@/lib/hero";
import { errorText, t } from "@/lib/i18n";
import { Hero, HERO_HEIGHT } from "./Hero";

/** Films or genres in one row. */
const ROW = 20;

export function HomePage() {
  // The same list as the Movies page, so opening that one next takes no time.
  const all = useMovies({ kind: "movie" });
  const started = useQuery<Movie[], AppError>({ queryKey: ["movies", "continue"], queryFn: getContinueWatching });
  const added = useMovies({ sort: "added_desc", limit: ROW });
  const watched = useMovies({ recentlyWatched: true, sort: "watched_desc", limit: ROW });
  const watchlist = useMovies({ watchlist: true, limit: ROW });
  const genres = useGenres();

  const queries = [all, started, added, watched, watchlist, genres];
  const failed = queries.find((query) => query.isError && !query.data);
  if (failed) {
    return (
      <ErrorState title={t("home.loadFailed")} description={errorText(failed.error!)}>
        <Button variant="outline" onClick={() => queries.forEach((query) => query.isError && void query.refetch())}>
          {t("common.retry")}
        </Button>
      </ErrorState>
    );
  }
  // One paint with every row in place, instead of rows that push each other down.
  if (!started.data || !added.data || !watched.data || !watchlist.data || !genres.data) return null;
  if (added.data.total === 0) {
    return (
      <>
        <h1 className="text-2xl font-semibold tracking-tight">{t("nav.home")}</h1>
        <EmptyState icon={Film} title={t("movies.empty")} description={t("movies.emptyHint")} />
      </>
    );
  }
  return (
    <Dashboard
      hero={all.data && pickHero(all.data.items, new Date())}
      started={started.data.slice(0, ROW)}
      added={added.data.items}
      watched={watched.data.items}
      watchlist={watchlist.data.items}
      genres={[...genres.data].sort((a, b) => b.movieCount - a.movieCount).slice(0, ROW)}
    />
  );
}

function Dashboard({
  hero,
  started,
  added,
  watched,
  watchlist,
  genres,
}: {
  /** Undefined while the films are still loading: a large library takes longer than the rows. */
  hero: Movie | null | undefined;
  started: Movie[];
  added: Movie[];
  watched: Movie[];
  watchlist: Movie[];
  genres: (Genre & { movieCount: number })[];
}) {
  return (
    // Scrolls on its own, so a film opened from the bottom of Home does not open scrolled down.
    <div {...useScrollMemory<HTMLDivElement>("home")} className="-m-8 h-[calc(100%+4rem)] overflow-y-auto pb-8">
      <h1 className="sr-only">{t("nav.home")}</h1>
      {hero === undefined ? <div className={HERO_HEIGHT} /> : hero && <Hero movie={hero} />}
      <div className="mt-8 space-y-6">
        <MovieRow title={t("home.continue")} movies={started} continuing />
        <MovieRow title={t("home.added")} to="/recently-added" movies={added} />
        <MovieRow title={t("nav.recentlyWatched")} to="/recently-watched" movies={watched} />
        <MovieRow title={t("nav.watchlist")} to="/watchlist" movies={watchlist} />
        {genres.length > 0 && (
          <Carousel title={t("home.genres")} to="/genres" itemClassName="w-52">
            {genres.map((genre) => (
              <Link
                key={genre.id}
                to={`/genres/${encodeURIComponent(genre.id)}`}
                className="flex h-24 flex-col justify-between rounded-lg bg-card p-4 outline-none hover:bg-accent focus-visible:ring-3 focus-visible:ring-ring"
              >
                <span className="truncate text-xl font-medium tracking-tight">{genre.name}</span>
                <span className="text-sm text-muted-foreground tabular-nums">
                  {t(genre.movieCount === 1 ? "titles.one" : "titles.count", { count: genre.movieCount })}
                </span>
              </Link>
            ))}
          </Carousel>
        )}
      </div>
    </div>
  );
}

function MovieRow({
  title,
  to,
  movies,
  continuing,
}: {
  title: string;
  to?: string;
  movies: Movie[];
  continuing?: boolean;
}) {
  if (movies.length === 0) return null;
  const queue = movies.filter((movie) => movie.status === "available").map((movie) => movie.id);
  return (
    <Carousel title={title} to={to} itemClassName="w-40">
      {movies.map((movie) => (
        <MovieCard key={movie.id} movie={movie} queue={queue} continuing={continuing} />
      ))}
    </Carousel>
  );
}
