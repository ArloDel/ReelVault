import { X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { setLastHidden, useLastHidden } from "@/hooks/useHiddenMovie";
import { useMovieAction } from "@/hooks/useMovies";
import { unhideMovie } from "@/lib/api";
import { errorText, t } from "@/lib/i18n";

/** Says which film was just hidden and offers to bring it back. */
export function HiddenNotice() {
  const hidden = useLastHidden();
  const action = useMovieAction();
  if (!hidden) return null;
  return (
    <footer role="status" className="flex items-center gap-4 border-t bg-sidebar px-8 py-3 text-sm">
      <p className="min-w-0 flex-1 truncate">
        {action.error ? (
          <span className="text-destructive">{errorText(action.error)}</span>
        ) : (
          t("movie.hidden", { title: hidden.title })
        )}
      </p>
      {/* The menu that hid the film is gone, so the keyboard goes on from here. */}
      <Button
        key={hidden.id}
        autoFocus
        variant="outline"
        size="sm"
        disabled={action.isPending}
        onClick={() =>
          action.mutate(async () => {
            await unhideMovie(hidden.id);
            setLastHidden(null);
          })
        }
      >
        {t("movie.unhide")}
      </Button>
      <Button variant="ghost" size="icon-sm" aria-label={t("common.close")} onClick={() => setLastHidden(null)}>
        <X aria-hidden />
      </Button>
    </footer>
  );
}
