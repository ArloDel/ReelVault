# ReelVault MVP Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.
> **User menyuruh tiap task secara manual.** Kerjakan hanya task yang disebut. Selesai satu task: lapor hasil, lalu berhenti. Jangan lanjut sendiri.

**Goal:** Aplikasi desktop Windows yang mengubah folder film lokal jadi library bergaya streaming, lengkap dengan player dan resume.

**Architecture:** React UI memanggil Rust lewat Tauri command dan menerima event. Rust memegang filesystem, SQLite, FFprobe, dan TMDB. libmpv menggambar video di bawah webview transparan.

**Tech Stack:** Tauri 2, React, TypeScript, Tailwind CSS, shadcn/ui, TanStack Query + Virtual, React Router, Rust, SQLx (SQLite), libmpv, FFprobe.

**Spec:** `docs/superpowers/specs/2026-12-21-reelvault-design.md` dan `ReelVault_PRD_v1.1.md`

## Global Constraints

- Windows 10/11 64-bit. Paket memakai `npm`.
- File film hanya dibaca. Tidak ada kode yang menulis, memindah, atau menghapus di dalam folder library.
- Ekstensi video: `mp4 mkv avi mov wmv webm m4v`, huruf besar-kecil sama saja.
- Fitur inti jalan tanpa internet. Ke TMDB hanya kirim judul, tahun, ID film, bahasa, dan API key.
- SQLx memakai query runtime (`query_as`), bukan macro `query!`. Semua tulis ganda memakai transaksi. `foreign_keys=ON`, `journal_mode=WAL`.
- ID = UUID v4 teks. Waktu = teks RFC 3339 UTC. JSON ke UI = camelCase.
- Command gagal mengembalikan `AppError { code, message }`.
- Semua teks UI lewat `t("key")`, bahasa `id` dan `en`.
- Unduh biner (libmpv, FFmpeg): sebut nama, sumber, ukuran, lalu tunggu izin user.
- Tes backend: `cargo test --manifest-path src-tauri/Cargo.toml`. Tes frontend: `npm test -- --run`.

## Review Focus

1. **Drive dicabut saat scan berjalan:** file jadi `offline`, bukan `missing`. Tes di Task 6.
2. **Subfolder tidak bisa dibaca (izin ditolak):** status file di dalamnya tidak berubah. Tes di Task 6.
3. **Nama file aneh** (`1917.mkv`, `Blade Runner 2049 (2017)`, `[Grup] Dune.2021.1080p`): judul dan tahun tetap benar. Tes di Task 5.
4. **Kata cari berisi `"`, `*`, `-`, atau `'`:** tidak error. Tes di Task 8.
5. **Durasi 0 atau tidak diketahui:** film tidak langsung ditandai selesai. Tes di Task 12.

## Peta file

```text
src-tauri/
  migrations/0001_init.sql
  src/  lib.rs error.rs db.rs backup.rs volume.rs library.rs filename.rs
        ffprobe.rs scanner.rs movies.rs tmdb.rs metadata.rs artwork.rs
        playback.rs settings.rs transfer.rs
src/
  lib/        api.ts  i18n.ts  format.ts
  components/ layout/ movie-card/ carousel/ player/ common/ ui/
  pages/      welcome home movies genres movie-detail player watchlist
              favorites recently-watched library settings
```

## Ringkasan

| Task | Isi | Butuh | Phase PRD |
|---|---|---|---|
| 1 | Fondasi aplikasi | - | 1 |
| 2 | Uji MPV (penentu) | 1 | spike |
| 3 | Database dan backup | 1 | 1 |
| 4 | Folder library dan ID drive | 3 | 2 |
| 5 | Baca nama file dan FFprobe | 1 | 2 |
| 6 | Scanner | 4, 5 | 2 |
| 7 | Layar onboarding dan kelola library | 6 | 2 |
| 8 | Data film: cari, filter, favorit, watchlist | 3 | 3 |
| 9 | Layar film dan detail | 7, 8 | 3 |
| 10 | TMDB dan cache poster | 6, 8 | 3 |
| 11 | Layar pilih hasil dan edit metadata | 9, 10 | 3 |
| 12 | Progres dan persiapan putar | 6, 8 | 4 |
| 13 | Layar player | 2, 9, 12 | 4 |
| 14 | Dashboard | 9, 12 | 5 |
| 15 | Settings dan export/import | 7, 10, 13 | 5 |
| 16 | Uji 10.000 film, HDD, installer | semua | 5 |

