import { useState } from "react";
import { ArrowLeft, Play, RotateCcw } from "lucide-react";
import { useLocation, useNavigate, useParams } from "react-router";
import { ErrorState } from "@/components/common/ErrorState";
import { Button } from "@/components/ui/button";
import { useMovie } from "@/hooks/useMovies";
import type { MovieDetail } from "@/lib/api";
import { formatClock } from "@/lib/format";
import { errorText, t } from "@/lib/i18n";
import { useOpenPlayer } from "@/lib/playQueue";
import { DetailHead } from "./DetailHead";
import { FileList } from "./FileList";

export function MovieDetailPage() {
  const { movieId = "" } = useParams();
  const navigate = useNavigate();
  const movie = useMovie(movieId);

  return (
    <div className="relative isolate mx-auto max-w-5xl">
      <Button
        variant="ghost"
        className="-ml-2.5"
        // Opened from nowhere, such as a start page: go to the list instead of out of the app.
        onClick={() => void (window.history.state?.idx > 0 ? navigate(-1) : navigate("..", { relative: "path" }))}
      >
        <ArrowLeft aria-hidden />
        {t("common.back")}
      </Button>
      {movie.data && <Detail key={movie.data.id} movie={movie.data} />}
      {movie.isError && (
        <ErrorState title={t("detail.loadFailed")} description={errorText(movie.error)}>
          <Button variant="outline" onClick={() => void movie.refetch()}>
            {t("common.retry")}
          </Button>
        </ErrorState>
      )}
    </div>
  );
}

function Detail({ movie }: { movie: MovieDetail }) {
  // The file watched last goes on, if it can play. Otherwise the first one: playable and sharpest.
  const watched = movie.files
    .filter((file) => file.lastWatchedAt && file.status === "available")
    .sort((a, b) => b.lastWatchedAt!.localeCompare(a.lastWatchedAt!))[0];
  const [picked, setPicked] = useState<string>();
  const file = movie.files.find((f) => f.id === picked) ?? watched ?? movie.files[0];
  const openPlayer = useOpenPlayer();
  const queue: string[] = useLocation().state?.queue ?? [];
  // The file that is selected on this page, never another one.
  const play = (resume: boolean) => openPlayer({ movieId: movie.id, mediaId: file?.id, resume, queue });
  const resumeAt = file?.positionSec && !file.completed ? file.positionSec : null;

  return (
    <article>
      <DetailHead movie={movie}>
        {resumeAt !== null && (
          <Button size="lg" className="px-4" onClick={() => play(true)}>
            <Play className="fill-current" aria-hidden />
            {t("detail.resume", { time: formatClock(resumeAt) })}
          </Button>
        )}
        <Button
          size="lg"
          className="px-4"
          variant={resumeAt !== null ? "outline" : "default"}
          disabled={!file}
          onClick={() => play(false)}
        >
          {resumeAt !== null ? <RotateCcw aria-hidden /> : <Play className="fill-current" aria-hidden />}
          {t(resumeAt !== null ? "detail.playFromStart" : "detail.play")}
        </Button>
      </DetailHead>

      {file && (
        <section className="mt-12">
          <h2 className="text-lg font-semibold tracking-tight">{t("detail.file")}</h2>
          <div className="mt-3">
            <FileList files={movie.files} selected={file.id} onSelect={setPicked} />
          </div>
        </section>
      )}
    </article>
  );
}
