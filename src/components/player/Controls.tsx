import { useState, type ComponentProps } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  AudioLines,
  Captions,
  Gauge,
  Maximize,
  Minimize,
  Pause,
  Play,
  RectangleHorizontal,
  RotateCcw,
  RotateCw,
  SkipBack,
  SkipForward,
  Volume2,
  VolumeX,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import type { Kind } from "@/lib/api";
import { t, tKind } from "@/lib/i18n";
import {
  addSubtitle,
  selectAudio,
  selectSubtitle,
  setAspect,
  setSpeed,
  SPEEDS,
  setVolume,
  skip,
  toggleMute,
  togglePause,
  usePlayer,
} from "@/lib/mpv";
import { trackLabels } from "@/lib/trackLabels";
import { PlayerMenu, PlayerMenuAction } from "./PlayerMenu";
import { Timeline } from "./Timeline";

const ASPECTS = ["original", "fill", "16:9", "4:3", "2.35:1"];
const SUBTITLE_FILES = ["srt", "ass", "ssa", "vtt"];

/** The bar at the bottom of the player. */
export function Controls({
  kind,
  fullscreen,
  onFullscreen,
  onPrevious,
  onNext,
  onMenu,
}: {
  kind: Kind;
  fullscreen: boolean;
  onFullscreen: () => void;
  /** Left out when there is no such film or episode. */
  onPrevious?: () => void;
  onNext?: () => void;
  onMenu: (open: boolean) => void;
}) {
  const player = usePlayer();
  const [aspect, pickAspect] = useState("original");
  const [subtitleFailed, setSubtitleFailed] = useState(false);
  const { audio, subtitles } = player.tracks;
  const silent = player.muted || player.volume === 0;

  async function pickSubtitle() {
    const path = await open({ filters: [{ name: t("player.subtitles"), extensions: SUBTITLE_FILES }] });
    if (!path) return;
    setSubtitleFailed(false);
    await addSubtitle(path).catch(() => setSubtitleFailed(true));
  }

  return (
    <div className="space-y-2">
      {subtitleFailed && (
        <p role="alert" className="text-center text-sm">
          {t("error.SUBTITLE_FAILED")}
        </p>
      )}
      <Timeline />
      <div className="flex items-center gap-1">
        <Control label={tKind(kind, "player.previous")} disabled={!onPrevious} onClick={onPrevious}>
          <SkipBack className="fill-current" aria-hidden />
        </Control>
        <Control label={t("player.back10")} onClick={() => skip(-10)}>
          <RotateCcw aria-hidden />
        </Control>
        <Control label={t(player.paused || player.ended ? "player.play" : "player.pause")} onClick={togglePause}>
          {player.paused || player.ended ? (
            <Play className="size-6 fill-current" aria-hidden />
          ) : (
            <Pause className="size-6 fill-current" aria-hidden />
          )}
        </Control>
        <Control label={t("player.forward10")} onClick={() => skip(10)}>
          <RotateCw aria-hidden />
        </Control>
        <Control label={tKind(kind, "player.next")} disabled={!onNext} onClick={onNext}>
          <SkipForward className="fill-current" aria-hidden />
        </Control>
        <Control label={t(player.muted ? "player.unmute" : "player.mute")} onClick={toggleMute} className="ml-3">
          {silent ? <VolumeX aria-hidden /> : <Volume2 aria-hidden />}
        </Control>
        <input
          type="range"
          min={0}
          max={100}
          value={player.muted ? 0 : player.volume}
          aria-label={t("player.volume")}
          onChange={(e) => setVolume(Number(e.target.value))}
          onPointerUp={(e) => e.currentTarget.blur()}
          data-own-arrows
          className="player-range h-5 w-24"
          style={{ "--filled": `${player.muted ? 0 : player.volume}%` } as React.CSSProperties}
        />

        <div className="ml-auto flex items-center gap-1">
          <PlayerMenu
            label={t("player.speed")}
            icon={<Gauge aria-hidden />}
            options={SPEEDS.map((speed) => ({ value: speed, label: `${speed}x` }))}
            value={player.speed}
            onSelect={setSpeed}
            onOpenChange={onMenu}
          />
          <PlayerMenu
            label={t("player.aspect")}
            icon={<RectangleHorizontal aria-hidden />}
            options={ASPECTS.map((value) => ({ value, label: value.includes(":") ? value : t(`player.aspect.${value}`) }))}
            value={aspect}
            onSelect={(value) => {
              pickAspect(value);
              setAspect(value);
            }}
            onOpenChange={onMenu}
          />
          {audio.length > 1 && (
            <PlayerMenu
              label={t("player.audio")}
              icon={<AudioLines aria-hidden />}
              options={trackLabels(audio)}
              value={audio.find((track) => track.selected)?.id}
              onSelect={selectAudio}
              onOpenChange={onMenu}
            />
          )}
          <PlayerMenu
            label={t("player.subtitles")}
            icon={<Captions aria-hidden />}
            options={[{ value: 0, label: t("player.subtitlesOff") }, ...trackLabels(subtitles)]}
            value={subtitles.find((track) => track.selected)?.id ?? 0}
            onSelect={(id) => selectSubtitle(id || null)}
            onOpenChange={onMenu}
          >
            <PlayerMenuAction onClick={() => void pickSubtitle()}>{t("player.subtitleFile")}</PlayerMenuAction>
          </PlayerMenu>
          <Control label={t(fullscreen ? "player.exitFullscreen" : "player.fullscreen")} onClick={onFullscreen}>
            {fullscreen ? <Minimize aria-hidden /> : <Maximize aria-hidden />}
          </Control>
        </div>
      </div>
    </div>
  );
}

/** A round button without text. The mouse does not leave focus on it, so the space bar still pauses. */
export function Control({ label, className, ...props }: { label: string } & ComponentProps<typeof Button>) {
  return (
    <Button
      variant="ghost"
      size="icon-lg"
      aria-label={label}
      title={label}
      className={className}
      onMouseDown={(e) => e.preventDefault()}
      {...props}
    />
  );
}
