import { useCallback, useEffect, useEffectEvent, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, LoaderCircle, Play, RotateCcw } from "lucide-react";
import { Navigate, useLocation, useNavigate } from "react-router";
import { Control, Controls } from "@/components/player/Controls";
import { NextEpisode } from "@/components/player/NextEpisode";
import { Button } from "@/components/ui/button";
import { useSettings } from "@/hooks/useSettings";
import {
  endPlayback,
  getSettings,
  preparePlayback,
  saveWatchProgress,
  type AppError,
  type PlaybackInfo,
} from "@/lib/api";
import { episodeCode } from "@/lib/episodes";
import { formatClock } from "@/lib/format";
import { errorText, t } from "@/lib/i18n";
import {
  isOpen,
  load,
  playerState,
  raiseSubtitles,
  setVolume,
  skip,
  start,
  stop,
  toggleMute,
  togglePause,
  unload,
  usePlayer,
} from "@/lib/mpv";
import { startOf, step, useOpenPlayer, type PlayRequest } from "@/lib/playQueue";
import { cn } from "@/lib/utils";

const HIDE_AFTER = 3000;
const SAVE_EVERY = 5000;
/** How long closing the window waits for the last save. */
const CLOSE_LIMIT = 2000;

export function PlayerPage() {
  const request = useLocation().state as PlayRequest | null;
  return request ? <Player request={request} /> : <Navigate to="/" replace />;
}