---

### Task 1: Fondasi aplikasi

**Hasil:** jendela ReelVault terbuka, tema gelap, sidebar bisa diklik.

**Files:** Create: proyek Tauri di root, `src-tauri/src/{lib,error}.rs`, `src/lib/{api,i18n}.ts`, `src/components/layout/AppLayout.tsx`, satu halaman pengganti untuk semua rute (di `App.tsx`), `.gitignore`. Test: `src/lib/i18n.test.ts`

**Interfaces:**
- Produces: `enum AppError` dengan `code()` dan serialisasi `{code, message}`; `type AppResult<T> = Result<T, AppError>`; `t(key: string): string`; `setLanguage(lang: "id" | "en"): void`; `call<T>(command: string, args?: object): Promise<T>`.

- [x] `git init`. Commit PRD dan `docs/` lebih dulu.
- [x] Buat proyek Tauri 2 + React + TypeScript di folder sementara, lalu pindah ke root. PRD tidak boleh tertimpa. Identifier `com.reelvault.desktop`.
- [x] Pasang Tailwind, shadcn/ui, React Router, TanStack Query, Vitest.
- [x] Tes gagal: `t("nav.home")` = `"Beranda"` untuk `id`, `"Home"` untuk `en`. Key yang tidak ada mengembalikan key itu sendiri.
- [x] Buat `i18n.ts`, lalu tes lulus.
- [x] Buat layout dan rute: Home, Movies, Genres, Watchlist, Favorites, Recently Watched, Settings. Tanpa Collections.
- [x] Cek: `npm run tauri dev` membuka jendela. Semua menu berpindah halaman. Lebar 900 px tetap rapi.
- [x] Commit `feat: app foundation`.

### Task 2: Uji MPV (penentu)

**Hasil:** jawaban jelas: cara A jalan atau tidak. Kode uji boleh dibuang.

**Files:** Create: `src/pages/player/PlayerSpike.tsx`, `src-tauri/lib/`, `docs/spike-mpv.md`. Modify: `src-tauri/tauri.conf.json`

**Interfaces:**
- Produces: konfigurasi jendela transparan dan bundel DLL yang dipakai Task 13; keputusan A atau B di `docs/spike-mpv.md`.

- [x] Minta izin unduh `libmpv-2.dll` (build LGPL) dan `libmpv-wrapper.dll`. Minta user path 2 film nyata: satu MKV dengan subtitle dalam, satu MP4.
- [x] Pasang `tauri-plugin-libmpv`. Set `transparent: true`. Halaman selain player memakai latar solid.
- [x] Buat halaman uji: buka file, pause, seek, tombol React di atas video.
- [x] Catat LULUS atau GAGAL untuk tiap baris:
  - Video tampil dan tombol di atasnya bisa diklik
  - Resize, minimize, pindah monitor, fullscreen
  - Seek cepat 20 kali, aplikasi tidak crash
  - Subtitle SRT, ASS, VTT luar, dan subtitle dalam
  - Ganti audio track, kecepatan 0.5x sampai 2x
  - Tutup player, buka film lain, 10 kali
  - Installer NSIS: aplikasi terpasang bisa memutar video
- [x] Tulis keputusan. **Ada yang GAGAL dan tidak bisa diperbaiki: berhenti, lapor user, bahas cara B.**
- [x] Commit `spike: validate mpv embedding`.

### Task 3: Database dan backup

**Hasil:** database lokal terbentuk sendiri, aman, dan punya backup.

**Files:** Create: `src-tauri/migrations/0001_init.sql`, `src-tauri/src/{db,backup}.rs`. Modify: `lib.rs`

