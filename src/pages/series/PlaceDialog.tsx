import { useDeferredValue, useId, useState, type ReactNode, type SubmitEvent } from "react";
import { Plus } from "lucide-react";
import { useNavigate } from "react-router";
import { Modal } from "@/components/common/Modal";
import { Poster } from "@/components/movie-card/Poster";
import { Button } from "@/components/ui/button";
import { useMovie, useMovieAction, useMovies } from "@/hooks/useMovies";
import { placeEpisodes, type Episode, type MovieDetail } from "@/lib/api";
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
/** Picked when none of the series is right. */
const NEW = "new";

type Props = { movieId: string; mediaId?: string; onClose: () => void };

/** Gives the episode of a file another number, with the ones after it if the user wants. */
export function NumberDialog(props: Props) {
  return <PlaceDialog {...props} toSeries={false} />;
}

/** Puts a film, or the episode of a file, into another series or a new one. */
export function SeriesDialog(props: Props) {
  return <PlaceDialog {...props} toSeries />;
}

function PlaceDialog({ movieId, mediaId, toSeries, onClose }: Props & { toSeries: boolean }) {
  const title = useMovie(movieId).data;
  if (!title) return null;
  const holds = (episode: Episode) => episode.fileIds.includes(mediaId!);
  const season = groupSeasons(title.episodes).find(({ episodes }) => episodes.some(holds));
  // A scan can take the episode away.
  if (title.kind === "series" && !season) return null;
  const index = season?.episodes.findIndex(holds) ?? 0;
  return <Place title={title} season={season} index={index} toSeries={toSeries} onClose={onClose} />;
}

