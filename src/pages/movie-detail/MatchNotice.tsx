import { Link } from "react-router";
import { Button, buttonVariants } from "@/components/ui/button";
import { setMovieDialog } from "@/hooks/useMovieDialog";
import { useSettings } from "@/hooks/useSettings";
import type { MovieDetail } from "@/lib/api";
import { t, tKind } from "@/lib/i18n";
import { cn } from "@/lib/utils";

/** Says why a film has no details from TMDB yet, and leads to the way to get them. */
export function MatchNotice({ movie }: { movie: MovieDetail }) {
  const { metadataEnabled, hasTmdbKey } = useSettings().data ?? {};
  // Waiting for the lookup is only worth a word when nothing will come.
  const needsKey = movie.matchState === "pending" && metadataEnabled && !hasTmdbKey;
  const reason = needsKey ? "no_key" : movie.matchState;
  if (!["no_key", "needs_review", "not_found"].includes(reason)) return null;
  return (
    <div className="mt-6 flex max-w-prose items-center gap-4 rounded-lg border bg-card/80 px-4 py-3 text-sm">
      <p className="min-w-0 flex-1">{tKind(movie.kind, `notice.${reason}`)}</p>
      {needsKey ? (
        <Link to="/settings#tmdb-key" className={cn(buttonVariants({ variant: "outline" }))}>
          {t("notice.no_key.action")}
        </Link>
      ) : (
        <Button variant="outline" onClick={() => setMovieDialog({ kind: "match", movieId: movie.id })}>
          {tKind(movie.kind, `notice.${reason}.action`)}
        </Button>
      )}
    </div>
  );
}
