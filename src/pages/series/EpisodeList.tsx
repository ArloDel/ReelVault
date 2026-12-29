import { memo, useDeferredValue, useRef, useState } from "react";
import { Menu } from "@base-ui/react/menu";
import { Check, CheckCheck, Ellipsis, Film, FolderInput, Info, ListChecks, ListOrdered, Play, Undo2 } from "lucide-react";
import { useNavigate } from "react-router";
import { Modal } from "@/components/common/Modal";
import { menuItemClass } from "@/components/movie-card/MovieMenu";
import { Button, buttonVariants } from "@/components/ui/button";
import { setMovieDialog } from "@/hooks/useMovieDialog";
import { useMovieAction } from "@/hooks/useMovies";
import { makeFilm, setWatched, type Episode, type MovieDetail } from "@/lib/api";
import { episodeCode, episodeName, episodeNumber, seasonName, upTo, type Season } from "@/lib/episodes";
import { formatClock } from "@/lib/format";
import { errorText, t } from "@/lib/i18n";
import { fileToPlay, useOpenPlayer } from "@/lib/playQueue";
import { cn } from "@/lib/utils";
import { FileFacts } from "@/pages/movie-detail/FileList";

const FIRST_ROWS = 50;

/** The episodes of one season. A click on a row plays it. Give it the season as its key. */
export function EpisodeList({ series, season, queue }: { series: MovieDetail; season: Season; queue: string[] }) {
  const openPlayer = useOpenPlayer();
  const navigate = useNavigate();
  const action = useMovieAction();
  // The first screen comes at once, the rest of a long season right after it.
  const episodes = useDeferredValue(season.episodes, season.episodes.slice(0, FIRST_ROWS));
  // One menu for every row: a thousand of them would make a long season slow.
  const [menu] = useState(() => Menu.createHandle<Episode>());
  const opener = useRef<HTMLElement>(null);
  const dialog = useRef<() => void>(null);
  const [details, setDetails] = useState<Episode | null>(null);

  const filesOf = (episode: Episode) => series.files.filter((file) => episode.fileIds.includes(file.id));
  const mark = (episodes: Episode[], watched: boolean) =>
    action.mutate(() => setWatched(episodes.flatMap((episode) => episode.fileIds), watched));
  const toFilm = ({ fileIds }: Episode) =>
    action.mutate(async () => {
      const films: string[] = [];
      for (const file of fileIds) films.push(await makeFilm(file));
      // A series that is left without files is gone, so nobody should come back to it.
      void navigate(`/movies/${films[0]}`, { replace: fileIds.length === series.files.length });
    });
  const place = (kind: "number" | "series", episode: Episode) => () => {
    dialog.current = () => setMovieDialog({ kind, movieId: series.id, mediaId: episode.fileIds[0] });
  };
  const seasonDone = season.episodes.every((episode) => episode.completed);

  return (
    <>
      {action.error && (
        <p role="alert" className="py-2 text-sm text-destructive">
          {errorText(action.error)}
        </p>
      )}
      <ul
        // One handler for every row, so a row is only drawn again when its episode changes.
        onClick={(event) => {
          const button = (event.target as HTMLElement).closest<HTMLElement>("[data-episode]");
          if (!button) return;
          const file = fileToPlay(filesOf(episodes[Number(button.dataset.episode)]));
          openPlayer({ movieId: series.id, mediaId: file?.id, queue });
        }}
      >
        {episodes.map((episode, index) => (
          <Row
            key={episode.fileIds[0]}
            index={index}
            episode={episode}
            name={episodeName(episode, series.files)}
            menu={menu}
          />
        ))}
      </ul>

      <Menu.Root
        handle={menu}
        onOpenChange={(_, { trigger }) => {
          opener.current = trigger as HTMLElement;
        }}
        // Only once the menu is gone, and with focus on its button, so the dialog can give it back.
        onOpenChangeComplete={(open) => {
          if (open || !dialog.current) return;
          opener.current?.focus();
          dialog.current();
          dialog.current = null;
        }}
      >
        {({ payload: episode }) => (
          <Menu.Portal>
            <Menu.Positioner align="end" sideOffset={4} className="z-50 outline-none">
              <Menu.Popup className="min-w-52 rounded-lg border bg-popover p-1 text-popover-foreground shadow-xl outline-none">
                {episode && (
                  <>
                    <Menu.Item className={menuItemClass} onClick={() => mark([episode], !episode.completed)}>
                      {episode.completed ? <Undo2 aria-hidden /> : <Check aria-hidden />}
                      {t(episode.completed ? "episode.unmark" : "episode.mark")}
                    </Menu.Item>
                    {episode.number !== null && (
                      <Menu.Item className={menuItemClass} onClick={() => mark(upTo(series.episodes, episode), true)}>
                        <ListChecks aria-hidden />
                        {t("episode.markUpTo")}
                      </Menu.Item>
                    )}
                    <Menu.Item className={menuItemClass} onClick={() => mark(season.episodes, !seasonDone)}>
                      {seasonDone ? <Undo2 aria-hidden /> : <CheckCheck aria-hidden />}
                      {t(seasonDone ? "episode.unmarkSeason" : "episode.markSeason", { season: seasonName(season.season) })}
                    </Menu.Item>
                    <Menu.Separator className="-mx-1 my-1 h-px bg-border" />
                    <Menu.Item className={menuItemClass} onClick={place("number", episode)}>
                      <ListOrdered aria-hidden />
                      {t("place.number")}
                    </Menu.Item>
                    <Menu.Item className={menuItemClass} onClick={place("series", episode)}>
                      <FolderInput aria-hidden />
                      {t("place.series")}
                    </Menu.Item>
                    <Menu.Item className={menuItemClass} onClick={() => toFilm(episode)}>
                      <Film aria-hidden />
                      {t("place.film")}
                    </Menu.Item>
                    <Menu.Item className={menuItemClass} onClick={() => (dialog.current = () => setDetails(episode))}>
                      <Info aria-hidden />
                      {t("episode.file")}
                    </Menu.Item>
                  </>
                )}
              </Menu.Popup>
            </Menu.Positioner>
          </Menu.Portal>
        )}
      </Menu.Root>

      {details && (
        <Modal title={fullName(details, episodeName(details, series.files))} onClose={() => setDetails(null)} className="max-w-2xl">
          <div className="mt-4 space-y-6">
            {filesOf(details).map((file) => (
              <FileFacts key={file.id} file={file} />
            ))}
          </div>
          <Button variant="outline" className="mt-6 ml-auto flex" onClick={() => setDetails(null)}>
            {t("common.close")}
          </Button>
        </Modal>
      )}
    </>
  );
}

