import { useState, type ReactNode } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { ArrowLeft, Bookmark, Heart, Pencil, Play, RotateCcw, Star } from "lucide-react";
import { Link, useLocation, useNavigate, useParams } from "react-router";
import { ErrorState } from "@/components/common/ErrorState";
import { Poster } from "@/components/movie-card/Poster";
import { Button } from "@/components/ui/button";
import { setMovieDialog } from "@/hooks/useMovieDialog";
import { useMovie, useMovieAction } from "@/hooks/useMovies";
import { setFavorite, setWatchlist, type MovieDetail } from "@/lib/api";
import { formatClock, formatRuntime } from "@/lib/format";
import { errorText, t } from "@/lib/i18n";
import { useOpenPlayer } from "@/lib/playQueue";
import { FileList } from "./FileList";
import { MatchNotice } from "./MatchNotice";

export function MovieDetailPage() {
  const { movieId = "" } = useParams();
  const navigate = useNavigate();
  const movie = useMovie(movieId);

  return (
    <div className="relative isolate mx-auto max-w-5xl">
      <Button
        variant="ghost"
        className="-ml-2.5"
        // Opened from nowhere, such as a start page: go to the list instead of out of the app.
        onClick={() => void (window.history.state?.idx > 0 ? navigate(-1) : navigate("..", { relative: "path" }))}
      >
        <ArrowLeft aria-hidden />
        {t("common.back")}
      </Button>
      {movie.data && <Detail key={movie.data.id} movie={movie.data} />}
      {movie.isError && (
        <ErrorState title={t("detail.loadFailed")} description={errorText(movie.error)}>
          <Button variant="outline" onClick={() => void movie.refetch()}>
            {t("common.retry")}
          </Button>
        </ErrorState>
      )}
    </div>
  );
}

function Detail({ movie }: { movie: MovieDetail }) {
  const action = useMovieAction();
  // The file watched last goes on, if it can play. Otherwise the first one: playable and sharpest.
  const watched = movie.files
    .filter((file) => file.lastWatchedAt && file.status === "available")
    .sort((a, b) => b.lastWatchedAt!.localeCompare(a.lastWatchedAt!))[0];
  const [picked, setPicked] = useState<string>();
  const file = movie.files.find((f) => f.id === picked) ?? watched ?? movie.files[0];
  const openPlayer = useOpenPlayer();
  const queue: string[] = useLocation().state?.queue ?? [];
  // The file that is selected on this page, never another one.
  const play = (resume: boolean) => openPlayer({ movieId: movie.id, mediaId: file?.id, resume, queue });
  const resumeAt = file?.positionSec && !file.completed ? file.positionSec : null;

  return (
    <article>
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
                    to={`/movies?genre=${encodeURIComponent(genre.id)}`}
                    className="rounded-sm underline decoration-muted-foreground/50 underline-offset-4 outline-none hover:decoration-current focus-visible:ring-3 focus-visible:ring-ring"
                  >
                    {genre.name}
                  </Link>
                </li>
              ))}
            </ul>
          )}

          <div className="mt-6 flex flex-wrap gap-2">
            {resumeAt !== null && (
              <Button size="lg" className="px-4" onClick={() => play(true)}>
                <Play className="fill-current" aria-hidden />
                {t("detail.resume", { time: formatClock(resumeAt) })}
              </Button>
            )}
            <Button
              size="lg"
              className="px-4"
              variant={resumeAt !== null ? "outline" : "default"}
              disabled={!file}
              onClick={() => play(false)}
            >
              {resumeAt !== null ? <RotateCcw aria-hidden /> : <Play className="fill-current" aria-hidden />}
              {t(resumeAt !== null ? "detail.playFromStart" : "detail.play")}
            </Button>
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
            <People label={t("detail.director")} names={movie.directors} />
            <People label={t("detail.cast")} names={movie.cast} />
          </dl>
        </div>
      </div>

      {file && (
        <section className="mt-12">
          <h2 className="text-lg font-semibold tracking-tight">{t("detail.file")}</h2>
          <div className="mt-3">
            <FileList files={movie.files} selected={file.id} onSelect={setPicked} />
          </div>
        </section>
      )}
    </article>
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
