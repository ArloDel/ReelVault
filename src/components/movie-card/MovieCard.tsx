import type { ComponentProps } from "react";
import { Bookmark, Heart, Play, Star } from "lucide-react";
import { Link } from "react-router";
import { Button } from "@/components/ui/button";
import { useMovieAction } from "@/hooks/useMovies";
import { useSettings } from "@/hooks/useSettings";
import type { MovieCard as Movie } from "@/lib/api";
import { formatRuntime } from "@/lib/format";
import { errorText, t } from "@/lib/i18n";
import { useOpenPlayer } from "@/lib/playQueue";
import { cn } from "@/lib/utils";
import { MovieMenu } from "./MovieMenu";
import { Poster } from "./Poster";

/** Height of the two lines under the poster, in pixels. The grid needs it to place its rows. */
export const CAPTION_HEIGHT = 48;

/** One film. Click opens it, hover shows its length and Play, right click shows its menu. */
export function MovieCard({
  movie,
  queue,
  ...link
}: {
  movie: Movie;
  /** The list this card is in, for previous and next in the player. */
  queue: string[];
} & Omit<ComponentProps<typeof Link>, "to">) {
  const action = useMovieAction();
  const openPlayer = useOpenPlayer();
  const resumes = useSettings().data?.resume !== "never";
  const available = movie.status === "available";
  const runtime = formatRuntime(movie.runtime);
  const started = movie.positionSec !== null && movie.positionSec > 0 && !movie.completed;
  const watched = started && movie.durationSec ? Math.min(100, (movie.positionSec! / movie.durationSec) * 100) : null;

  return (
    <MovieMenu movie={movie} action={action}>
      <article className="group/card relative">
        <Link {...link} to={`/${movie.kind === "series" ? "series" : "movies"}/${movie.id}`} state={{ queue }} className="block rounded-lg outline-none">
          <Poster
            path={movie.posterPath}
            title={movie.title}
            year={movie.releaseYear}
            className={cn(
              "ring-offset-2 ring-offset-background group-has-[a:focus-visible]/card:ring-3 group-has-[a:focus-visible]/card:ring-ring",
              !available && "opacity-45",
            )}
          />
          {watched !== null && (
            <div
              className="absolute inset-x-2 h-1 overflow-hidden rounded-full bg-black/60 ring-1 ring-black/40"
              style={{ bottom: CAPTION_HEIGHT + 6 }}
            >
              <div className="h-full rounded-full bg-white" style={{ width: `${watched}%` }} />
              <span className="sr-only">{t("movie.watched", { percent: Math.round(watched) })}</span>
            </div>
          )}
          <div className="pt-2 text-sm leading-5" style={{ height: CAPTION_HEIGHT }}>
            <h3 className="truncate font-medium" title={movie.title}>
              {movie.title}
            </h3>
            {action.error ? (
              <p role="alert" className="truncate text-destructive" title={errorText(action.error)}>
                {errorText(action.error)}
              </p>
            ) : (
              <p className="flex items-center gap-2.5 text-muted-foreground">
                {movie.releaseYear && <span className="tabular-nums">{movie.releaseYear}</span>}
                {available && movie.rating !== null && (
                  <span className="flex items-center gap-1 tabular-nums">
                    <Star className="size-3 fill-current" aria-hidden />
                    <span className="sr-only">{t("movie.rating")}</span>
                    {movie.rating.toFixed(1)}
                  </span>
                )}
                {!available && <span className="truncate">{t(`movie.short.${movie.status}`)}</span>}
                <span className="ml-auto flex shrink-0 gap-1">
                  {movie.inWatchlist && <Bookmark className="size-3.5 fill-current" aria-label={t("nav.watchlist")} />}
                  {movie.favorite && <Heart className="size-3.5 fill-current" aria-label={t("nav.favorites")} />}
                </span>
              </p>
            )}
          </div>
        </Link>
        <div
          className="pointer-events-none absolute inset-x-0 flex items-end justify-between rounded-b-lg bg-linear-to-t from-black/80 to-transparent p-3 pt-10 text-white opacity-0 transition-opacity group-focus-within/card:opacity-100 group-hover/card:opacity-100 motion-reduce:transition-none"
          style={{ bottom: CAPTION_HEIGHT }}
        >
          <span className="text-sm tabular-nums">{runtime}</span>
          <Button
            size="icon-lg"
            className="pointer-events-auto rounded-full"
            aria-label={t(started && resumes ? "movie.resumeTitle" : "movie.playTitle", {
              title: movie.title,
            })}
            disabled={!available}
            onClick={() => openPlayer({ movieId: movie.id, queue })}
          >
            <Play className="fill-current" aria-hidden />
          </Button>
        </div>
      </article>
    </MovieMenu>
  );
}
