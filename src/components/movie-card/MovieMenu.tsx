import { useRef, type ReactElement } from "react";
import { ContextMenu } from "@base-ui/react/context-menu";
import { Bookmark, EyeOff, FolderInput, Heart, Pencil, RefreshCw } from "lucide-react";
import { setLastHidden } from "@/hooks/useHiddenMovie";
import { setMovieDialog } from "@/hooks/useMovieDialog";
import type { useMovieAction } from "@/hooks/useMovies";
import { useScan } from "@/hooks/useScan";
import {
  getMovieDetail,
  hideMovie,
  scanLibrary,
  setFavorite,
  setWatchlist,
  type MovieCard as Movie,
} from "@/lib/api";
import { t } from "@/lib/i18n";

export const menuItemClass =
  "flex cursor-default items-center gap-2.5 rounded-md px-2.5 py-1.5 text-sm outline-none select-none data-disabled:opacity-50 data-highlighted:bg-accent data-highlighted:text-accent-foreground [&_svg]:size-4 [&_svg]:text-muted-foreground";

/** What can be done with a film, on right click, the menu key or Shift+F10. `children` is what opens it. */
export function MovieMenu({
  movie,
  action,
  children,
}: {
  movie: Movie;
  action: ReturnType<typeof useMovieAction>;
  children: ReactElement;
}) {
  const scan = useScan();
  const dialog = useRef<"edit" | "series">(null);
  const { id, kind, favorite, inWatchlist } = movie;
  return (
    <ContextMenu.Root
      // Only once the menu is gone and the card has focus again, so the dialog can give it back.
      onOpenChangeComplete={(open) => {
        if (!open && dialog.current) setMovieDialog({ kind: dialog.current, movieId: id });
        dialog.current = null;
      }}
    >
      <ContextMenu.Trigger render={children} />
      <ContextMenu.Portal>
        <ContextMenu.Positioner className="z-50 outline-none">
          <ContextMenu.Popup className="min-w-52 rounded-lg border bg-popover p-1 text-popover-foreground shadow-xl outline-none">
            <ContextMenu.Item className={menuItemClass} onClick={() => action.mutate(() => setFavorite(id, !favorite))}>
              <Heart aria-hidden />
              {t(favorite ? "movie.unfavorite" : "movie.favorite")}
            </ContextMenu.Item>
            <ContextMenu.Item className={menuItemClass} onClick={() => action.mutate(() => setWatchlist(id, !inWatchlist))}>
              <Bookmark aria-hidden />
              {t(inWatchlist ? "movie.unwatchlist" : "movie.watchlist")}
            </ContextMenu.Item>
            <ContextMenu.Separator className="-mx-1 my-1 h-px bg-border" />
            <ContextMenu.Item className={menuItemClass} onClick={() => (dialog.current = "edit")}>
              <Pencil aria-hidden />
              {t("edit.heading")}
            </ContextMenu.Item>
            {kind === "movie" && (
              <ContextMenu.Item className={menuItemClass} onClick={() => (dialog.current = "series")}>
                <FolderInput aria-hidden />
                {t("place.series")}
              </ContextMenu.Item>
            )}
            <ContextMenu.Item
              className={menuItemClass}
              disabled={scan.running}
              onClick={() =>
                action.mutate(async () => {
                  const { files } = await getMovieDetail(id);
                  if (files.length > 0) await scanLibrary(files[0].folderId);
                })
              }
            >
              <RefreshCw aria-hidden />
              {t("movie.rescan")}
            </ContextMenu.Item>
            <ContextMenu.Item
              className={menuItemClass}
              onClick={() =>
                action.mutate(async () => {
                  await hideMovie(id);
                  setLastHidden(movie);
                })
              }
            >
              <EyeOff aria-hidden />
              {t("movie.hide")}
            </ContextMenu.Item>
          </ContextMenu.Popup>
        </ContextMenu.Positioner>
      </ContextMenu.Portal>
    </ContextMenu.Root>
  );
}
