import { useEffect, useEffectEvent, useState } from "react";
import { Play } from "lucide-react";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";

const COUNTDOWN = 8;

/** Offers the next episode at the end of one. `counting` plays it after a few seconds. */
export function NextEpisode({
  counting,
  onPlay,
  onCancel,
}: {
  counting: boolean;
  onPlay: () => void;
  onCancel: () => void;
}) {
  const [left, setLeft] = useState(COUNTDOWN);
  const play = useEffectEvent(onPlay);
  useEffect(() => {
    if (!counting) return;
    if (left === 0) return play();
    const timer = setTimeout(() => setLeft(left - 1), 1000);
    return () => clearTimeout(timer);
  }, [counting, left]);

  return (
    <div
      role="group"
      aria-labelledby="next-episode"
      className="absolute right-6 bottom-36 rounded-xl bg-black/85 p-5 ring-1 ring-white/15"
    >
      <h1 id="next-episode" className="font-medium">
        {t("player.next.series")}
      </h1>
      {counting && (
        // Not read out: a new number every second would drown out the buttons.
        <p aria-hidden className="mt-1 text-sm text-white/70 tabular-nums">
          {t("player.nextIn", { seconds: left })}
        </p>
      )}
      <div className="mt-4 flex gap-2">
        <Button size="lg" className="px-4" autoFocus onClick={onPlay}>
          <Play className="fill-current" aria-hidden />
          {t("player.playNow")}
        </Button>
        <Button size="lg" className="px-4" variant="secondary" onClick={onCancel}>
          {t("common.cancel")}
        </Button>
      </div>
    </div>
  );
}
