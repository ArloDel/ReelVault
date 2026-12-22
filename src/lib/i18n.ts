import type { AppError } from "./api";

const en = {
  "nav.main": "Main navigation",
  "nav.home": "Home",
  "nav.movies": "Movies",
  "nav.genres": "Genres",
  "nav.myLibrary": "My Library",
  "nav.watchlist": "Watchlist",
  "nav.favorites": "Favorites",
  "nav.recentlyWatched": "Recently Watched",
  "nav.settings": "Settings",
  "page.empty": "Nothing here yet.",
  "scan.progress": "{done} of {total}",
  "error.SCAN_RUNNING": "A scan is already running.",
};

const id: typeof en = {
  "nav.main": "Navigasi utama",
  "nav.home": "Beranda",
  "nav.movies": "Film",
  "nav.genres": "Genre",
  "nav.myLibrary": "Koleksiku",
  "nav.watchlist": "Daftar Tonton",
  "nav.favorites": "Favorit",
  "nav.recentlyWatched": "Terakhir Ditonton",
  "nav.settings": "Pengaturan",
  "page.empty": "Belum ada isi.",
  "scan.progress": "{done} dari {total}",
  "error.SCAN_RUNNING": "Scan sedang berjalan.",
};

const dictionaries: Record<Language, Record<string, string>> = { en, id };

export type Language = "id" | "en";

export let language: Language = navigator.language.startsWith("id") ? "id" : "en";

export function setLanguage(lang: Language): void {
  language = lang;
}

export function t(key: string, values?: Record<string, string | number>): string {
  const text = dictionaries[language][key] ?? key;
  return values ? text.replace(/\{(\w+)\}/g, (slot, name: string) => String(values[name] ?? slot)) : text;
}

/** The error in the user's language, or the backend's own message for a code without text. */
export function errorText(error: AppError): string {
  return dictionaries[language][`error.${error.code}`] ?? error.message;
}
