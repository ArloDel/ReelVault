import { useEffect } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, useLocation } from "react-router";
import { ErrorState } from "@/components/common/ErrorState";
import { Button, buttonVariants } from "@/components/ui/button";
import { useMovieAction } from "@/hooks/useMovies";
import { useSettings } from "@/hooks/useSettings";
import {
  getOpenAtLogin,
  listHiddenMovies,
  setOpenAtLogin,
  unhideMovie,
  type AppError,
  type MovieCard,
} from "@/lib/api";
import { errorText, language, t } from "@/lib/i18n";
import { LANGUAGES, SPEEDS } from "@/lib/mpv";
import { applyTheme } from "@/lib/preferences";
import { languageName } from "@/lib/trackLabels";
import { cn } from "@/lib/utils";
import { About } from "./About";
import { Metadata } from "./Metadata";
import { Storage } from "./Storage";
import { Row, Section, SelectSetting, SwitchRow, SwitchSetting } from "./fields";

export function SettingsPage() {
  const settings = useSettings();
  const { hash } = useLocation();
  const loaded = settings.data !== undefined;

  // A link such as /settings#tmdb-key leads straight to that field.
  useEffect(() => {
    if (!loaded || !hash) return;
    const target = document.getElementById(hash.slice(1));
    target?.scrollIntoView({ block: "center" });
    target?.focus();
  }, [loaded, hash]);

  if (settings.isError) {
    return (
      <ErrorState title={t("settings.loadFailed")} description={errorText(settings.error)}>
        <Button variant="outline" onClick={() => void settings.refetch()}>
          {t("common.retry")}
        </Button>
      </ErrorState>
    );
  }
  if (!loaded) return null;
  return (
    <div className="mx-auto max-w-4xl">
      <h1 className="mb-6 text-2xl font-semibold tracking-tight">{t("nav.settings")}</h1>
      <General />
      <Library />
      <Playback />
      <Metadata />
      <Storage />
      <About />
    </div>
  );
}

function General() {
  return (
    <Section title="settings.general">
      <SelectSetting
        name="language"
        options={[
          { value: "id", label: "Bahasa Indonesia" },
          { value: "en", label: "English" },
        ]}
        // Every text on screen is in the old language, so all of it is drawn anew.
        onSaved={() => location.reload()}
      />
      <SelectSetting
        name="theme"
        options={(["dark", "light"] as const).map((value) => ({ value, label: t(`settings.theme.${value}`) }))}
        onSaved={applyTheme}
      />
      <SelectSetting
        name="landingPage"
        options={["home", "movies", "watchlist", "favorites"].map((value) => ({ value, label: t(`nav.${value}`) }))}
      />
      <OpenAtLogin />
    </Section>
  );
}

function OpenAtLogin() {
  const queryClient = useQueryClient();
  const saved = useQuery<boolean, AppError>({ queryKey: ["open-at-login"], queryFn: getOpenAtLogin });
  const change = useMutation<void, AppError, boolean>({
    mutationFn: setOpenAtLogin,
    onSettled: () => queryClient.invalidateQueries({ queryKey: ["open-at-login"] }),
  });
  return (
    <SwitchRow
      label={t("settings.openAtLogin")}
      error={change.error ?? saved.error}
      checked={change.isPending ? change.variables : saved.data}
      onChange={(on) => change.mutate(on)}
    />
  );
}

function Library() {
  return (
    <Section title="settings.library">
      <Row label={t("settings.folders")} hint={t("settings.foldersHint")}>
        <Link to="/library" className={cn(buttonVariants({ variant: "outline" }))}>
          {t("settings.foldersOpen")}
        </Link>
      </Row>
      <SwitchSetting name="scanOnStart" />
      <SwitchSetting name="scanOnReturn" />
      <HiddenFilms />
    </Section>
  );
}

function HiddenFilms() {
  const hidden = useQuery<MovieCard[], AppError>({ queryKey: ["movies", "hidden"], queryFn: listHiddenMovies });
  const action = useMovieAction();
  return (
    <>
      <Row
        label={t("settings.hidden")}
        hint={hidden.data?.length === 0 && t("settings.hiddenNone")}
        error={action.error ?? hidden.error}
      />
      {hidden.data && hidden.data.length > 0 && (
        <ul className="max-h-72 divide-y overflow-y-auto rounded-lg border">
          {hidden.data.map((movie) => (
            <li key={movie.id} className="flex items-center gap-4 py-2 pr-2 pl-4 text-sm">
              <p className="min-w-0 flex-1 truncate" title={movie.title}>
                {movie.title}
                {movie.releaseYear && (
                  <span className="ml-2 text-muted-foreground tabular-nums">{movie.releaseYear}</span>
                )}
              </p>
              <Button
                variant="ghost"
                size="sm"
                disabled={action.isPending}
                aria-label={t("settings.hiddenShowTitle", { title: movie.title })}
                onClick={() => action.mutate(() => unhideMovie(movie.id))}
              >
                {t("settings.hiddenShow")}
              </Button>
            </li>
          ))}
        </ul>
      )}
    </>
  );
}

function Playback() {
  const languages = Object.keys(LANGUAGES)
    .map((value) => ({ value, label: languageName(value) ?? value }))
    .sort((a, b) => a.label.localeCompare(b.label, language));
  return (
    <Section title="settings.playback">
      <SelectSetting
        name="resume"
        options={["always", "ask", "never"].map((value) => ({ value, label: t(`settings.resume.${value}`) }))}
      />
      <SwitchSetting name="autoNext" hint="settings.autoNextHint" />
      <SelectSetting name="playbackSpeed" options={SPEEDS.map((value) => ({ value, label: `${value}x` }))} />
      <SelectSetting
        name="audioLanguage"
        hint="settings.languageHint"
        options={[{ value: "file", label: t("settings.audioLanguage.file") }, ...languages]}
      />
      <SelectSetting
        name="subtitleLanguage"
        hint="settings.languageHint"
        options={[
          { value: "app", label: t("settings.subtitleLanguage.app") },
          { value: "off", label: t("player.subtitlesOff") },
          ...languages,
        ]}
      />
      <SwitchSetting name="hardwareDecoding" hint="settings.hardwareDecodingHint" />
    </Section>
  );
}