**Interfaces:**
- Produces: `async fn open(path: &Path) -> AppResult<SqlitePool>`; `async fn test_pool() -> SqlitePool` (khusus tes); `async fn backup_if_due(pool: &SqlitePool, dir: &Path, now: DateTime<Utc>) -> AppResult<Option<PathBuf>>`; `async fn open_or_recover(db: &Path, backups: &Path) -> AppResult<(SqlitePool, Startup)>` dengan `enum Startup { Normal, Restored, Reset }`; command `database_status(): "normal" | "restored" | "reset"`, gagal dengan kode `DATABASE_UNAVAILABLE`; semua tabel di spec.

- [x] Tes gagal:
  - `migrations_run_twice_without_error`
  - `foreign_key_is_enforced`: `media_file` dengan `movie_id` palsu ditolak
  - `media_path_is_unique_per_folder`: pasangan `library_folder_id` + `rel_path` sama ditolak
  - `fts5_available`: `CREATE VIRTUAL TABLE ... USING fts5` jalan
  - `backup_runs_once_per_day_and_keeps_three`
  - `corrupt_db_is_restored_from_latest_backup`: file rusak disimpan sebagai `*.corrupt-<waktu>`, hasil `Restored`
- [x] Tulis migrasi sesuai tabel spec. Indeks: `movie(title)`, `movie(release_year)`, `movie(created_at)`, `media_file(movie_id)`, `media_file(fingerprint)`, `watch_progress(last_watched_at)`.
- [x] Buat `db.rs` dan `backup.rs`. Backup memakai `VACUUM INTO`, cek rusak memakai `PRAGMA quick_check`.
- [x] Sambungkan ke start aplikasi. Lokasi: app local data dir, file `reelvault.db`.
- [x] Tes lulus. Commit `feat: database and backup`.

### Task 4: Folder library dan ID drive

**Hasil:** folder bisa ditambah, disembunyikan, dan tetap dikenal walau huruf drive ganti.

**Files:** Create: `src-tauri/src/{volume,library}.rs`. Modify: `lib.rs`, `src/lib/api.ts`

**Interfaces:**
- Consumes: `SqlitePool`, `AppResult`.
- Produces: `trait Volumes { fn id_of(&self, path: &Path) -> AppResult<String>; fn root_of(&self, volume_id: &str) -> Option<PathBuf>; }` dengan `WindowsVolumes` dan `FakeVolumes` untuk tes; `fn resolve(v: &dyn Volumes, volume_id: &str, rel_path: &str) -> Option<PathBuf>`; `struct LibraryFolder`; command `add_library_folder(path)`, `list_library_folders()`, `remove_library_folder(folderId)`, `set_folder_enabled(folderId, enabled)`, `add_excluded_folder(folderId, path)`, `remove_excluded_folder(id)`.

- [x] Tes gagal:
  - `resolves_after_drive_letter_changes`: simpan di `E:`, drive jadi `F:`, hasil path `F:\Movies`
  - `resolve_returns_none_when_drive_absent`
  - `rejects_duplicate_and_nested_folder`: kode `FOLDER_ALREADY_COVERED`
  - `rejects_parent_of_a_library_folder`: kode `FOLDER_CONTAINS_LIBRARY_FOLDER`
  - `network_path_is_rejected`: `\\server\film` memberi kode `NETWORK_FOLDER_UNSUPPORTED`. Drive jaringan terpetakan (`Z:`) ditangani kode yang sama, belum dites di drive asli
  - `remove_keeps_media_and_progress`
  - `adding_removed_folder_again_restores_it`
- [x] Buat `volume.rs` dengan crate `windows` (`GetLogicalDrives`, `GetVolumeInformationW`). ID = serial volume dalam hex 8 digit.
- [x] Buat `library.rs`, daftarkan command, tambah fungsi di `api.ts`.
- [x] Tes lulus. Commit `feat: library folders`.

### Task 5: Baca nama file dan FFprobe

**Hasil:** dari satu file didapat judul, tahun, durasi, resolusi, codec.

**Files:** Create: `src-tauri/src/{filename,ffprobe}.rs`, `src-tauri/tests/fixtures/` (klip 1 detik). Modify: `tauri.conf.json` (`externalBin`)

**Interfaces:**
- Produces: `struct ParsedName { title: String, year: Option<i32> }`; `fn parse_name(file_name: &str) -> ParsedName`; `fn normalize_title(title: &str) -> String`; `struct ProbeInfo { container, duration_sec: Option<i64>, width: Option<i64>, height: Option<i64>, video_codec: Option<String>, audio_codec: Option<String> }`; `async fn probe(bin: &Path, file: &Path) -> AppResult<ProbeInfo>`.

