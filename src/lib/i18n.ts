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
  "scan.running": "Scanning library",
  "scan.stop": "Stop",
  "scan.done": "Scan finished.",
  "scan.result": "{added} new, {updated} changed, {moved} moved, {missing} missing.",
  "scan.fileErrors": "{count} files could not be read.",
  "scan.details": "See library",
  "common.close": "Close",
  "error.SCAN_CANCELLED": "The scan was stopped. What it found so far is kept.",
  "error.DRIVE_OFFLINE": "The drive of this folder is not connected.",
  "error.FOLDER_MISSING": "The folder is no longer on its drive.",
  "error.FOLDER_DISABLED": "This folder is turned off.",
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
  "scan.running": "Memindai library",
  "scan.stop": "Hentikan",
  "scan.done": "Scan selesai.",
  "scan.result": "{added} baru, {updated} berubah, {moved} pindah, {missing} hilang.",
  "scan.fileErrors": "{count} file tidak bisa dibaca.",
  "scan.details": "Lihat library",
  "common.close": "Tutup",
  "error.SCAN_CANCELLED": "Scan dihentikan. Hasil yang sudah ada tetap disimpan.",
  "error.DRIVE_OFFLINE": "Drive folder ini tidak tersambung.",
  "error.FOLDER_MISSING": "Folder sudah tidak ada di drive-nya.",
  "error.FOLDER_DISABLED": "Folder ini sedang dimatikan.",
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
