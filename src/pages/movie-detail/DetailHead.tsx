import type { ReactNode } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { Bookmark, Heart, Pencil, Star } from "lucide-react";
import { Link } from "react-router";
import { Poster } from "@/components/movie-card/Poster";
import { Button } from "@/components/ui/button";
import { setMovieDialog } from "@/hooks/useMovieDialog";
import { useMovieAction } from "@/hooks/useMovies";
import { setFavorite, setWatchlist, type MovieDetail } from "@/lib/api";
import { formatRuntime } from "@/lib/format";
import { errorText, t, tKind } from "@/lib/i18n";
import { MatchNotice } from "./MatchNotice";

/** What is known about a film or series, with its artwork behind it. `children` are the buttons that play it. */
export function DetailHead({ movie, children }: { movie: MovieDetail; children: ReactNode }) {
  const action = useMovieAction();
  return (
    <>
      {movie.backdropPath && (
        <img
          src={convertFileSrc(movie.backdropPath)}
          alt=""
          className="absolute -inset-x-8 -top-8 -z-10 h-96 w-[calc(100%+4rem)] max-w-none mask-x-from-85% mask-b-from-20% object-cover opacity-25 dark:opacity-40"
          onError={(e) => (e.currentTarget.hidden = true)}
        />
      )}
      <div className="mt-6 flex gap-10">
        <Poster path={movie.posterPath} title={movie.title} year={movie.releaseYear} className="w-60 shrink-0 self-start" />
        <div className="min-w-0 flex-1">
          <h1 className="text-4xl leading-tight font-semibold tracking-tight text-balance break-words">{movie.title}</h1>
          {movie.originalTitle && movie.originalTitle !== movie.title && (
            <p className="mt-1 text-lg text-foreground/80">{movie.originalTitle}</p>
          )}
          <p className="mt-3 flex flex-wrap items-center gap-x-5 gap-y-1 text-foreground/80 tabular-nums">
            {movie.releaseYear && <span>{movie.releaseYear}</span>}
            {movie.runtime !== null && <span>{formatRuntime(movie.runtime)}</span>}
            {movie.rating !== null && (
              <span className="flex items-center gap-1.5">
                <Star className="size-3.5 fill-current" aria-hidden />
                <span className="sr-only">{t("movie.rating")}</span>
                {movie.rating.toFixed(1)}
              </span>
            )}
          </p>
          {movie.genres.length > 0 && (
            <ul className="mt-3 flex flex-wrap gap-x-4 gap-y-1">
              {movie.genres.map((genre) => (
                <li key={genre.id}>
                  <Link
                    to={`/genres/${encodeURIComponent(genre.id)}`}
                    className="rounded-sm underline decoration-muted-foreground/50 underline-offset-4 outline-none hover:decoration-current focus-visible:ring-3 focus-visible:ring-ring"
                  >
                    {genre.name}
                  </Link>
                </li>
              ))}
            </ul>
          )}

          <div className="mt-6 flex flex-wrap gap-2">
            {children}
            <Toggle
              on={movie.inWatchlist}
              icon={<Bookmark className={movie.inWatchlist ? "fill-current" : ""} aria-hidden />}
              label={t("nav.watchlist")}
              onClick={() => action.mutate(() => setWatchlist(movie.id, !movie.inWatchlist))}
            />
            <Toggle
              on={movie.favorite}
              icon={<Heart className={movie.favorite ? "fill-current" : ""} aria-hidden />}
              label={t("nav.favorites")}
              onClick={() => action.mutate(() => setFavorite(movie.id, !movie.favorite))}
            />
            <Button
              size="lg"
              variant="outline"
              className="px-3"
              onClick={() => setMovieDialog({ kind: "edit", movieId: movie.id })}
            >
              <Pencil aria-hidden />
              {t("edit.heading")}
            </Button>
          </div>
          {action.error && (
            <p role="alert" className="mt-3 text-sm text-destructive">
              {errorText(action.error)}
            </p>
          )}

          <MatchNotice movie={movie} />
          {movie.synopsis && <p className="mt-6 max-w-prose leading-relaxed select-text">{movie.synopsis}</p>}
          <dl className="mt-6 max-w-prose space-y-3 text-sm">
            <People label={tKind(movie.kind, "detail.director")} names={movie.directors} />
            <People label={t("detail.cast")} names={movie.cast} />
          </dl>
        </div>
      </div>
    </>
  );
}

function Toggle({ on, icon, label, onClick }: { on: boolean; icon: ReactNode; label: string; onClick: () => void }) {
  return (
    <Button size="lg" variant="outline" className="px-3" aria-pressed={on} onClick={onClick}>
      {icon}
      {label}
    </Button>
  );
}

function People({ label, names }: { label: string; names: string[] }) {
  if (names.length === 0) return null;
  return (
    <div>
      <dt className="text-muted-foreground">{label}</dt>
      <dd className="mt-0.5 select-text">{names.join(", ")}</dd>
    </div>
  );
}