const fullName = (episode: Episode, name: string) => `${episodeCode(episode)} ${name}`.trim();

const iconButton = buttonVariants({ variant: "ghost", size: "icon" });
// Covers the row. The ring goes inside, because the row cuts off what sticks out.
const playButton = cn(
  iconButton,
  "after:absolute after:inset-0 after:rounded-lg focus-visible:border-transparent focus-visible:ring-0 focus-visible:after:ring-3 focus-visible:after:ring-ring focus-visible:after:ring-inset active:not-aria-[haspopup]:translate-y-0",
);

/** Plain buttons, because a season can have a thousand rows. */
const Row = memo(function Row({
  index,
  episode,
  name,
  menu,
}: {
  index: number;
  episode: Episode;
  name: string;
  menu: Menu.Handle<Episode>;
}) {
  const available = episode.status === "available";
  const title = fullName(episode, name);
  return (
    // Rows outside the window are not painted either.
    <li className="relative flex h-12 items-center gap-3 rounded-lg px-2 text-sm [contain-intrinsic-size:auto_3rem] [content-visibility:auto] hover:bg-muted/60">
      <button
        type="button"
        data-episode={index}
        className={playButton}
        aria-label={t("movie.playTitle", { title })}
        disabled={!available}
      >
        <Play className="fill-current" aria-hidden />
      </button>
      {episode.number !== null && (
        <span className="w-10 shrink-0 text-right text-muted-foreground tabular-nums">{episodeNumber(episode)}</span>
      )}
      <span className={cn("min-w-0 flex-1 truncate font-medium", !available && "text-muted-foreground")}>{name}</span>
      <span className="shrink-0 text-muted-foreground tabular-nums">
        {episode.durationSec ? formatClock(episode.durationSec) : ""}
      </span>
      <span className="flex w-24 shrink-0 items-center text-muted-foreground">
        <State episode={episode} />
      </span>
      <Menu.Trigger
        handle={menu}
        payload={episode}
        aria-label={t("episode.menu", { name: title })}
        className={cn(iconButton, "relative")}
      >
        <Ellipsis aria-hidden />
      </Menu.Trigger>
    </li>
  );
});

function State({ episode }: { episode: Episode }) {
  if (episode.status !== "available") return t(`movie.short.${episode.status}`);
  if (episode.completed) return t("episode.watched");
  if (!episode.positionSec || !episode.durationSec) return null;
  const percent = Math.min(100, (episode.positionSec / episode.durationSec) * 100);
  return (
    <span className="h-1 w-20 overflow-hidden rounded-full bg-foreground/20">
      <span className="block h-full rounded-full bg-foreground" style={{ width: `${percent}%` }} />
      <span className="sr-only">{t("movie.watched", { percent: Math.round(percent) })}</span>
    </span>
  );
}
