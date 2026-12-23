import { BrowserRouter, Navigate, Route, Routes } from "react-router";
import { AppLayout } from "@/components/layout/AppLayout";
import { StartupGate } from "@/components/layout/StartupGate";
import { t } from "@/lib/i18n";
import { LibraryPage } from "@/pages/library/LibraryPage";
import { PlayerSpike } from "@/pages/player/PlayerSpike";
import { WelcomeGate } from "@/pages/welcome/Welcome";

// ponytail: one stand-in for every page. Tasks 7, 9, 14 and 15 replace each use with the real page.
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
            <Route path="movies" element={<PlaceholderPage title="nav.movies" />} />
            <Route path="genres" element={<PlaceholderPage title="nav.genres" />} />
            <Route path="watchlist" element={<PlaceholderPage title="nav.watchlist" />} />
            <Route path="favorites" element={<PlaceholderPage title="nav.favorites" />} />
            <Route path="recently-watched" element={<PlaceholderPage title="nav.recentlyWatched" />} />
            <Route path="library" element={<LibraryPage />} />
            <Route path="settings" element={<PlaceholderPage title="nav.settings" />} />
            <Route path="*" element={<Navigate to="/" replace />} />
          </Route>
        </Routes>
      </StartupGate>
    </BrowserRouter>
  );
}