function Player({ request }: { request: PlayRequest }) {
  const navigate = useNavigate();
  const openPlayer = useOpenPlayer();
  const player = usePlayer();
  const [tries, setTries] = useState(0);
  const [film, setFilm] = useState<PlaybackInfo | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  /** Waits for the user to say where the film starts. */
  const [question, setQuestion] = useState<{ saved: number; answer: (startSec: number) => void } | null>(null);
  /** The episode ended, and its file is still there. */
  const [finished, setFinished] = useState(false);
  const autoNext = useSettings().data?.autoNext ?? false;
  const queryClient = useQueryClient();
  const { mediaId, save } = useProgress();
  const [fullscreen, setFullscreen] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [active, wake] = useActivity();

  const failure = error ?? (player.failed ? { code: "PLAYBACK_FAILED", message: "" } : null);
  const showControls = active || menuOpen || player.paused || player.ended || !player.ready || failure !== null;
  const previous = step(request, film, "previous");
  const next = step(request, film, "next");
  const episode = film?.episode && [episodeCode(film.episode), film.episode.title].filter(Boolean).join(" ");
  const offersNext = finished && film?.kind === "series" && next !== undefined;
  const goTo = (other: PlayRequest | undefined) => other && (() => openPlayer(other, true));
  const leave = () => void (window.history.state?.idx > 0 ? navigate(-1) : navigate("/movies"));

  function toggleFullscreen() {
    setFullscreen(!fullscreen);
    void getCurrentWindow().setFullscreen(!fullscreen);
  }

  useEffect(() => {
    // A failed start shows up when the film is loaded.
    start().catch(() => {});
    return () => {
      stop().catch(() => {});
      void endPlayback();
      void getCurrentWindow().setFullscreen(false);
    };
  }, []);

  useEffect(() => {
    let current = true;
    setError(null);
    // After a failure the film goes on where it stopped, also when it was started over.
    const resume = tries > 0 || request.resume;
    const play = (info: PlaybackInfo, startSec: number) => {
      if (!current) return;
      setQuestion(null);
      const opened = load(info.path, startSec);
      mediaId.current = info.mediaFileId;
      setFilm(info);
      opened.catch((reason) => current && setError({ code: "PLAYER_FAILED", message: String(reason) }));
    };
    Promise.all([preparePlayback(request.movieId, resume !== false, request.mediaId), getSettings()])
      .then(([info, settings]) => {
        const start = startOf(info.startSec, resume, settings.resume);
        if (start !== "ask") play(info, start);
        else if (current) setQuestion({ saved: info.startSec, answer: (startSec) => play(info, startSec) });
      })
      .catch((reason: AppError) => current && setError(reason));
    return () => {
      current = false;
      void save().then(() => {
        for (const key of ["movies", "movie"]) void queryClient.invalidateQueries({ queryKey: [key] });
      });
      mediaId.current = null;
      setFilm(null);
      setQuestion(null);
      unload();
    };
  }, [request, tries, save, mediaId, queryClient]);

  // MPV has to run first, so this waits for the picture.
  const raised = showControls && player.ready;
  useEffect(() => raiseSubtitles(raised), [raised]);

  // A drive that is pulled out looks like the end of the film, so ask whether the file is still there
  // before the next episode is offered.
  const { ended } = player;
  useEffect(() => {
    if (!ended || !film) return;
    let current = true;
    preparePlayback(film.movieId, true, film.mediaFileId).then(
      () => current && setFinished(true),
      async (reason: AppError) => {
        await save();
        if (!current) return;
        setError(reason);
        // Without a film, no key can move the saved position any more.
        mediaId.current = null;
        unload();
      },
    );
    return () => {
      current = false;
      setFinished(false);
    };
  }, [ended, film, save, mediaId]);

  const onKey = useEffectEvent((event: KeyboardEvent) => {
    if (menuOpen || event.ctrlKey || event.altKey || event.metaKey) return;
    const target = event.target as HTMLElement;
    const key = event.key.toLowerCase();
    // A focused button or the volume slider keeps its own keys.
    if (key === " " && target.closest("button")) return;
    if (key.startsWith("arrow") && target.closest("[data-own-arrows]")) return;
    const action = {
      " ": togglePause,
      arrowleft: () => skip(-10),
      arrowright: () => skip(10),
      arrowup: () => setVolume(player.volume + 5),
      arrowdown: () => setVolume(player.volume - 5),
      m: toggleMute,
      f: toggleFullscreen,
      escape: offersNext ? () => setFinished(false) : fullscreen ? toggleFullscreen : leave,
    }[key];
    if (!action) return;
    event.preventDefault();
    action();
  });
  useEffect(() => {
    // Before the menus see the key, so Escape closes a menu without also leaving the film.
    const listener = (event: KeyboardEvent) => {
      wake();
      onKey(event);
    };
    window.addEventListener("keydown", listener, true);
    return () => window.removeEventListener("keydown", listener, true);
  }, [wake]);

  return (
    <main
      data-player
      aria-label={film ? [film.title, episode].filter(Boolean).join(" ") : t("player.title")}
      className={cn(
        "dark relative h-full overflow-hidden text-white select-none",
        (!player.ready || failure) && "bg-black",
        !showControls && "cursor-none",
      )}
      onPointerMove={(e) => (e.movementX || e.movementY) && wake()}
    >
      {/* The film itself. Buttons and keys do the same, so this is only a bigger target for the mouse. */}
      <div className="absolute inset-0" onClick={togglePause} onDoubleClick={toggleFullscreen} />

      {failure ? (
        <div role="alert" className="absolute inset-0 flex flex-col items-center justify-center gap-2 px-8 text-center">
          <h1 className="text-xl font-semibold tracking-tight">{t("player.failed")}</h1>
          <p className="max-w-md text-balance text-white/70">{errorText(failure)}</p>
          <Button variant="secondary" className="mt-4" onClick={() => setTries(tries + 1)}>
            {t("common.retry")}
          </Button>
        </div>
      ) : question ? (
        <div role="group" aria-labelledby="question" className="absolute inset-0 flex flex-col items-center justify-center px-8 text-center">
          <h1 id="question" className="text-xl font-semibold tracking-tight">
            {t("player.askResume")}
          </h1>
          <div className="mt-6 flex flex-wrap justify-center gap-3">
            <Button size="lg" className="px-4" autoFocus onClick={() => question.answer(question.saved)}>
              <Play className="fill-current" aria-hidden />
              {t("detail.resume", { time: formatClock(question.saved) })}
            </Button>
            <Button size="lg" className="px-4" variant="secondary" onClick={() => question.answer(0)}>
              <RotateCcw aria-hidden />
              {t("detail.playFromStart")}
            </Button>
          </div>
        </div>
      ) : (
        !player.ready && (
          <LoaderCircle
            className="absolute inset-0 m-auto size-10 animate-spin text-white/70 motion-reduce:animate-none"
            aria-hidden
          />
        )
      )}

      <div
        className={cn(
          "pointer-events-none absolute inset-0 flex flex-col justify-between transition-opacity duration-200 motion-reduce:transition-none",
          !showControls && "opacity-0",
        )}
      >
        <header className="pointer-events-auto flex items-center gap-3 bg-linear-to-b from-black/80 to-transparent px-4 pt-3 pb-10">
          <Control label={t("common.back")} onClick={leave}>
            <ArrowLeft className="size-5" aria-hidden />
          </Control>
          <div className="min-w-0">
            <p className="truncate font-medium">{film?.title}</p>
            {episode && <p className="truncate text-sm text-white/70">{episode}</p>}
          </div>
        </header>
        <footer className="pointer-events-auto bg-linear-to-t from-black/85 to-transparent px-6 pt-12 pb-4">
          <Controls
            key={film?.mediaFileId}
            kind={film?.kind ?? "movie"}
            fullscreen={fullscreen}
            onFullscreen={toggleFullscreen}
            onPrevious={goTo(previous)}
            onNext={goTo(next)}
            onMenu={setMenuOpen}
          />
        </footer>
      </div>

      {offersNext && (
        <NextEpisode counting={autoNext} onPlay={() => openPlayer(next, true)} onCancel={() => setFinished(false)} />
      )}
    </main>
  );
}

