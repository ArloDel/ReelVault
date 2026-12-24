import { formatClock } from "@/lib/format";
import { t } from "@/lib/i18n";
import { seek, usePlayer } from "@/lib/mpv";

/** Where the film is. Drag or click to go somewhere else. */
export function Timeline() {
  const { position, duration } = usePlayer();
  const now = position ?? 0;
  return (
    <div className="flex items-center gap-3 text-sm tabular-nums">
      <span className="min-w-12 text-right">{formatClock(now)}</span>
      <input
        type="range"
        min={0}
        max={duration ?? 0}
        value={now}
        disabled={!duration || position === null}
        aria-label={t("player.timeline")}
        aria-valuetext={formatClock(now)}
        onChange={(e) => seek(Number(e.target.value))}
        // The arrow keys belong to the player again after a click.
        onPointerUp={(e) => e.currentTarget.blur()}
        className="player-range h-5 min-w-0 flex-1"
        style={{ "--filled": `${duration ? (now / duration) * 100 : 0}%` } as React.CSSProperties}
      />
      <span className="min-w-12 text-white/70">{duration === null ? "" : formatClock(duration)}</span>
    </div>
  );
}