- [x] Tes gagal untuk `parse_name`:

| Input | Judul | Tahun |
|---|---|---|
| `John Wick (2014).mkv` | John Wick | 2014 |
| `Mad.Max.Fury.Road.2015.1080p.BluRay.x264.mp4` | Mad Max Fury Road | 2015 |
| `Blade Runner 2049 (2017).mkv` | Blade Runner 2049 | 2017 |
| `1917.mkv` | 1917 | - |
| `2012 (2009).mkv` | 2012 | 2009 |
| `[Grup] Dune.2021.1080p.mkv` | Dune | 2021 |
| `Interstellar.mkv` | Interstellar | - |
| `Blade Runner 2049.mkv` | Blade Runner 2049 | - |
| `SITE.TLD-2001_ A Space Odyssey (1968)-1080p.mp4` | 2001 A Space Odyssey | 1968 |

- [x] Tes gagal: `normalize_title("Spider-Man:  No Way Home")` = `"spider man no way home"`.
- [x] Buat `filename.rs`. Tahun dalam kurung menang. Tanpa kurung, pakai angka 1900 sampai tahun depan yang terakhir dan bukan kata pertama. Tes lulus.
- [x] Minta izin unduh FFmpeg LGPL (`ffprobe.exe` dibundel, `ffmpeg.exe` hanya untuk membuat klip tes).
- [x] Tes gagal: klip MKV 320x240 memberi `width=320`, `height=240`, durasi 1; file teks bernama `.mkv` memberi kode `PROBE_FAILED`; proses lewat 30 detik dihentikan dengan kode `PROBE_TIMEOUT`.
- [x] Buat `ffprobe.rs` (`-print_format json -show_format -show_streams`, tanpa jendela konsol). Tes lulus.
- [x] Commit `feat: filename parser and ffprobe`.

### Task 6: Scanner

**Hasil:** folder dipindai di background. Scan ulang tidak membuat film ganda.

**Files:** Create: `src-tauri/src/scanner.rs`. Modify: `lib.rs`, `src/lib/api.ts`

**Interfaces:**
- Consumes: `resolve`, `parse_name`, `normalize_title`, `probe`.
- Produces: `struct ScanSummary { added, updated, unchanged, moved, missing, errors: Vec<ScanFileError> }`; `async fn scan_folder(ctx: &ScanContext, folder_id: &str) -> AppResult<ScanSummary>`; `async fn refresh_availability(ctx: &ScanContext) -> AppResult<Vec<String>>` (ID folder yang kembali online); `ScanContext.paused: Arc<AtomicBool>`; `async fn reindex_movie(conn: &mut SqliteConnection, movie_id: &str) -> AppResult<()>`; command `scan_library(folderId?)`, `cancel_scan()`, `refresh_availability()`, `relink_media(mediaId, path)`; event `scan_started`, `scan_progress {folderId, done, total, currentFile}`, `scan_completed {summary}`, `scan_error`.

- [x] Tes gagal (folder sementara, probe palsu):
  - `finds_videos_in_subfolders_and_ignores_other_files`
  - `skips_excluded_folders`
  - `rescan_creates_no_duplicates`: scan dua kali, jumlah `movie` dan `media_file` tetap
  - `unchanged_file_is_not_probed_again`
  - `same_title_and_year_share_one_movie`, `same_title_without_year_stays_separate`
  - `moved_file_keeps_id_and_progress`
  - `file_from_removed_folder_keeps_id_and_progress`: folder disembunyikan, lalu subfoldernya ditambah. Baris di folder tersembunyi dihitung "hilang" untuk aturan file pindah
  - `disabled_folder_is_not_scanned`
  - `deleted_file_becomes_missing_and_movie_stays`
  - `drive_removed_mid_scan_marks_offline_not_missing`
  - `unreadable_subfolder_leaves_status_unchanged`
  - `one_bad_file_does_not_stop_scan`: film tetap masuk, `probe_error` terisi
  - `interrupted_scan_resumes`: scan dibatalkan, ulang, hasil lengkap
  - `source_files_are_untouched`: isi dan tanggal ubah sama sebelum dan sesudah
  - `relink_outside_library_is_rejected`: kode `NOT_IN_LIBRARY`
