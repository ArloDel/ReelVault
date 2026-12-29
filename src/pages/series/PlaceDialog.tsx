import { useId, useState, type SubmitEvent } from "react";
import { Modal } from "@/components/common/Modal";
import { Button } from "@/components/ui/button";
import { useMovie, useMovieAction } from "@/hooks/useMovies";
import { placeEpisodes, type MovieDetail } from "@/lib/api";
import {
  episodeCode,
  episodeName,
  episodeRange,
  freeNumber,
  groupSeasons,
  inRow,
  inScope,
  scopeFiles,
  seasonName,
  taken,
  type Scope,
  type Season,
} from "@/lib/episodes";
import { errorText, t } from "@/lib/i18n";
import { whole } from "@/lib/metadataForm";
import { inputClass } from "@/pages/movie-detail/EditMetadataDialog";

const SCOPES: Scope[] = ["one", "rest", "season"];

/** Gives the episode of a file another number, with the ones after it if the user wants. */
export function PlaceDialog({ movieId, mediaId, onClose }: { movieId: string; mediaId?: string; onClose: () => void }) {
  const series = useMovie(movieId).data;
  const season = groupSeasons(series?.episodes ?? []).find(({ episodes }) =>
    episodes.some((episode) => episode.fileIds.includes(mediaId!)),
  );
  if (!series || !season) return null;
  const index = season.episodes.findIndex((episode) => episode.fileIds.includes(mediaId!));
  return <Place series={series} season={season} index={index} onClose={onClose} />;
}

function Place({
  series,
  season: from,
  index,
  onClose,
}: {
  series: MovieDetail;
  season: Season;
  index: number;
  onClose: () => void;
}) {
  const id = useId();
  const save = useMovieAction();
  const [scope, setScope] = useState<Scope>("one");
  // Only what the user typed. The rest follows from what is picked.
  const [draft, setDraft] = useState<{ season?: string; first?: string }>({});
  const [checked, setChecked] = useState(false);

  const moved = inScope(from.episodes, index, scope);
  const others = series.episodes.filter((episode) => !moved.includes(episode));
  const season = draft.season ?? String(from.season ?? 1);
  const toSeason = whole(season);
  const free = freeNumber(others, toSeason ?? 1);
  const first = draft.first ?? String(toSeason === from.season ? (moved[0].number ?? free) : free);
  const toFirst = whole(first);
  const wrong = (value: number | null) => value === null || Number.isNaN(value);
  const seasonWrong = checked && wrong(toSeason);
  const firstWrong = checked && wrong(toFirst);

  function submit(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    setChecked(true);
    if (toSeason === null || wrong(toSeason)) return document.getElementById(`${id}season`)?.focus();
    if (toFirst === null || wrong(toFirst)) return document.getElementById(`${id}first`)?.focus();
    save.mutate(async () => {
      await placeEpisodes(scopeFiles(from.episodes, index, scope), { seriesId: series.id }, toSeason, toFirst);
      onClose();
    });
  }

  return (
    <Modal title={t("place.number")} onClose={onClose} className="max-w-md">
      <form noValidate onSubmit={submit}>
        <fieldset className="mt-4 text-sm">
          <legend className="mb-1">{t("place.what")}</legend>
          {SCOPES.map((value) => (
            <label key={value} className="flex cursor-pointer items-center gap-3 py-1.5">
              <input
                type="radio"
                name="scope"
                checked={scope === value}
                onChange={() => setScope(value)}
                className="size-4 shrink-0 accent-primary outline-none focus-visible:ring-3 focus-visible:ring-ring"
              />
              {t(`place.${value}`, {
                season: seasonName(from.season),
                count: inScope(from.episodes, index, value).length,
              })}
            </label>
          ))}
        </fieldset>
        <div className="mt-4 grid grid-cols-2 gap-4">
          {(["season", "first"] as const).map((name) => (
            <div key={name}>
              <label htmlFor={id + name} className="mb-1 block text-sm">
                {t(`place.to.${name}`)}
              </label>
              <input
                id={id + name}
                value={name === "season" ? season : first}
                inputMode="numeric"
                autoComplete="off"
                aria-invalid={name === "season" ? seasonWrong : firstWrong}
                aria-describedby={`${id}result`}
                className={inputClass}
                onChange={(e) => setDraft((current) => ({ ...current, [name]: e.target.value }))}
              />
            </div>
          ))}
        </div>
        <div id={`${id}result`} role="status" className="mt-4 min-h-10 space-y-1 text-sm">
          {toSeason === null || toFirst === null || wrong(toSeason) || wrong(toFirst) ? (
            checked && <p className="text-destructive">{t("place.error")}</p>
          ) : (
            <Result series={series} moved={moved} others={others} season={toSeason} first={toFirst} />
          )}
        </div>
        <div className="mt-6 flex items-center justify-end gap-2">
          <p role="alert" className="min-w-0 flex-1 text-sm text-destructive">
            {save.error && errorText(save.error)}
          </p>
          <Button variant="outline" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button type="submit" disabled={save.isPending}>
            {t("common.save")}
          </Button>
        </div>
      </form>
    </Modal>
  );
}

/** What will be where, and what the user may not expect of it. */
function Result({
  series,
  moved,
  others,
  season,
  first,
}: {
  series: MovieDetail;
  moved: MovieDetail["episodes"];
  /** The episodes that are there and stay there. */
  others: MovieDetail["episodes"];
  season: number;
  first: number;
}) {
  const start = moved[0];
  const end = moved[moved.length - 1];
  const from =
    start.number !== null && end.number !== null
      ? episodeRange(start.season ?? 1, start.number, end.numberEnd ?? end.number)
      : moved.length === 1
        ? episodeName(start, series.files)
        : t("place.files", { count: moved.length });
  const last = first + moved.length - 1;
  const codes = taken(others, season, first, last).map(episodeCode);
  return (
    <>
      <p className="font-medium break-words tabular-nums">
        {t("place.result", { from, to: episodeRange(season, first, last) })}
      </p>
      {codes.length > 0 && (
        <p className="text-muted-foreground">
          {t("place.taken", { codes: codes.slice(0, 3).join(", ") + (codes.length > 3 ? ", …" : "") })}
        </p>
      )}
      {!inRow(moved) && <p className="text-muted-foreground">{t("place.gaps")}</p>}
    </>
  );
}
