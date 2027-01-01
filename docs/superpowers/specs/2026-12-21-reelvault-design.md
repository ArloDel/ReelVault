# ReelVault – Desain MVP

Sumber: `ReelVault_PRD_v1.1.md`. Dokumen ini mencatat keputusan di atas PRD. Bila bertentangan, dokumen ini yang dipakai.

## Tujuan

Ubah kumpulan file film lokal jadi library rapi seperti Netflix. Alur inti: Discover → Organize → Browse → Play → Resume. Jalan tanpa internet.

**Gagal bila:** file film berubah atau terhapus, riwayat tontonan hilang karena HDD dilepas, atau UI macet saat scan.

**Bukan bagian MVP:** semua di PRD 3.2 dan 3.3, menu Collections, folder jaringan (NAS/UNC), Linux, macOS.

## Pilihan cara player

| Cara | Untung | Rugi |
|---|---|---|
| **A. libmpv di bawah webview transparan (dipilih user)** | Satu jendela, kontrol desain sendiri | Paling sulit, plugin kecil |
| B. mpv di jendela terpisah (cadangan) | Mudah, stabil | Terasa dua aplikasi |
| C. `<video>` browser | Tanpa library tambahan | Banyak MKV/codec gagal, langgar PRD |

A memakai `tauri-plugin-libmpv`. Diuji di Task 2. Gagal di situ: pindah ke B sebelum lanjut.

## Arsitektur

```text
React UI --command--> Rust --> SQLite, FFprobe, TMDB, cache poster
   ^------event------- Rust
   |
   +--tauri-plugin-libmpv--> libmpv --> file film (hanya baca)
```

- UI tidak menyentuh filesystem. Path film untuk player datang dari command `prepare_playback`.
- Progres dikirim UI ke Rust lewat `save_watch_progress`. Rust yang menulis database.
- Backend dibagi per fitur (`scanner.rs`, `movies.rs`), bukan per lapisan seperti saran PRD 9.4. File yang berubah bersama ada di satu tempat.

## Data

| Tabel | Kolom penting |
|---|---|
| `library_folder` | `volume_id`, `rel_path`, `last_known_path`, `is_enabled`, `removed_at` |
| `excluded_folder` | `library_folder_id`, `rel_path` |
| `movie` | kolom PRD, `directors_json`, `cast_json`, `tmdb_id`, `match_state`, `locked_fields_json`, `favorited_at`, `watchlisted_at`, `hidden_at` |
| `media_file` | kolom PRD, `rel_path`, `modified_at`, `fingerprint`, `width`, `height`, `video_codec`, `audio_codec`, `status`, `probe_error` |
| `genre`, `movie_genre` | sesuai PRD |
| `watch_progress` | kunci utama `media_file_id`, `position_sec`, `duration_sec`, `completed`, `last_watched_at` |
| `setting` | `key`, `value` |
| `movie_fts` | FTS5: judul, judul asli, tahun, genre, sutradara, pemeran |

Sutradara, pemeran, favorit, dan watchlist cukup kolom di `movie`. Tidak perlu tabel sendiri.

## Aturan

1. **Drive:** folder dikenali dari serial volume + path relatif. Huruf drive boleh ganti.
2. **Status file:** `available`, `offline` (drive lepas), `missing` (drive ada, file tidak ada). Film atau episode yang semua filenya `missing` tidak ditampilkan. Datanya tetap disimpan, dan muncul lagi bila file kembali.
3. **File berubah:** dilewati bila ukuran dan tanggal sama.
4. **Fingerprint:** BLAKE3 dari ukuran + 64 KB awal + 64 KB akhir.
5. **File pindah:** file baru dengan fingerprint sama, dan file lama hilang saat drive-nya ada, dianggap file yang sama. Riwayat ikut.
6. **Satu film, banyak file:** digabung bila judul (dinormalkan) dan tahun sama. Tanpa tahun, tidak digabung.
7. **Hapus folder / film:** disembunyikan. Riwayat tetap ada. Bisa dikembalikan.
8. **Field yang diedit user:** dikunci. TMDB tidak menimpa.
9. **Cocok TMDB otomatis:** hanya bila tepat satu hasil punya judul dan tahun sama. Selain itu user memilih.
10. **Resume:** pakai file yang terakhir ditonton. Selesai pada 90%. Film selesai keluar dari Continue Watching.
11. **Scan jeda** selama film diputar. FFprobe paling banyak 2 sekaligus, batas 30 detik per file.
12. **Backup:** harian saat start, simpan 3. Database rusak: file rusak disimpan, backup terbaru dipakai, user diberi tahu.

## Keputusan yang kuambil, belum kamu bahas

- Windows 10/11 64-bit dulu.
- Bahasa UI: Indonesia dan Inggris. Awalnya ikut bahasa Windows.
- Tema: gelap (bawaan) dan terang.
- API key TMDB diisi user sendiri di Settings. Disimpan lokal, tidak ikut export.
- "Automatic scanning" = scan ulang saat drive kembali tersambung. Bukan pemantau file terus-menerus.
- Subtitle eksternal ditemukan oleh mpv sendiri (`sub-auto=exact`).
- Next/Previous mengikuti urutan daftar tempat film dibuka.

## Risiko terbuka

- Syarat TMDB: non-komersial, wajib atribusi, cache hanya "waktu wajar". Baca lagi sebelum aplikasi disebar.
- `tauri-plugin-libmpv`: satu proyek kecil, lisensi MPL-2.0. Pakai build libmpv LGPL.