- [x] Lokasi FFprobe saat jalan: `ffprobe.exe` di folder yang sama dengan `reelvault.exe` (`externalBin`).
- [x] Buat `scanner.rs`. Baca folder dengan `walkdir` di `spawn_blocking`, simpan tiap 50 file per transaksi, probe 2 sekaligus. Satu scan pada satu waktu. Event progres paling banyak 5 kali per detik.
- [x] Panggil `refresh_availability` saat start dan saat jendela aktif lagi.
- [x] Tes lulus. Commit `feat: media scanner`.

### Task 7: Layar onboarding dan kelola library

**Hasil:** user baru bisa pilih folder dan melihat scan berjalan.

**Files:** Create: `src/pages/welcome/`, `src/pages/library/`, `src/components/common/{ScanStatus,EmptyState,ErrorState}.tsx`

**Interfaces:**
- Consumes: command dan event Task 4 dan 6.
- Produces: hook `useScan(): { running, done, total, currentFile, summary }`; `<EmptyState>`; `<ErrorState>`.

- [x] Tes gagal: reducer `useScan` memproses started → progress → completed, dan menyimpan ringkasan.
- [x] Buat Welcome (tampil bila belum ada folder), pemilih folder Tauri, dan bar progres yang tampil di semua halaman.
- [x] Buat Library Management: daftar folder, status drive, scan terakhir, rescan, sembunyikan, folder dikecualikan, daftar file error, relink file hilang.
- [x] Panggil `database_status` saat start. `restored`: beri tahu backup terbaru dipakai. `reset`: beri tahu library mulai kosong dan file lama disimpan. `DATABASE_UNAVAILABLE`: tampilkan ErrorState satu layar penuh, jangan panggil command lain.
- [x] Teks konfirmasi hapus folder: "Folder disembunyikan dari library. File film tidak dihapus."
- [x] Cek nyata: tambah folder film user. UI tetap lancar saat scan. Tes lulus. Commit `feat: library screens`.

### Task 8: Data film

**Hasil:** backend bisa mencari, memfilter, mengurutkan film.

**Files:** Create: `src-tauri/src/movies.rs`. Modify: `lib.rs`, `src/lib/api.ts`

**Interfaces:**
- Consumes: `reindex_movie`, tabel Task 3.
- Produces: `struct MovieQuery { text, genre_ids, year_min, year_max, rating_min, runtime_min, runtime_max, resolution, favorites, watchlist, recently_watched, recently_added, sort, limit, offset }`; `struct MovieCard { id, title, release_year, rating, poster_path, status, position_sec, duration_sec, completed, favorite, in_watchlist }`; `struct MoviePage { items: Vec<MovieCard>, total: i64 }`; `struct MovieDetail` (semua metadata + `files`); command `get_movies(query)`, `get_movie_detail(movieId)`, `list_genres()`, `set_favorite(movieId, value)`, `set_watchlist(movieId, value)`, `hide_movie(movieId)`, `unhide_movie(movieId)`, `list_hidden_movies()`.
- `sort`: `title_asc title_desc added_desc added_asc year_desc rating_desc watched_desc`. `resolution`: `sd hd fhd uhd`.

- [x] Tes gagal:
  - `search_matches_title_year_genre_director_cast`
  - `search_matches_word_prefix`: `inter` menemukan Interstellar
  - `search_special_characters_do_not_error`: `"`, `*`, `-`, `'`, `AND`
  - `filters_combine_with_and`
  - satu tes untuk tiap nilai `sort`; nilai kosong selalu di akhir
  - `hidden_movies_and_removed_folders_are_excluded`
  - `offline_movie_is_still_listed`
  - `recently_added_means_last_30_days`
- [x] Buat `movies.rs`. Tiap kata cari dibungkus kutip ganda dan diberi akhiran `*`.
- [x] Tes lulus. Commit `feat: movie queries`.

### Task 9: Layar film dan detail

**Hasil:** koleksi tampil sebagai grid poster yang bisa dicari dan dibuka.

