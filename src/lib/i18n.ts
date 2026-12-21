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
};

const dictionaries: Record<Language, Record<string, string>> = { en, id };

export type Language = "id" | "en";

export let language: Language = navigator.language.startsWith("id") ? "id" : "en";

export function setLanguage(lang: Language): void {
  language = lang;
}

export function t(key: string): string {
  return dictionaries[language][key] ?? key;
}
