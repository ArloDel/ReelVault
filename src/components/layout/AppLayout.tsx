import {
  Bookmark,
  Clapperboard,
  Film,
  FolderOpen,
  Heart,
  History,
  House,
  Settings,
  Tv,
  type LucideIcon,
} from "lucide-react";
import { NavLink, Outlet } from "react-router";
import { HiddenNotice } from "@/components/common/HiddenNotice";
import { ScanStatus } from "@/components/common/ScanStatus";
import { useMovieUpdates } from "@/hooks/useMovieUpdates";
import { t } from "@/lib/i18n";
import { MovieDialogs } from "@/pages/movie-detail/MovieDialogs";

function NavItem({ to, icon: Icon, label }: { to: string; icon: LucideIcon; label: string }) {
  return (
    <li>
      <NavLink
        to={to}
        className="flex items-center gap-3 rounded-md px-3 py-2 text-sm text-muted-foreground outline-none hover:bg-sidebar-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring aria-[current=page]:bg-sidebar-accent aria-[current=page]:font-medium aria-[current=page]:text-foreground"
      >
        <Icon className="size-4 shrink-0" aria-hidden />
        {t(label)}
      </NavLink>
    </li>
  );
}

export function AppLayout() {
  useMovieUpdates();
  return (
    <div className="flex h-full dark:scheme-dark">
      <nav
        aria-label={t("nav.main")}
        className="flex w-56 shrink-0 flex-col overflow-y-auto border-r bg-sidebar p-3"
      >
        <p className="px-3 pt-2 pb-6 text-lg font-semibold tracking-tight">ReelVault</p>
        <ul className="space-y-1">
          <NavItem to="/" icon={House} label="nav.home" />
          <NavItem to="/movies" icon={Film} label="nav.movies" />
          <NavItem to="/series" icon={Tv} label="nav.series" />
          <NavItem to="/genres" icon={Clapperboard} label="nav.genres" />
        </ul>
        <h2 id="nav-my-library" className="px-3 pt-6 pb-2 text-xs font-medium text-muted-foreground">
          {t("nav.myLibrary")}
        </h2>
        <ul aria-labelledby="nav-my-library" className="space-y-1">
          <NavItem to="/watchlist" icon={Bookmark} label="nav.watchlist" />
          <NavItem to="/favorites" icon={Heart} label="nav.favorites" />
          <NavItem to="/recently-watched" icon={History} label="nav.recentlyWatched" />
        </ul>
        <ul className="mt-auto space-y-1 pt-6">
          <NavItem to="/library" icon={FolderOpen} label="nav.library" />
          <NavItem to="/settings" icon={Settings} label="nav.settings" />
        </ul>
      </nav>
      <div className="flex min-w-0 flex-1 flex-col">
        <main className="flex-1 overflow-y-auto p-8">
          <Outlet />
        </main>
        <HiddenNotice />
        <ScanStatus />
      </div>
      <MovieDialogs />
    </div>
  );
}
