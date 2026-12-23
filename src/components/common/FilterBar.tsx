import { useEffect, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Search } from "lucide-react";
import { useSearchParams } from "react-router";
import { Button } from "@/components/ui/button";
import { listGenres, type MovieQuery } from "@/lib/api";
import { t } from "@/lib/i18n";
import { DECADES, FILTER_KEYS, LENGTHS, RATINGS, RESOLUTIONS, SORTS } from "@/lib/movieFilters";

const SEARCH_DELAY = 200;

const control =
  "h-8 rounded-lg border border-input bg-input/30 text-sm outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50";

/** The address as it is now. The router's copy lags a render behind, so two quick changes would lose one. */
const currentParams = () => new URLSearchParams(window.location.search);

/** Search, filters and order. All of it lives in the address. `base` is what the page already picks. */
export function FilterBar({ base }: { base: MovieQuery }) {
  const defaultSort = base.sort ?? "title_asc";
  const [params, setParams] = useSearchParams();
  const genres = useQuery({ queryKey: ["genres"], queryFn: listGenres });

  function set(key: string, value: string) {
    const next = currentParams();
    if (value) next.set(key, value);
    else next.delete(key);
    setParams(next, { replace: true });
  }

  const select = (key: string, any: string, options: [value: string, label: string][]) => (
    <select
      aria-label={t(`filter.${key}`)}
      value={params.get(key) ?? ""}
      onChange={(e) => set(key, e.target.value)}
      className={`${control} max-w-44 px-2 ${params.has(key) ? "border-ring text-foreground" : "text-muted-foreground"}`}
    >
      <option value="">{any}</option>
      {options.map(([value, label]) => (
        <option key={value} value={value}>
          {label}
        </option>
      ))}
    </select>
  );
  const toggle = (key: string, hint?: string) => (
    <Button
      variant={params.has(key) ? "default" : "outline"}
      aria-pressed={params.has(key)}
      title={hint}
      onClick={() => set(key, params.has(key) ? "" : "1")}
    >
      {t(`filter.${key}`)}
    </Button>
  );

  return (
    <div role="search" className="space-y-3">
      <div className="flex flex-wrap gap-2">
        <SearchBox value={params.get("q") ?? ""} onChange={(text) => set("q", text)} />
        <label className="flex items-center gap-2 text-sm text-muted-foreground">
          {t("filter.sort")}
          <select
            value={params.get("sort") ?? defaultSort}
            onChange={(e) => set("sort", e.target.value === defaultSort ? "" : e.target.value)}
            className={`${control} px-2 text-foreground`}
          >
            {SORTS.map((sort) => (
              <option key={sort} value={sort}>
                {t(`sort.${sort}`)}
              </option>
            ))}
          </select>
        </label>
      </div>
      <div className="flex flex-wrap gap-2">
        {!!genres.data?.length && select("genre", t("filter.anyGenre"), genres.data.map((g) => [g.id, g.name]))}
        {select("decade", t("filter.anyYear"), DECADES.map((d) => [d, t(d === "older" ? "filter.older" : "filter.years", { year: d })]))}
        {select("rating", t("filter.anyRating"), RATINGS.map((r) => [String(r), t("filter.ratingFrom", { rating: r })]))}
        {select("length", t("filter.anyLength"), Object.keys(LENGTHS).map((l) => [l, t(`filter.length.${l}`)]))}
        {select("resolution", t("filter.anyResolution"), RESOLUTIONS.map((r) => [r, t(`resolution.${r}`)]))}
        {!base.favorites && toggle("favorites")}
        {!base.recentlyWatched && toggle("watched")}
        {toggle("added", t("filter.addedHint"))}
        {FILTER_KEYS.some((key) => params.has(key)) && <ClearFilters />}
      </div>
    </div>
  );
}

/** Drops every filter and keeps the order. */
export function ClearFilters() {
  const [, setParams] = useSearchParams();
  return (
    <Button
      variant="ghost"
      onClick={() => {
        const next = currentParams();
        for (const key of FILTER_KEYS) next.delete(key);
        setParams(next, { replace: true });
      }}
    >
      {t("filter.clear")}
    </Button>
  );
}

function SearchBox({ value, onChange }: { value: string; onChange: (text: string) => void }) {
  const [text, setText] = useState(value);
  const written = useRef(value);
  const report = useRef(onChange);
  report.current = onChange;

  // The address changed from elsewhere: Back, or "clear filters".
  useEffect(() => {
    if (value === written.current) return;
    written.current = value;
    setText(value);
  }, [value]);

  useEffect(() => {
    if (text === written.current) return;
    const timer = setTimeout(() => {
      written.current = text;
      report.current(text);
    }, SEARCH_DELAY);
    return () => clearTimeout(timer);
  }, [text]);

  return (
    <div className="relative min-w-56 flex-1">
      <Search
        className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground"
        aria-hidden
      />
      <input
        type="search"
        aria-label={t("filter.search")}
        placeholder={t("filter.searchHint")}
        value={text}
        onChange={(e) => setText(e.target.value)}
        className={`${control} w-full pr-2 pl-8 placeholder:text-muted-foreground`}
      />
    </div>
  );
}
