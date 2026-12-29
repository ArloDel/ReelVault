import { useId, useState, type SubmitEvent } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "react-router";
import { Modal } from "@/components/common/Modal";
import { Poster } from "@/components/movie-card/Poster";
import { Button, buttonVariants } from "@/components/ui/button";
import { setMovieDialog } from "@/hooks/useMovieDialog";
import { useMovie, useMovieAction } from "@/hooks/useMovies";
import { applyCandidate, searchCandidates, type AppError, type Candidate, type MovieDetail } from "@/lib/api";
import { errorText, t, tKind } from "@/lib/i18n";
import { fieldError, toPatch } from "@/lib/metadataForm";
import { cn } from "@/lib/utils";
import { inputClass } from "./EditMetadataDialog";

const KEY_ERRORS = ["TMDB_KEY_MISSING", "TMDB_KEY_INVALID"];

/** Finds the film on TMDB, with another title or year if needed, and lets the user pick the right one. */
export function MatchDialog({ movieId, onClose }: { movieId: string; onClose: () => void }) {
  const movie = useMovie(movieId);
  return movie.data ? <Match movie={movie.data} onClose={onClose} /> : null;
}

function Match({ movie, onClose }: { movie: MovieDetail; onClose: () => void }) {
  const id = useId();
  const [title, setTitle] = useState(movie.title);
  const [year, setYear] = useState(String(movie.releaseYear ?? ""));
  const [checked, setChecked] = useState(false);
  const [asked, setAsked] = useState({ title: movie.title, year: movie.releaseYear });
  const [picked, setPicked] = useState(movie.tmdbId);
  const apply = useMovieAction();
  const found = useQuery<Candidate[], AppError>({
    queryKey: ["candidates", movie.kind, asked],
    queryFn: () => searchCandidates(movie.kind, asked.title, asked.year),
    retry: false,
    staleTime: 5 * 60_000,
    refetchOnWindowFocus: false,
  });
  const choice = found.data?.find((film) => film.id === picked);
  const titleError = checked && fieldError("title", title);
  const yearError = checked && fieldError("releaseYear", year);

  function search(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    setChecked(true);
    if (fieldError("title", title)) return document.getElementById(`${id}title`)?.focus();
    if (fieldError("releaseYear", year)) return document.getElementById(`${id}year`)?.focus();
    const next = { title: title.trim(), year: toPatch({ releaseYear: year }).releaseYear ?? null };
    if (next.title === asked.title && next.year === asked.year) void found.refetch();
    else setAsked(next);
  }

  return (
    <Modal
      title={t("match.heading")}
      onClose={onClose}
      className="h-[42rem] max-h-[calc(100%-3rem)] max-w-2xl flex-col overflow-hidden p-0 open:flex [&>h2]:px-6 [&>h2]:pt-6"
    >
      {movie.files[0] && (
        <p className="px-6 pt-1 text-sm break-all text-muted-foreground">
          {t("match.file", { name: movie.files[0].fileName })}
        </p>
      )}
      <form noValidate onSubmit={search} className="flex items-start gap-3 px-6 py-4">
        <div className="min-w-0 flex-1">
          <label htmlFor={`${id}title`} className="mb-1 block text-sm">
            {t("edit.title")}
          </label>
          <input
            id={`${id}title`}
            value={title}
            autoComplete="off"
            aria-invalid={!!titleError}
            aria-describedby={`${id}error`}
            className={inputClass}
            onChange={(e) => setTitle(e.target.value)}
          />
        </div>
        <div className="w-24">
          <label htmlFor={`${id}year`} className="mb-1 block text-sm">
            {t("edit.releaseYear")}
          </label>
          <input
            id={`${id}year`}
            value={year}
            inputMode="numeric"
            autoComplete="off"
            aria-invalid={!!yearError}
            aria-describedby={`${id}error`}
            className={inputClass}
            onChange={(e) => setYear(e.target.value)}
          />
        </div>
        <Button type="submit" variant="outline" className="mt-6" disabled={found.isFetching}>
          {t("match.search")}
        </Button>
      </form>
      <p id={`${id}error`} className="px-6 text-sm text-destructive not-empty:pb-4">
        {titleError ? t(titleError) : yearError ? t(yearError) : null}
      </p>

      <div className="min-h-0 flex-1 overflow-y-auto border-y" aria-busy={found.isFetching}>
        {found.isFetching ? (
          <p role="status" className="p-6 text-sm text-muted-foreground">
            {t("match.searching")}
          </p>
        ) : found.error && KEY_ERRORS.includes(found.error.code) ? (
          <div className="p-6">
            <p role="alert" className="text-sm">
              {errorText(found.error)}
            </p>
            <Link to="/settings#tmdb-key" onClick={onClose} className={cn(buttonVariants(), "mt-4")}>
              {t("notice.no_key.action")}
            </Link>
          </div>
        ) : found.error ? (
          <p role="alert" className="p-6 text-sm text-destructive">
            {errorText(found.error)}
          </p>
        ) : found.data?.length ? (
          <fieldset>
            <legend className="sr-only">{tKind(movie.kind, "match.results")}</legend>
            <div className="divide-y">
              {found.data.map((film) => (
                <Result key={film.id} film={film} picked={film.id === picked} onPick={() => setPicked(film.id)} />
              ))}
            </div>
          </fieldset>
        ) : (
          <p role="status" className="p-6 text-sm text-muted-foreground">
            {tKind(movie.kind, "match.nothing")}
          </p>
        )}
      </div>

      <div className="flex items-center gap-2 px-6 py-4">
        <Button variant="ghost" className="-ml-2.5" onClick={() => setMovieDialog({ kind: "edit", movieId: movie.id })}>
          {t("match.manual")}
        </Button>
        <p role="alert" className="min-w-0 flex-1 text-right text-sm text-destructive">
          {apply.error && errorText(apply.error)}
        </p>
        <Button variant="outline" onClick={onClose}>
          {t("common.cancel")}
        </Button>
        <Button
          disabled={!choice || found.isFetching || apply.isPending}
          onClick={() => apply.mutate(() => applyCandidate(movie.id, choice!.id), { onSuccess: onClose })}
        >
          {tKind(movie.kind, apply.isPending ? "match.applying" : "match.apply")}
        </Button>
      </div>
    </Modal>
  );
}

function Result({ film, picked, onPick }: { film: Candidate; picked: boolean; onPick: () => void }) {
  return (
    <label className="flex cursor-pointer gap-4 px-6 py-3 has-checked:bg-muted/50">
      <input
        type="radio"
        name="film"
        checked={picked}
        onChange={onPick}
        className="mt-0.5 size-4 shrink-0 accent-primary outline-none focus-visible:ring-3 focus-visible:ring-ring"
      />
      <Poster path={film.posterUrl} title={film.title} year={film.year} className="w-14 shrink-0 self-start rounded-md" />
      <div className="min-w-0 flex-1 text-sm">
        <p className="font-medium break-words">
          {film.title}
          {film.year && <span className="ml-2 font-normal text-muted-foreground tabular-nums">{film.year}</span>}
        </p>
        {film.originalTitle && film.originalTitle !== film.title && (
          <p className="text-muted-foreground">{film.originalTitle}</p>
        )}
        {film.overview && <p className="mt-1 line-clamp-2 text-muted-foreground">{film.overview}</p>}
      </div>
    </label>
  );
}
