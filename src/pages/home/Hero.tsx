import { useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { Info, Play } from "lucide-react";
import { Link } from "react-router";
import { Poster } from "@/components/movie-card/Poster";
import { Button, buttonVariants } from "@/components/ui/button";
import { useMovie } from "@/hooks/useMovies";
import { useSettings } from "@/hooks/useSettings";
import type { MovieCard } from "@/lib/api";
import { formatClock } from "@/lib/format";
import { t } from "@/lib/i18n";
import { useOpenPlayer } from "@/lib/playQueue";
import { cn } from "@/lib/utils";

/** Kept free while the film is not known yet, so the rows below stay where they are. */
export const HERO_HEIGHT = "min-h-[min(60vh,32rem)]";

/** The film of the day, large, with its artwork behind it. */
export function Hero({ movie }: { movie: MovieCard }) {
  const openPlayer = useOpenPlayer();
  const { data: detail, isPending } = useMovie(movie.id);
  const [broken, setBroken] = useState<string | null>(null);
  const backdrop = detail?.backdropPath && detail.backdropPath !== broken ? detail.backdropPath : null;
  const genres = detail?.genres.slice(0, 3).map((genre) => genre.name);
  const resumes = useSettings().data?.resume !== "never";
  const resumeAt = resumes && movie.positionSec && !movie.completed ? movie.positionSec : null;

  return (
    <section
      aria-labelledby="hero-title"
      className={cn("relative isolate flex items-end gap-12 px-8 pt-12 pb-4", HERO_HEIGHT)}
    >
      {/* Everything at once: the text would jump when the synopsis comes in. */}
      {!isPending && (
        <>
          {backdrop && (
            <img
              src={convertFileSrc(backdrop)}
              alt=""
              className="absolute inset-y-0 right-0 -z-10 h-full w-4/5 mask-l-from-30% mask-b-from-5% mask-no-repeat object-cover object-top max-lg:opacity-60"
              onError={() => setBroken(backdrop)}
            />
          )}
          <div className="min-w-0 max-w-xl flex-1">
            <h2 id="hero-title" className="line-clamp-3 text-5xl dark:text-shadow-lg leading-[1.1] font-semibold tracking-tight text-balance break-words">
              {movie.title}
            </h2>
            <p className="mt-4 flex flex-wrap gap-x-5 gap-y-1 tabular-nums">
              {movie.releaseYear && <span>{movie.releaseYear}</span>}
              {genres && genres.length > 0 && <span>{genres.join(", ")}</span>}
            </p>
            {detail?.synopsis && <p className="mt-3 line-clamp-3 leading-relaxed text-foreground/80">{detail.synopsis}</p>}
            <div className="mt-6 flex gap-2">
              <Button
                size="lg"
                className="px-4"
                onClick={() => openPlayer({ movieId: movie.id, resume: resumeAt === null ? undefined : true, queue: [] })}
              >
                <Play className="fill-current" aria-hidden />
                {resumeAt === null ? t("detail.play") : t("detail.resume", { time: formatClock(resumeAt) })}
              </Button>
              <Link to={`/movies/${movie.id}`} className={cn(buttonVariants({ size: "lg", variant: "secondary" }), "px-4")}>
                <Info aria-hidden />
                {t("home.moreInfo")}
              </Link>
            </div>
          </div>
          {!backdrop && (
            <Poster
              path={movie.posterPath}
              title={movie.title}
              year={movie.releaseYear}
              className="mr-8 ml-auto w-52 shrink-0"
            />
          )}
        </>
      )}
    </section>
  );
}