**Files:** Create: `src/components/movie-card/MovieCard.tsx`, `src/components/common/{MovieGrid,FilterBar}.tsx`, `src/pages/{movies,genres,movie-detail,watchlist,favorites,recently-watched}/`, `src/lib/format.ts`. Test: `src/lib/format.test.ts`

**Interfaces:**
- Consumes: `getMovies`, `getMovieDetail`, `listGenres`, `setFavorite`, `setWatchlist`.
- Produces: `<MovieCard movie onPlay>`, `<MovieGrid query>`, `formatRuntime(minutes: number | null): string`, `formatSize(bytes: number): string`.

- [x] Tes gagal: `formatRuntime(169)` = `"2j 49m"` (`id`) dan `"2h 49m"` (`en`), `null` = `""`; `formatSize(1610612736)` = `"1.5 GB"`.
- [x] Buat MovieCard: poster atau kotak berjudul, tahun, rating, status tidak tersedia, hover dengan tombol Play, context menu (favorite, sembunyikan, rescan folder).
- [x] Buat grid virtual, search (tunda 200 ms), filter, sort. Filter disimpan di URL, jadi tombol Back mengembalikan keadaan.
- [x] Buat halaman detail sesuai PRD 4.5, plus pilihan file bila lebih dari satu. Play dan Resume masih mati sampai Task 13.
- [x] Cek: semua bisa dipakai dengan keyboard, fokus terlihat. Tes lulus. Commit `feat: movie screens`.

### Task 10: TMDB dan cache poster

**Hasil:** poster dan sinopsis datang sendiri, tersimpan untuk offline.

**Files:** Create: `src-tauri/src/{tmdb,metadata,artwork,settings}.rs`. Modify: `tauri.conf.json` (asset protocol hanya untuk folder artwork)

**Interfaces:**
- Produces: `trait MetadataProvider { async fn search(&self, title: &str, year: Option<i32>) -> AppResult<Vec<Candidate>>; async fn details(&self, id: &str) -> AppResult<ProviderMovie>; }`; `struct Candidate { id, title, original_title, year, overview, poster_url }`; `fn choose(candidates: &[Candidate], title: &str, year: Option<i32>) -> MatchDecision` (`Auto(id) | Review | None`); `get_setting<T>(pool, key)`, `set_setting<T>(pool, key, value)`; command `get_settings()`, `update_setting(key, value)`, `refresh_metadata(movieId?)`, `search_candidates(title, year)`, `apply_candidate(movieId, candidateId)`, `update_movie_metadata(movieId, patch)`, `unlock_field(movieId, field)`, `set_custom_artwork(movieId, kind, path)`, `clear_artwork_cache()`; event `metadata_progress {done, total, error}`, `movie_updated {movieId}`.

- [x] Tes gagal (server HTTP palsu):
  - `choose`: satu hasil persis → `Auto`; dua hasil persis → `Review`; tahun beda → `Review`; tahun tidak diketahui → `Review`; kosong → `None`
  - `disabled_lookup_sends_no_request`, `missing_key_sends_no_request`
  - `request_contains_no_file_path`
  - `locked_field_is_not_overwritten`
  - `offline_leaves_movie_pending`, `rate_limit_429_waits_and_retries`
  - `same_tmdb_id_merges_movies_and_keeps_progress`
  - `clear_cache_keeps_custom_artwork`
  - `metadata_update_reindexes_search`
- [x] Buat provider TMDB (poster `w342`, backdrop `w1280`). Antrean satu per satu setelah scan. Poster ditulis ke file sementara lalu di-rename.
- [x] Artwork buatan user di `artwork/custom/`, maksimal 10 MB, hanya JPG, PNG, WebP.
- [x] API key tidak pernah ditulis ke log. Tes lulus. Commit `feat: metadata and artwork`.

### Task 11: Layar pilih hasil dan edit metadata

**Hasil:** film yang salah atau ragu bisa dibetulkan user.

**Files:** Create: `src/pages/movie-detail/{MatchDialog,EditMetadataDialog}.tsx`, `src/pages/movies/NeedsReview.tsx`

**Interfaces:** Consumes: command Task 10.