/** Whether the user did something in the last seconds, and a way to say they just did. */
function useActivity() {
  const [active, setActive] = useState(true);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const wake = useCallback(() => {
    setActive(true);
    clearTimeout(timer.current);
    timer.current = setTimeout(() => setActive(false), HIDE_AFTER);
  }, []);
  useEffect(() => {
    wake();
    return () => clearTimeout(timer.current);
  }, [wake]);
  return [active, wake] as const;
}

/**
 * Saves how far the film is: every few seconds, on pause, at the end, after a jump, and before the window closes.
 * `mediaId` is set only while the player's position belongs to that file.
 */
function useProgress() {
  const { paused, ended, jumps } = usePlayer();
  const mediaId = useRef<string | null>(null);
  const save = useCallback(async () => {
    const { position, duration } = playerState();
    if (!mediaId.current || position === null) return;
    // A save that fails is made up for by the next one.
    await saveWatchProgress(mediaId.current, position, duration).catch(() => {});
  }, []);

  useEffect(() => {
    if (paused || ended) {
      void save();
      return;
    }
    const timer = setInterval(() => void save(), SAVE_EVERY);
    return () => clearInterval(timer);
  }, [paused, ended, save]);

  useEffect(() => {
    // Dragging the timeline jumps many times. Only the last one counts.
    const timer = setTimeout(() => void save(), 500);
    return () => clearTimeout(timer);
  }, [jumps, save]);

  useEffect(() => {
    let saved: Promise<unknown> | undefined;
    const listening = getCurrentWindow().onCloseRequested(async (event) => {
      const first = !saved;
      saved ??= Promise.race([save(), new Promise((done) => setTimeout(done, CLOSE_LIMIT))]);
      // The plugin now closes MPV and then asks again. Closing the window before that could crash.
      if (first && isOpen()) return event.preventDefault();
      await saved;
    });
    return () => void listening.then((off) => off());
  }, [save]);

  return { mediaId, save };
}
