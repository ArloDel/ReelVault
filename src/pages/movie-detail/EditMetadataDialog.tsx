import { useId, useState, type ReactNode, type SubmitEvent } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { Lock } from "lucide-react";
import { Modal } from "@/components/common/Modal";
import { Poster } from "@/components/movie-card/Poster";
import { Button } from "@/components/ui/button";
import { setMovieDialog } from "@/hooks/useMovieDialog";
import { useMovie, useMovieAction } from "@/hooks/useMovies";
import {
  setCustomArtwork,
  unlockField,
  updateMovieMetadata,
  type ArtworkKind,
  type LockedField,
  type MovieDetail,
} from "@/lib/api";
import { errorText, t, tKind } from "@/lib/i18n";
import { fieldError, toForm, toPatch, type MetadataForm } from "@/lib/metadataForm";

const FIELDS: { name: keyof MetadataForm; rows?: number; inputMode?: "numeric" | "decimal"; className: string }[] = [
  { name: "title", className: "col-span-6" },
  { name: "originalTitle", className: "col-span-6" },
  { name: "releaseYear", inputMode: "numeric", className: "col-span-2" },
  { name: "runtime", inputMode: "numeric", className: "col-span-2" },
  { name: "rating", inputMode: "decimal", className: "col-span-2" },
  { name: "synopsis", rows: 5, className: "col-span-6" },
  { name: "genres", rows: 4, className: "col-span-3" },
  { name: "directors", rows: 4, className: "col-span-3" },
  { name: "cast", rows: 6, className: "col-span-6" },
];

export const inputClass =
  "w-full rounded-lg border border-input bg-input/30 px-2.5 py-1.5 text-sm outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 aria-invalid:border-destructive";

/** Edits what the app says about a film. What the user changes is locked, so lookups leave it alone. */
export function EditMetadataDialog({ movieId, onClose }: { movieId: string; onClose: () => void }) {
  const movie = useMovie(movieId);
  if (movie.data) return <EditForm movie={movie.data} onClose={onClose} />;
  if (!movie.isError) return null;
  return (
    <Modal title={t("detail.loadFailed")} onClose={onClose}>
      <p className="mt-2 text-sm text-muted-foreground">{errorText(movie.error)}</p>
      <Button variant="outline" className="mt-6 ml-auto flex" onClick={onClose}>
        {t("common.close")}
      </Button>
    </Modal>
  );
}

function EditForm({ movie, onClose }: { movie: MovieDetail; onClose: () => void }) {
  const save = useMovieAction();
  const change = useMovieAction();
  // Only what the user typed, so a value that a lookup brings in still shows up in the other fields.
  const [draft, setDraft] = useState<Partial<MetadataForm>>({});
  const [checked, setChecked] = useState(false);
  const id = useId();
  const form = { ...toForm(movie), ...draft };
  const busy = save.isPending || change.isPending;
  const error = save.error ?? change.error;

  function submit(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    setChecked(true);
    const wrong = FIELDS.find(({ name }) => fieldError(name, form[name]));
    if (wrong) return document.getElementById(id + wrong.name)?.focus();
    save.mutate(() => updateMovieMetadata(movie.id, toPatch(draft)), { onSuccess: onClose });
  }

  const unlock = (field: LockedField) => {
    if (!movie.lockedFields.includes(field)) return null;
    return (
      <Button
        variant="ghost"
        size="xs"
        className="-my-1 text-muted-foreground"
        title={t("edit.lockedHint")}
        aria-label={t("edit.unlockField", { field: t(`edit.${field}`) })}
        disabled={busy}
        onClick={() => {
          setDraft(({ [field as keyof MetadataForm]: _, ...rest }) => rest);
          // The button goes away, so the keyboard goes on from the field.
          document.getElementById(id + field)?.focus();
          change.mutate(() => unlockField(movie.id, field));
        }}
      >
        <Lock aria-hidden />
        {t("edit.unlock")}
      </Button>
    );
  };

  const artwork = (kind: ArtworkKind, picture: ReactNode) => (
    <div>
      <div className="mb-1 flex items-center justify-between text-sm">
        <span>{t(`edit.${kind}`)}</span>
        {unlock(kind)}
      </div>
      {picture}
      <Button
        id={id + kind}
        variant="outline"
        size="sm"
        className="mt-2 w-full"
        disabled={busy}
        onClick={() =>
          change.mutate(async () => {
            const path = await open({ filters: [{ name: t("edit.images"), extensions: ["jpg", "jpeg", "png", "webp"] }] });
            if (path) await setCustomArtwork(movie.id, kind, path);
          })
        }
      >
        {t(`edit.pick.${kind}`)}
      </Button>
    </div>
  );

  return (
    <Modal
      title={t("edit.heading")}
      onClose={onClose}
      className="max-h-[calc(100%-3rem)] max-w-3xl flex-col overflow-hidden p-0 open:flex [&>h2]:px-6 [&>h2]:pt-6"
    >
      <p className="px-6 pt-1 pb-4 text-sm text-muted-foreground">{t("edit.hint")}</p>
      <form noValidate onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
        <div className="flex min-h-0 flex-1 flex-row-reverse gap-8 overflow-y-auto border-y p-6">
          <div className="grid min-w-0 flex-1 grid-cols-6 content-start gap-x-4 gap-y-5">
            {FIELDS.map(({ name, rows, inputMode, className }) => {
              const problem = checked && fieldError(name, form[name]);
              const props = {
                id: id + name,
                value: form[name],
                "aria-invalid": !!problem,
                "aria-describedby": problem ? `${id}${name}-error` : undefined,
                className: inputClass,
              };
              const onChange = (value: string) => setDraft((current) => ({ ...current, [name]: value }));
              return (
                <div key={name} className={className}>
                  <div className="mb-1 flex items-center justify-between text-sm">
                    <label htmlFor={id + name}>{tKind(movie.kind, `edit.${name}`)}</label>
                    {unlock(name)}
                  </div>
                  {rows ? (
                    <textarea {...props} rows={rows} onChange={(e) => onChange(e.target.value)} />
                  ) : (
                    <input {...props} inputMode={inputMode} autoComplete="off" onChange={(e) => onChange(e.target.value)} />
                  )}
                  {problem && (
                    <p id={`${id}${name}-error`} className="mt-1 text-sm text-destructive">
                      {t(problem)}
                    </p>
                  )}
                </div>
              );
            })}
          </div>
          <div className="w-44 shrink-0 space-y-6">
            {artwork("poster", <Poster path={movie.posterPath} title={movie.title} year={movie.releaseYear} />)}
            {artwork(
              "backdrop",
              movie.backdropPath ? (
                <img src={convertFileSrc(movie.backdropPath)} alt="" className="aspect-video w-full rounded-lg object-cover" />
              ) : (
                <div className="aspect-video rounded-lg bg-muted" />
              ),
            )}
            <p className="text-xs text-muted-foreground">{t("edit.imageHint")}</p>
          </div>
        </div>
        <div className="flex items-center gap-2 px-6 py-4">
          <Button
            variant="ghost"
            className="-ml-2.5"
            onClick={() => setMovieDialog({ kind: "match", movieId: movie.id })}
          >
            {t("match.heading")}
          </Button>
          <p role="alert" className="min-w-0 flex-1 text-right text-sm text-destructive">
            {error && errorText(error)}
          </p>
          <Button variant="outline" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button type="submit" disabled={busy}>
            {t("common.save")}
          </Button>
        </div>
      </form>
    </Modal>
  );
}
