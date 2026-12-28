# Uji akhir MVP (Task 16)

**Hasil: 14 dari 14 butir PRD bab 12 LULUS.**

Diuji 2026-12-28 di Windows 11, RTX 3050 Laptop. Aplikasi dibangun mode release dan dipasang lewat installer, memakai identitas uji `com.reelvault.test` supaya library asli tidak tersentuh. Film uji dibuat sendiri. HDD: ST2000LM003 2 TB, USB.

## PRD bab 12

| No | Butir | Hasil | Bukti |
|---|---|---|---|
| 1 | Pasang dan jalankan | LULUS | Installer NSIS 76 MB. Pasang, jalankan, perbarui, copot. Lihat "Installer" |
| 2 | Tambah folder dari laptop atau HDD eksternal | LULUS | Folder di C: dan di HDD USB |
| 3 | Scan video dan subfolder | LULUS | 7 ekstensi, subfolder dua tingkat. File rusak dilaporkan, scan tetap jalan |
| 4 | Hasil scan tersimpan | LULUS | Film dan progres masih ada setelah aplikasi dibuka ulang |
| 5 | Poster dan info film | LULUS | 10.000 film dengan poster lokal. Pengambilan dari TMDB diuji di Task 10 dan 11 dengan server tiruan |
| 6 | Cari dan filter | LULUS | Tes `ten_thousand_movies` dan pencarian di aplikasi |
| 7 | Halaman detail | LULUS | Dibuka untuk tiap film uji |
| 8 | Putar film | LULUS | Semua format di bawah, laju 0,97 sampai 1,01 |
| 9 | Pilih subtitle | LULUS | SRT, ASS, VTT di luar file dan 2 subtitle di dalam file terbaca. Pemilihan diuji di Task 13 |
| 10 | Simpan dan lanjutkan progres | LULUS | Berhenti di 47,3 detik, tersimpan 47, lanjut dari 47 setelah aplikasi dibuka ulang |
| 11 | Watchlist dan Favorites | LULUS | Lewat tombol di halaman detail, tetap ada setelah dibuka ulang |
| 12 | Tanpa internet | LULUS | Lihat "Tanpa internet" |
| 13 | File film tidak diubah | LULUS | Ukuran dan waktu ubah semua file sama sebelum dan sesudah uji format dan uji HDD |
| 14 | HDD dilepas dan dipasang lagi | LULUS | Lihat "HDD" |

## 10.000 film

`cargo test --release --test large_library -- --nocapture`, batas 100 ms:

| Query | Waktu |
|---|---|
| Semua film | 75 ms |
| Cari kata yang cocok dengan semua film | 81 ms |
| Cari nama pemeran | 13 ms |
| Cari dengan semua filter | 62 ms |
| Terakhir ditonton | 20 ms |
| Urut rating | 75 ms |

Di aplikasi, dengan 10.000 poster:

| Butir | Hasil |
|---|---|
| Buka aplikasi sampai dashboard tampil (batas 2 detik) | 1,1 dan 1,5 detik |
| Buka halaman Movies | 43 ms |
| Scroll biasa | 7 ms per gambar, terburuk 14 ms |
| Scroll sangat cepat | 7 ms per gambar, terburuk 35 ms |
| Hasil cari setelah huruf terakhir | 0,3 detik |

## Format

Tiap file 30 detik, 1280 x 720. Klip VP9 8 detik.

| Ekstensi | Video | Audio | Dekode | Hasil |
|---|---|---|---|---|
| mp4 | H.264 | AAC | GPU | LULUS |
| mp4 | HEVC | AAC | GPU | LULUS |
| mkv | HEVC | AAC | GPU | LULUS |
| mkv | AV1 | Opus | GPU | LULUS |
| mov | H.264 | AAC | GPU | LULUS |
| m4v | H.264 | AAC | GPU | LULUS |
| webm | AV1 | Opus | GPU | LULUS |
| webm | VP9 | Opus | GPU | LULUS |
| avi | MPEG-4 | MP3 | CPU | LULUS |
| wmv | WMV2 | WMA2 | CPU | LULUS |

File rusak: muncul pesan "Film ini tidak bisa diputar", aplikasi tetap jalan.

## Tanpa internet

Internet aplikasi diputus lewat proxy mati, dengan kunci TMDB palsu supaya aplikasi benar-benar mencoba. Kabel jaringan tidak dicabut.

Lulus: buka aplikasi, lihat koleksi, detail, putar, lanjutkan, watchlist, edit metadata, scan folder. Permintaan ke TMDB menjawab `TMDB_OFFLINE` dan tidak mengganggu yang lain.

## HDD

Kabel USB dicabut dan dipasang lagi oleh user, 2.002 file.

| Saat | Hasil |
|---|---|
| Diam | Semua film `offline`, tidak ada yang `missing`. Data utuh. Kembali `available` setelah dipasang |
| Scan | Berhenti 1,2 detik setelah dicabut, tidak ada `missing`. Lanjut sendiri setelah dipasang, 2.002 film, tidak ada ganda |
| Menonton | Pesan "Drive tidak tersambung". Posisi tersimpan. "Coba lagi" melanjutkan dari situ |
| Huruf drive J: jadi M: | Lokasi film ikut berubah. Scan ulang: 0 baru, 0 pindah, 0 hilang |

## Installer

| Langkah | Hasil |
|---|---|
| Pasang | LULUS, tanpa izin admin, 242 MB |
| Perbarui lewat jendela installer | LULUS. Isi database sama persis |
| Copot | LULUS. Folder aplikasi, pintasan, dan entri Windows hilang. Data library tetap ada |

- Installer belum ditandatangani, jadi Windows SmartScreen bisa memberi peringatan.
- Saat memperbarui, installer menawarkan "Uninstall before installing". Centang "Delete the application data" kosong secara bawaan. Bila dicentang, library terhapus.
- Memperbarui dengan cara itu mematikan "Buka saat Windows menyala". Nyalakan lagi di Settings.

## Cacat yang ditemukan dan diperbaiki

1. Daftar 10.000 film butuh 143 ms. Sekarang di bawah 100 ms.
2. HDD dicabut saat scan membuat film yang sedang dibaca dicap rusak selamanya.
3. Kartu film tidak menunjukkan drive lepas sampai pindah halaman.

Perbaikan nomor 2 disempurnakan dan nomor 3 dibuat setelah uji cabut kabel. Keduanya diuji dengan drive yang disimulasikan, bukan dengan mencabut kabel lagi.

## Belum diuji

- Pindah ke monitor kedua.
- "Buka saat Windows menyala" dengan menyalakan ulang Windows.
- TMDB dengan kunci asli.
- Windows 10 dan komputer lain.
