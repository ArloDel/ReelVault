import { ListChecks } from "lucide-react";
import { useSearchParams } from "react-router";
import { Button } from "@/components/ui/button";
import { useMovies } from "@/hooks/useMovies";
import type { MovieQuery } from "@/lib/api";
import { t } from "@/lib/i18n";

/** Counts the films TMDB could not settle, and lists only those when pressed. Gone when there are none. */
export function NeedsReview({ base }: { base: MovieQuery }) {
  const [params, setParams] = useSearchParams();
  const count = useMovies({ ...base, needsReview: true, limit: 0 }).data?.total ?? 0;
  const on = params.has("review");
  if (count === 0 && !on) return null;
  return (
    <Button
      variant={on ? "default" : "outline"}
      className="ml-auto self-center"
      aria-pressed={on}
      // The other filters go, so the list holds as many films as the count says.
      onClick={() => setParams(on ? {} : { review: "1" }, { replace: true })}
    >
      <ListChecks aria-hidden />
      {t("review.button", { count })}
    </Button>
  );
}
