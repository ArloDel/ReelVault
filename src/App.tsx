import { Bookmark, CalendarPlus, Film, Heart, History, Tv } from "lucide-react";
import { BrowserRouter, Navigate, Route, Routes } from "react-router";
import { AppLayout } from "@/components/layout/AppLayout";
import { StartupGate } from "@/components/layout/StartupGate";
import { GenrePage, GenresPage } from "@/pages/genres/GenresPage";
import { HomePage } from "@/pages/home/HomePage";
import { LibraryPage } from "@/pages/library/LibraryPage";
import { MovieDetailPage } from "@/pages/movie-detail/MovieDetailPage";
import { MoviesPage } from "@/pages/movies/MoviesPage";
import { PlayerPage } from "@/pages/player/PlayerPage";
import { SettingsPage } from "@/pages/settings/SettingsPage";
import { WelcomeGate } from "@/pages/welcome/Welcome";

export default function App() {
  return (
    <BrowserRouter>
      <StartupGate>
        <Routes>
          <Route path="player" element={<PlayerPage />} />
          <Route
            element={
              <WelcomeGate>
                <AppLayout />
              </WelcomeGate>
            }
          >
            <Route index element={<HomePage />} />
            <Route
              path="movies"
              element={
                <MoviesPage
                  key="movies"
                  title="nav.movies"
                  base={{ kind: "movie" }}
                  icon={Film}
                  emptyTitle="movies.empty"
                  emptyText="movies.emptyHint"
                />
              }
            />
            <Route path="movies/:movieId" element={<MovieDetailPage />} />
            <Route
              path="series"
              element={
                <MoviesPage
                  key="series"
                  title="nav.series"
                  base={{ kind: "series" }}
                  icon={Tv}
                  emptyTitle="series.empty"
                  emptyText="series.emptyHint"
                />
              }
            />
            <Route path="series/:movieId" element={<MovieDetailPage />} />
            <Route path="genres" element={<GenresPage />} />
            <Route path="genres/:genreId" element={<GenrePage />} />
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
            <Route
              path="recently-added"
              element={
                <MoviesPage
                  key="recently-added"
                  title="home.added"
                  base={{ sort: "added_desc" }}
                  icon={CalendarPlus}
                  emptyTitle="movies.empty"
                  emptyText="movies.emptyHint"
                />
              }
            />
            <Route path="library" element={<LibraryPage />} />
            <Route path="settings" element={<SettingsPage />} />
            <Route path="*" element={<Navigate to="/" replace />} />
          </Route>
        </Routes>
      </StartupGate>
    </BrowserRouter>
  );
}