function Place({
  title,
  season: from,
  index,
  toSeries,
  onClose,
}: {
  title: MovieDetail;
  /** The season of the episode. A film has none. */
  season: Season | undefined;
  index: number;
  toSeries: boolean;
  onClose: () => void;
}) {
  const id = useId();
  const navigate = useNavigate();
  const save = useMovieAction();
  const [scope, setScope] = useState<Scope>("one");
  // Only what the user typed. The rest follows from what is picked.
  const [draft, setDraft] = useState<{ season?: string; first?: string }>({});
  const [search, setSearch] = useState("");
  const [picked, setPicked] = useState<string | null>(null);
  const [checked, setChecked] = useState(false);

  const newTitle = search.trim();
  const found = useMovies({ kind: "series", text: useDeferredValue(newTitle), limit: toSeries ? 50 : 0 });
  const choices = found.data?.items.filter((series) => series.id !== title.id) ?? [];
  // The backend never makes a second series with the same title.
  const isNew = newTitle && !found.data?.items.some((series) => series.title.toLowerCase() === newTitle.toLowerCase());
  const target = !toSeries
    ? { seriesId: title.id }
    : picked === NEW && isNew
      ? { newTitle }
      : choices.some((series) => series.id === picked)
        ? { seriesId: picked! }
        : null;
  const there = useMovie(target?.seriesId ?? title.id).data;

  const moved = from ? inScope(from.episodes, index, scope) : [];
  const files = from ? scopeFiles(from.episodes, index, scope) : title.files.map((file) => file.id);
  const others = (target?.seriesId && there?.episodes.filter((episode) => !moved.includes(episode))) || [];
  const season = draft.season ?? String(from?.season ?? 1);
  const toSeason = whole(season);
  const free = freeNumber(others, toSeason ?? 1);
  const first = draft.first ?? String(from && toSeason === from.season ? (moved[0].number ?? free) : free);
  const toFirst = whole(first);
  const wrong = (value: number | null) => value === null || Number.isNaN(value);
  const seasonWrong = checked && wrong(toSeason);
  const firstWrong = checked && wrong(toFirst);

  function submit(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    setChecked(true);
    if (!target) return document.getElementById(`${id}search`)?.focus();
    if (toSeason === null || wrong(toSeason)) return document.getElementById(`${id}season`)?.focus();
    if (toFirst === null || wrong(toFirst)) return document.getElementById(`${id}first`)?.focus();
    save.mutate(async () => {
      const series = await placeEpisodes(files, target, toSeason, toFirst);
      onClose();
      // A series that is left without files is gone, so nobody should come back to it.
      if (from && toSeries) void navigate(`/series/${series}`, { replace: files.length === title.files.length });
    });
  }

  return (
    <Modal title={t(toSeries ? "place.series" : "place.number")} onClose={onClose} className="max-w-md">
      <form noValidate onSubmit={submit}>
        {from ? (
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
        ) : (
          <p className="mt-1 text-sm break-words text-muted-foreground">{title.title}</p>
        )}
        {toSeries && (
          <div className="mt-4 text-sm">
            <label htmlFor={`${id}search`} className="mb-1 block">
              {t("place.search")}
            </label>
            <input
              id={`${id}search`}
              value={search}
              autoComplete="off"
              aria-invalid={checked && !target}
              aria-describedby={`${id}target`}
              className={inputClass}
              onChange={(e) => setSearch(e.target.value)}
            />
            <fieldset className="mt-2 h-52 overflow-y-auto rounded-lg border" aria-busy={found.isFetching}>
              <legend className="sr-only">{t("place.pick")}</legend>
              {choices.map((series) => (
                <Choice key={series.id} checked={picked === series.id} onPick={() => setPicked(series.id)}>
                  <Poster
                    path={series.posterPath}
                    title={series.title}
                    year={series.releaseYear}
                    className="w-7 shrink-0 rounded-sm"
                  />
                  <span className="min-w-0 truncate" title={series.title}>
                    {series.title}
                  </span>
                  <span className="text-muted-foreground tabular-nums">{series.releaseYear}</span>
                </Choice>
              ))}
              {isNew && (
                <Choice checked={picked === NEW} onPick={() => setPicked(NEW)}>
                  <Plus aria-hidden className="mx-1.5 size-4 shrink-0 text-muted-foreground" />
                  <span className="min-w-0 break-words">{t("place.new", { title: newTitle })}</span>
                </Choice>
              )}
              {!isNew && found.data && choices.length === 0 && (
                <p className="p-3 text-muted-foreground">{t("place.none")}</p>
              )}
            </fieldset>
            <p id={`${id}target`} className="text-destructive not-empty:mt-1">
              {checked && !target && t("place.error.target")}
            </p>
          </div>
        )}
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
            checked && <p className="text-destructive">{t("place.error.number")}</p>
          ) : (
            target && (
              <Result
                title={title}
                moved={moved}
                into={toSeries ? (target.newTitle ?? choices.find((series) => series.id === picked)?.title) : undefined}
                others={others}
                season={toSeason}
                first={toFirst}
              />
            )
          )}
        </div>
        <div className="mt-6 flex items-center justify-end gap-2">
          <p role="alert" className="min-w-0 flex-1 text-sm text-destructive">
            {save.error && errorText(save.error)}
          </p>
          <Button variant="outline" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button type="submit" disabled={save.isPending || (!!target?.seriesId && !there)}>
            {t("common.save")}
          </Button>
        </div>
      </form>
    </Modal>
  );
}

function Choice({ checked, onPick, children }: { checked: boolean; onPick: () => void; children: ReactNode }) {
  return (
    <label className="flex cursor-pointer items-center gap-3 px-3 py-1.5 has-checked:bg-muted/50">
      <input
        type="radio"
        name="target"
        checked={checked}
        onChange={onPick}
        className="size-4 shrink-0 accent-primary outline-none focus-visible:ring-3 focus-visible:ring-ring"
      />
      {children}
    </label>
  );
}

/** What will be where, and what the user may not expect of it. */
function Result({
  title,
  moved,
  into,
  others,
  season,
  first,
}: {
  title: MovieDetail;
  /** None for a film. */
  moved: Episode[];
  /** The other series it goes to. */
  into: string | undefined;
  /** The episodes that are there and stay there. */
  others: Episode[];
  season: number;
  first: number;
}) {
  const [start] = moved;
  const end = moved[moved.length - 1];
  const from = !start
    ? title.title
    : start.number !== null && end.number !== null
      ? episodeRange(start.season ?? 1, start.number, end.numberEnd ?? end.number)
      : moved.length === 1
        ? episodeName(start, title.files)
        : t("place.files", { count: moved.length });
  // ponytail: a film counts as one episode. The backend splits up the rare film that holds several.
  const last = first + Math.max(moved.length, 1) - 1;
  const to = episodeRange(season, first, last);
  const codes = taken(others, season, first, last).map(episodeCode);
  return (
    <>
      <p className="font-medium break-words tabular-nums">
        {t("place.result", { from, to: into ? `${into} ${to}` : to })}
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
