import { Bookmark, Film, Heart, History } from "lucide-react";
import { BrowserRouter, Navigate, Route, Routes } from "react-router";
import { AppLayout } from "@/components/layout/AppLayout";
import { StartupGate } from "@/components/layout/StartupGate";
import { t } from "@/lib/i18n";
import { GenresPage } from "@/pages/genres/GenresPage";
import { LibraryPage } from "@/pages/library/LibraryPage";
import { MovieDetailPage } from "@/pages/movie-detail/MovieDetailPage";
import { MoviesPage } from "@/pages/movies/MoviesPage";
import { PlayerSpike } from "@/pages/player/PlayerSpike";
import { WelcomeGate } from "@/pages/welcome/Welcome";

// ponytail: one stand-in for every page. Tasks 14 and 15 replace each use with the real page.
function PlaceholderPage({ title }: { title: string }) {
  return (
    <>
      <h1 className="text-2xl font-semibold tracking-tight">{t(title)}</h1>
      <p className="mt-2 text-muted-foreground">{t("page.empty")}</p>
    </>
  );
}

export default function App() {
  return (
    <BrowserRouter>
      <StartupGate>
        <Routes>
          <Route path="player-spike" element={<PlayerSpike />} />
          <Route
            element={
              <WelcomeGate>
                <AppLayout />
              </WelcomeGate>
            }
          >
            <Route index element={<PlaceholderPage title="nav.home" />} />
            <Route
              path="movies"
              element={
                <MoviesPage
                  key="movies"
                  title="nav.movies"
                  icon={Film}
                  emptyTitle="movies.empty"
                  emptyText="movies.emptyHint"
                />
              }
            />
            <Route path="movies/:movieId" element={<MovieDetailPage />} />
            <Route path="genres" element={<GenresPage />} />
            <Route
              path="watchlist"
              element={
                <MoviesPage
                  key="watchlist"
                  title="nav.watchlist"
                  base={{ watchlist: true }}
                  icon={Bookmark}
                  emptyTitle="watchlist.empty"
                  emptyText="watchlist.emptyHint"
                />
              }
            />
            <Route
              path="favorites"
              element={
                <MoviesPage
                  key="favorites"
                  title="nav.favorites"
                  base={{ favorites: true }}
                  icon={Heart}
                  emptyTitle="favorites.empty"
                  emptyText="favorites.emptyHint"
                />
              }
            />
            <Route
              path="recently-watched"
              element={
                <MoviesPage
                  key="recently-watched"
                  title="nav.recentlyWatched"
                  base={{ recentlyWatched: true, sort: "watched_desc" }}
                  icon={History}
                  emptyTitle="watched.empty"
                  emptyText="watched.emptyHint"
                />
              }
            />
            <Route path="library" element={<LibraryPage />} />
            <Route path="settings" element={<PlaceholderPage title="nav.settings" />} />
            <Route path="*" element={<Navigate to="/" replace />} />
          </Route>
        </Routes>
      </StartupGate>
    </BrowserRouter>
  );
}
