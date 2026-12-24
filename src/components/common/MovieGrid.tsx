import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode, type RefObject } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { useLocation } from "react-router";
import { ErrorState } from "@/components/common/ErrorState";
import { CAPTION_HEIGHT, MovieCard } from "@/components/movie-card/MovieCard";
import { Button } from "@/components/ui/button";
import { useMovies } from "@/hooks/useMovies";
import type { MovieCard as Movie, MovieQuery } from "@/lib/api";
import { errorText, t } from "@/lib/i18n";

const MIN_CARD_WIDTH = 150;
const GAP = 20;

/** Where each visited list was scrolled to, so Back returns to the same film. */
const scrolled = new Map<string, number>();

/** The films that match, as a wall of posters that scrolls on its own. */
export function MovieGrid({ query, empty }: { query: MovieQuery; empty: ReactNode }) {
  const movies = useMovies(query);
  const { key } = useLocation();
  const scroller = useRef<HTMLDivElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);

  useLayoutEffect(() => {
    const element = content.current!;
    const measure = () => setWidth(element.clientWidth);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  return (
    <div
      ref={scroller}
      // Room on every side, so the focus ring is not cut off.
      className="-mx-8 -mb-8 min-h-0 flex-1 overflow-y-auto px-8 pt-2 pb-8"
      onScroll={(e) => scrolled.set(key, e.currentTarget.scrollTop)}
    >
      <div ref={content}>
        {movies.data ? (
          movies.data.total === 0 ? (
            empty
          ) : (
            width > 0 && (
              <Rows
                // A new search starts at the top.
                key={JSON.stringify(query)}
                movies={movies.data.items}
                width={width}
                scroller={scroller}
                start={scrolled.get(key) ?? 0}
              />
            )
          )
        ) : (
          movies.isError && (
            <ErrorState title={t("movies.loadFailed")} description={errorText(movies.error)}>
              <Button variant="outline" onClick={() => void movies.refetch()}>
                {t("common.retry")}
              </Button>
            </ErrorState>
          )
        )}
      </div>
    </div>
  );
}

/** Only the rows near the screen exist in the page. */
function Rows({
  movies,
  width,
  scroller,
  start,
}: {
  movies: Movie[];
  width: number;
  scroller: RefObject<HTMLDivElement | null>;
  start: number;
}) {
  const columns = Math.max(1, Math.floor((width + GAP) / (MIN_CARD_WIDTH + GAP)));
  const cardWidth = (width - GAP * (columns - 1)) / columns;
  const rowHeight = cardWidth * 1.5 + CAPTION_HEIGHT + GAP;
  const rows = useVirtualizer({
    count: Math.ceil(movies.length / columns),
    getScrollElement: () => scroller.current,
    estimateSize: () => rowHeight,
    overscan: 2,
    initialOffset: start,
  });
  useEffect(() => rows.measure(), [rows, rowHeight]);
  const queue = useMemo(() => movies.filter((m) => m.status === "available").map((m) => m.id), [movies]);

  function onKeyDown(event: KeyboardEvent<HTMLUListElement>) {
    const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -columns, ArrowDown: columns }[event.key];
    const index = (event.target as HTMLElement).dataset.index;
    if (!step || index === undefined) return;
    event.preventDefault();
    // The rows next to the screen are always there, so the next card can take the focus at once.
    event.currentTarget.querySelector<HTMLElement>(`[data-index="${Number(index) + step}"]`)?.focus();
  }

  return (
    <ul className="relative" style={{ height: rows.getTotalSize() - GAP }} onKeyDown={onKeyDown}>
      {rows.getVirtualItems().flatMap((row) =>
        movies.slice(row.index * columns, (row.index + 1) * columns).map((movie, column) => (
          <li
            key={movie.id}
            aria-setsize={movies.length}
            aria-posinset={row.index * columns + column + 1}
            className="absolute top-0 left-0"
            style={{
              width: cardWidth,
              transform: `translate(${column * (cardWidth + GAP)}px, ${row.start}px)`,
            }}
          >
            <MovieCard movie={movie} queue={queue} data-index={row.index * columns + column} />
          </li>
        )),
      )}
    </ul>
  );
}
