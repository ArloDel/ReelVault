import { useRef, useState } from "react";
import { Menu } from "@base-ui/react/menu";
import { Check, CheckCheck, Ellipsis, Info, ListChecks, Play, Undo2 } from "lucide-react";
import { Modal } from "@/components/common/Modal";
import { menuItemClass } from "@/components/movie-card/MovieMenu";
import { Button } from "@/components/ui/button";
import { useMovieAction } from "@/hooks/useMovies";
import { setWatched, type Episode, type MovieDetail } from "@/lib/api";
import { episodeCode, episodeName, episodeNumber, seasonName, upTo, type Season } from "@/lib/episodes";
import { formatClock } from "@/lib/format";
import { errorText, t } from "@/lib/i18n";
import { fileToPlay, useOpenPlayer } from "@/lib/playQueue";
import { cn } from "@/lib/utils";
import { FileFacts } from "@/pages/movie-detail/FileList";

/** The episodes of one season. A click on a row plays it. */
export function EpisodeList({ series, season, queue }: { series: MovieDetail; season: Season; queue: string[] }) {
  const openPlayer = useOpenPlayer();
  const action = useMovieAction();
  // One menu for every row: a thousand of them would make a long season slow.
  const [menu] = useState(() => Menu.createHandle<Episode>());
  const opener = useRef<HTMLElement>(null);
  const wanted = useRef<Episode>(null);
  const [details, setDetails] = useState<Episode | null>(null);

  const filesOf = (episode: Episode) => series.files.filter((file) => episode.fileIds.includes(file.id));
  const fullName = (episode: Episode) => `${episodeCode(episode)} ${episodeName(episode, series.files)}`.trim();
  const mark = (episodes: Episode[], watched: boolean) =>
    action.mutate(() => setWatched(episodes.flatMap((episode) => episode.fileIds), watched));
  const seasonDone = season.episodes.every((episode) => episode.completed);

  return (
    <>
      {action.error && (
        <p role="alert" className="py-2 text-sm text-destructive">
          {errorText(action.error)}
        </p>
      )}
      <ul>
        {season.episodes.map((episode) => {
          const available = episode.status === "available";
          return (
            <li
              key={episode.fileIds[0]}
              // Rows outside the window are not drawn, so a long season stays quick.
              className="relative flex h-12 items-center gap-3 rounded-lg px-2 text-sm [contain-intrinsic-size:auto_3rem] [content-visibility:auto] hover:bg-muted/60"
            >
              <Button
                variant="ghost"
                size="icon"
                // Covers the row. The ring goes inside, because the row cuts off what sticks out.
                className="after:absolute after:inset-0 after:rounded-lg focus-visible:border-transparent focus-visible:ring-0 focus-visible:after:ring-3 focus-visible:after:ring-ring focus-visible:after:ring-inset active:not-aria-[haspopup]:translate-y-0"
                aria-label={t("movie.playTitle", { title: fullName(episode) })}
                disabled={!available}
                onClick={() => openPlayer({ movieId: series.id, mediaId: fileToPlay(filesOf(episode))?.id, queue })}
              >
                <Play className="fill-current" aria-hidden />
              </Button>
              {episode.number !== null && (
                <span className="w-10 shrink-0 text-right text-muted-foreground tabular-nums">{episodeNumber(episode)}</span>
              )}
              <span className={cn("min-w-0 flex-1 truncate font-medium", !available && "text-muted-foreground")}>
                {episodeName(episode, series.files)}
              </span>
              <span className="shrink-0 text-muted-foreground tabular-nums">
                {episode.durationSec ? formatClock(episode.durationSec) : ""}
              </span>
              <span className="flex w-24 shrink-0 items-center text-muted-foreground">
                <State episode={episode} />
              </span>
              <Menu.Trigger
                handle={menu}
                payload={episode}
                aria-label={t("episode.menu", { name: fullName(episode) })}
                render={<Button variant="ghost" size="icon" className="relative" />}
              >
                <Ellipsis aria-hidden />
              </Menu.Trigger>
            </li>
          );
        })}
      </ul>

      <Menu.Root
        handle={menu}
        onOpenChange={(_, { trigger }) => {
          opener.current = trigger as HTMLElement;
        }}
        // Only once the menu is gone, and with focus on its button, so the dialog can give it back.
        onOpenChangeComplete={(open) => {
          if (open || !wanted.current) return;
          opener.current?.focus();
          setDetails(wanted.current);
          wanted.current = null;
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
                    <Menu.Item className={menuItemClass} onClick={() => (wanted.current = episode)}>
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
        <Modal title={fullName(details)} onClose={() => setDetails(null)} className="max-w-2xl">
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