- [x] Tes gagal: validasi form: judul kosong ditolak, tahun di luar 1888–2100 ditolak, rating di luar 0–10 ditolak.
- [x] Buat MatchDialog: cari ulang dengan judul dan tahun lain, pilih hasil, atau isi manual.
- [x] Buat EditMetadataDialog: semua field PRD 4.4, ganti poster dan backdrop, tanda kunci per field dengan tombol buka kunci.
- [x] Buat daftar "Perlu dicek" dengan jumlah di halaman Movies. Tambah "Edit metadata" ke context menu.
- [x] Cek nyata: user mengisi API key sendiri lewat layar sementara di dialog. Poster muncul, lalu tetap tampil saat internet mati.
- [x] Tes lulus. Commit `feat: metadata editing`.

### Task 12: Progres dan persiapan putar

**Hasil:** backend tahu file mana diputar, dari detik berapa, dan kapan selesai.

**Files:** Create: `src-tauri/src/playback.rs`. Modify: `lib.rs`, `src/lib/api.ts`

**Interfaces:**
- Consumes: `resolve`, `ScanContext.paused`, `get_setting`. Bila Task 10 belum ada, buat `settings.rs` di task ini.
- Produces: `struct PlaybackInfo { media_file_id, movie_id, title, path, start_sec, duration_sec }`; command `prepare_playback(movieId, mediaId?, resume)`, `save_watch_progress(mediaId, positionSec, durationSec)`, `end_playback()`, `reset_progress(mediaId)`, `get_continue_watching()`; `fn is_completed(position: i64, duration: i64) -> bool`.

- [x] Tes gagal:
  - `is_completed(90, 100)` = true, `(89, 100)` = false, `(50, 0)` = false
  - `resume_uses_last_watched_file`
  - `play_starts_at_zero`, `resume_completed_movie_starts_at_zero`
  - `each_file_keeps_own_progress`
  - `unknown_duration_does_not_erase_known_duration`
  - `offline_file_returns_DRIVE_OFFLINE`, `missing_file_returns_FILE_MISSING`
  - `falls_back_to_other_available_file`: hanya bila `mediaId` tidak diminta
  - `continue_watching_excludes_completed_and_under_30_seconds`
  - `scan_pauses_while_playing_and_resumes_after_end`
- [x] Buat `playback.rs`. Tes lulus. Commit `feat: playback state`.

### Task 13: Layar player

**Hasil:** film bisa ditonton di dalam aplikasi dan dilanjutkan nanti.

**Files:** Create: `src/pages/player/PlayerPage.tsx`, `src/components/player/{Controls,Timeline,PlayerMenu}.tsx`, `src/lib/{mpv,playQueue}.ts`. Test: `src/lib/{mpv,playQueue}.test.ts`. Delete: `PlayerSpike.tsx`, rute `player-spike`, dan izin jendela di `capabilities/default.json` yang tidak dipakai lagi

**Interfaces:**
- Consumes: Task 12, keputusan Task 2.
- Produces: `openPlayer({ movieId, mediaId?, resume, queue: string[] })`; `parseTracks(trackList): { audio: Track[], subtitles: Track[] }`; `neighbors(queue: string[], id: string): { prev?: string, next?: string }`.

- [x] Tes gagal: `neighbors` di awal, tengah, akhir daftar; `parseTracks` memisah audio dan subtitle serta menandai yang aktif.
- [x] Baca `docs/spike-mpv.md` bagian "Wajib untuk Task 13". Empat aturan itu mengikat.
- [x] Buat `mpv.ts`: satu-satunya file yang memanggil plugin. Opsi: `sub-auto=exact`, `keep-open=yes`, `hwdec=auto-safe`, `slang` ikut bahasa aplikasi. `alang` menunggu setting audio di Task 15.
- [x] Buat kontrol PRD 4.6: play/pause, maju/mundur 10 detik, timeline, volume, fullscreen, kecepatan 0.5–2x, subtitle (dan pilih file subtitle), audio, rasio, film sebelum/sesudah.
- [x] Pintasan: Space, panah kiri/kanan, panah atas/bawah, F, M, Esc. Kontrol sembunyi setelah 3 detik diam.
- [x] Simpan progres tiap 5 detik, saat pause, seek, ganti film, keluar player, dan tutup jendela (tunggu simpan, batas 2 detik).
- [x] Error jelas untuk `DRIVE_OFFLINE`, `FILE_MISSING`, dan file gagal diputar. Drive dicabut saat menonton: progres aman, pesan tampil.
- [x] Hidupkan Play dan Resume di card dan halaman detail.
- [x] Cek nyata: tonton, tutup paksa lewat Task Manager, buka lagi. Posisi mundur paling banyak 5 detik.
- [x] Tes lulus. Commit `feat: video player`.

