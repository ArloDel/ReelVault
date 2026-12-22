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
  "startup.unavailable.title": "ReelVault cannot open its library",
  "startup.unavailable.description": "The library database could not be opened or rebuilt. Your film files are untouched. Restart the app; if this keeps happening, send the text below in a bug report.",
  "startup.restored": "The library database was damaged, so the newest backup was used. Changes since that backup are gone.",
  "startup.reset": "The library database was damaged and no backup could be used, so the library starts empty. The damaged file was kept next to the new one.",
  "welcome.title": "Your films, ready to watch from one place",
  "welcome.description": "Pick the folder that holds your films. ReelVault reads their names and lengths. It never changes, moves or deletes a film file.",
  "welcome.hint": "A folder on this laptop or on an external drive. You can add more later.",
  "folders.add": "Add movie folder",
  "folders.pick": "Choose a movie folder",
  "folders.loadFailed": "Library folders could not be loaded",
  "common.retry": "Try again",
  "error.FOLDER_NOT_FOUND": "That folder does not exist anymore.",
  "error.NETWORK_FOLDER_UNSUPPORTED": "Network folders are not supported yet. Pick a folder on this computer or an external drive.",
  "error.FOLDER_ALREADY_COVERED": "This folder is already in the library, or inside a folder that is.",
  "error.FOLDER_CONTAINS_LIBRARY_FOLDER": "This folder holds a folder that is already in the library. Remove that one first.",
  "common.cancel": "Cancel",
  "problems.count": "{count} files need attention",
  "problems.missing": "Not found where it was. Its watch history is kept.",
  "problems.unreadable": "FFprobe could not read this file. The film is still in the library.",
  "problems.relink": "Find file",
  "problems.relinkTitle": "Where is {title} now?",
  "problems.videoFiles": "Video files",
  "error.NOT_IN_LIBRARY": "That file is not inside a library folder. Add its folder first.",
  "error.NOT_A_VIDEO": "That is not a video file.",
  "error.MEDIA_PATH_TAKEN": "That file already belongs to another film in the library.",
  "error.MEDIA_UNKNOWN": "This file is no longer in the library.",
  "error.FILE_NOT_FOUND": "That file does not exist anymore.",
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
  "startup.unavailable.title": "ReelVault tidak bisa membuka library",
  "startup.unavailable.description": "Database library tidak bisa dibuka atau dibuat ulang. File film kamu tidak tersentuh. Buka ulang aplikasi. Bila terus terjadi, kirim teks di bawah dalam laporan bug.",
  "startup.restored": "Database library rusak, jadi backup terbaru dipakai. Perubahan setelah backup itu hilang.",
  "startup.reset": "Database library rusak dan tidak ada backup yang bisa dipakai, jadi library mulai kosong. File yang rusak tetap disimpan di sebelah file baru.",
  "welcome.title": "Semua film kamu, siap ditonton dari satu tempat",
  "welcome.description": "Pilih folder berisi film kamu. ReelVault membaca nama dan durasinya. File film tidak pernah diubah, dipindah, atau dihapus.",
  "welcome.hint": "Folder di laptop ini atau di hard disk eksternal. Folder lain bisa ditambah nanti.",
  "folders.add": "Tambah folder film",
  "folders.pick": "Pilih folder film",
  "folders.loadFailed": "Folder library tidak bisa dimuat",
  "common.retry": "Coba lagi",
  "error.FOLDER_NOT_FOUND": "Folder itu sudah tidak ada.",
  "error.NETWORK_FOLDER_UNSUPPORTED": "Folder jaringan belum didukung. Pilih folder di komputer ini atau hard disk eksternal.",
  "error.FOLDER_ALREADY_COVERED": "Folder ini sudah ada di library, atau berada di dalam folder library.",
  "error.FOLDER_CONTAINS_LIBRARY_FOLDER": "Folder ini berisi folder yang sudah ada di library. Hapus folder itu dulu.",
  "common.cancel": "Batal",
  "problems.count": "{count} file perlu dicek",
  "problems.missing": "Tidak ada di tempat semula. Riwayat tontonnya tetap disimpan.",
  "problems.unreadable": "FFprobe tidak bisa membaca file ini. Filmnya tetap ada di library.",
  "problems.relink": "Cari file",
  "problems.relinkTitle": "Di mana {title} sekarang?",
  "problems.videoFiles": "File video",
  "error.NOT_IN_LIBRARY": "File itu tidak berada di dalam folder library. Tambahkan foldernya dulu.",
  "error.NOT_A_VIDEO": "Itu bukan file video.",
  "error.MEDIA_PATH_TAKEN": "File itu sudah dipakai film lain di library.",
  "error.MEDIA_UNKNOWN": "File ini sudah tidak ada di library.",
  "error.FILE_NOT_FOUND": "File itu sudah tidak ada.",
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
