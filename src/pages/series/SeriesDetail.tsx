import { useState } from "react";
import { Tabs } from "@base-ui/react/tabs";
import { Play } from "lucide-react";
import { useLocation } from "react-router";
import { Button } from "@/components/ui/button";
import type { MovieDetail } from "@/lib/api";
import { episodeCode, groupSeasons, seasonName } from "@/lib/episodes";
import { t } from "@/lib/i18n";
import { useOpenPlayer } from "@/lib/playQueue";
import { DetailHead } from "@/pages/movie-detail/DetailHead";
import { EpisodeList } from "./EpisodeList";

export function SeriesDetail({ series }: { series: MovieDetail }) {
  const openPlayer = useOpenPlayer();
  const queue: string[] = useLocation().state?.queue ?? [];
  const { episodes, nextEpisodeIndex } = series;
  const next = nextEpisodeIndex === null ? undefined : episodes[nextEpisodeIndex];
  // Once everything is watched, the first episode is next again.
  const going = !!next && !next.completed && episodes.some((episode) => episode.completed || episode.positionSec);

  const seasons = groupSeasons(episodes);
  const [picked, setPicked] = useState(() => seasons.find((season) => next && season.episodes.includes(next))?.season);
  // A scan can take away the season that is open.
  const open = seasons.find(({ season }) => season === picked) ?? seasons[0];

  return (
    <article>
      <DetailHead movie={series}>
        <Button
          size="lg"
          className="px-4"
          disabled={!next}
          // Without a file, the backend takes the episode that is next.
          onClick={() => openPlayer({ movieId: series.id, resume: going, queue })}
        >
          <Play className="fill-current" aria-hidden />
          {t(going ? "episode.resume" : "episode.play", { code: next ? episodeCode(next) : "" }).trim()}
        </Button>
      </DetailHead>

      {open && (
        <Tabs.Root
          className="mt-12"
          value={String(open.season)}
          onValueChange={(value: string) => setPicked(value === "null" ? null : Number(value))}
        >
          <div className="flex items-end gap-6 border-b">
            <Tabs.List aria-label={t("season.pick")} className="flex flex-wrap gap-x-6">
              {seasons.map(({ season }) => (
                <Tabs.Tab
                  key={season}
                  value={String(season)}
                  className="-mb-px rounded-t-sm border-b-2 border-transparent py-2.5 text-muted-foreground outline-none hover:text-foreground focus-visible:ring-3 focus-visible:ring-ring data-active:border-foreground data-active:font-medium data-active:text-foreground"
                >
                  {seasonName(season)}
                </Tabs.Tab>
              ))}
            </Tabs.List>
            <p className="ml-auto shrink-0 py-2.5 text-sm text-muted-foreground tabular-nums">
              {t("season.watched", {
                watched: open.episodes.filter((episode) => episode.completed).length,
                count: open.episodes.length,
              })}
            </p>
          </div>
          <Tabs.Panel value={String(open.season)} tabIndex={-1} className="mt-2 outline-none">
            <EpisodeList key={open.season} series={series} season={open} queue={queue} />
          </Tabs.Panel>
        </Tabs.Root>
      )}
    </article>
  );
}