### Task 14: Dashboard

**Hasil:** halaman Home seperti layanan streaming.

**Files:** Create: `src/components/carousel/Carousel.tsx`, `src/pages/home/{HomePage,Hero}.tsx`, `src/lib/hero.ts`. Test: `src/lib/hero.test.ts`

**Interfaces:**
- Consumes: `getMovies`, `getContinueWatching`, `listGenres`, `openPlayer`.
- Produces: `pickHero(movies: MovieCard[], date: Date): MovieCard | null`.

- [x] Tes gagal: `pickHero` sama sepanjang satu hari, hanya memilih film `available`, dan `null` untuk daftar kosong.
- [x] Buat Hero, Continue Watching (bar progres, Resume), Recently Added, Recently Watched, Watchlist, dan genre. Baris kosong tidak tampil. Tiap baris paling banyak 20 film.
- [x] Belum ada folder: tampil Welcome. Ikuti `prefers-reduced-motion`.
- [x] Tes lulus. Commit `feat: dashboard`.

### Task 15: Settings dan export/import

**Hasil:** semua pilihan PRD 4.9 berfungsi.

**Files:** Create: `src/pages/settings/`, `src-tauri/src/transfer.rs`. Modify: `settings.rs`, `src/lib/mpv.ts`

**Interfaces:**
- Produces: command `export_library(path)`, `import_library(path) -> ImportSummary { matched, unmatched }`, `get_storage_info()`.

- [x] Tes gagal:
  - `export_excludes_api_key`
  - `import_matches_by_fingerprint_then_title_and_year`
  - `import_does_not_overwrite_locked_fields`
  - `invalid_file_changes_nothing`: kode `INVALID_IMPORT`
- [x] General: buka saat Windows start, tema, bahasa, halaman awal.
- [x] Library: folder, scan saat start, scan saat drive kembali, folder dikecualikan, film tersembunyi.
- [x] Playback: kecepatan, bahasa subtitle dan audio, perilaku resume (tanya / selalu / tidak), hardware acceleration.
- [x] Metadata: nyala/mati, API key (tersamar), refresh semua. Hapus layar API key sementara dari Task 11.
- [x] Storage: lokasi database dan cache (tampil dan buka folder, tidak bisa dipindah), ukuran, hapus cache, export/import, waktu backup terakhir.
- [ ] About: logo TMDB dan teks "This product uses the TMDB API but is not endorsed or certified by TMDB." Tambah lisensi mpv dan FFmpeg. (Teks dan lisensi sudah. Logo menunggu izin unduh.)
- [x] Tes lulus. Commit `feat: settings`.

### Task 16: Uji akhir dan installer

**Hasil:** MVP terpasang dan terbukti lulus PRD bab 12.

**Files:** Create: `src-tauri/tests/large_library.rs`, `docs/acceptance.md`

- [ ] Tes `ten_thousand_movies`: 10.000 film, `get_movies` dengan cari + filter di bawah 100 ms pada build release.
- [ ] Cek nyata dengan 10.000 data: scroll lancar, dashboard tampil di bawah 2 detik.
- [ ] Uji HDD bersama user: cabut saat diam, saat scan, saat menonton. Pasang lagi dengan huruf drive lain.
- [ ] Uji tanpa internet: semua fitur PRD 8.2.
- [ ] Uji format: 7 ekstensi, H.264, HEVC, AV1. Tulis hasil nyata.
- [ ] Buat installer NSIS. Pasang, jalankan, perbarui, copot. Data library tetap ada setelah pembaruan.
- [ ] Isi `docs/acceptance.md`: 14 butir PRD bab 12, masing-masing LULUS atau GAGAL dengan bukti.
- [ ] Commit `chore: mvp acceptance`.
