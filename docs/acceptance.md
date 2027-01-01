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

# Uji akhir series (Task 28)

**Hasil: semua lulus.** Yang belum diuji ada di bagian akhir.

Diuji 2026-12-29 di komputer yang sama, dengan versi 0.2.0 yang dipasang lewat installer dan identitas uji `com.reelvault.test`. Video uji dibuat sendiri, 2 menit per file.

## Naik dari 0.1.0

Library dibuat dengan 0.1.0 yang dipasang: 2 film dan 7 episode yang masih tampil sebagai film sendiri-sendiri. Lalu 0.2.0 dipasang di atasnya, dibuka, dan di-scan.

| Yang dicek | Hasil |
|---|---|
| Film | LULUS. Judul, posisi 50 detik, Daftar Tonton, dan sinopsis tulisan sendiri tetap ada |
| Episode | LULUS. 7 kartu jadi 2 series, isi 3 dan 4 episode |
| Progres episode | LULUS. Yang selesai tetap selesai, yang di detik 45 tetap di detik 45 |
| Favorit pada satu episode | LULUS. Pindah ke seriesnya |
| Cadangan | LULUS. `before-migration-3.db` dibuat sebelum database diubah |

## Alur penuh

| Yang dicoba | Hasil |
|---|---|
| Batch anime `[Grup] Judul - 01 [1080p].mkv` | LULUS |
| Series dua musim | LULUS |
| Folder campuran film dan series | LULUS. 1 film dan 1 series |
| `SP1` dan `NCOP1` | LULUS. Masuk Spesial dan Lainnya |
| Tiga film `Kota 1` sampai `Kota 3` terbaca sebagai series | LULUS. "Jadikan film" membuat tiga film |
| Episode 4 dipindah ke musim 2 | LULUS |
| Putar | LULUS. Lanjut dari posisi terakhir, panel hitung mundur muncul, episode berikutnya terputar sendiri |
| Scan ulang | LULUS. Semua pembetulan tetap |
| File video | LULUS. Ukuran dan waktu ubah sama sebelum dan sesudah |

## Kecepatan

10.000 film, 200 series berisi 50 episode, dan 1 dari 20 file pernah diputar. Batasnya 100 ms.

**LULUS** dengan prosesor di 85 sampai 91% dari kecepatan dasarnya. Tes dijalankan tujuh kali berturut-turut, dan angka di bawah adalah yang terburuk dari tujuh itu:

| Query | Waktu |
|---|---|
| Semua film dan series | 81 ms |
| Film saja | 72 ms |
| Series saja | 31 ms |
| Cari kata yang cocok dengan semua judul | 93 ms |
| Cari nama pemeran | 44 ms |
| Cari dengan semua filter | 90 ms |
| Terakhir ditonton | 48 ms |
| Urut rating | 97 ms |
| Lanjutkan menonton | 47 ms |

Urut rating mepet ke batas. Diukur lagi 1 Januari 2027 dengan prosesor di 84%, enam kali: 99 sampai 105 ms, jadi kadang lewat. Daftar lain tetap di bawah 100 ms. Saat laptop menahan prosesor di sekitar 58%, tes gagal: empat daftar terbesar dan "Film saja" butuh 115 sampai 162 ms.

Query diperbaiki selama task ini. Diukur dengan prosesor tertahan dan setelan build yang sama, semua film dan series turun dari 252 ke 157 ms, dan Lanjutkan menonton dari 162 ke 72 ms. Cari nama pemeran naik dari 43 ke 72 ms, karena episode kini dibaca bersamaan dengan daftarnya.

## Installer 0.2.0

| Langkah | Hasil |
|---|---|
| Pasang di atas 0.1.0 lewat jendela installer | LULUS. Semua file data sama persis |
| Copot | LULUS. Folder aplikasi, pintasan, dan entri Windows hilang. Semua file data sama persis |

Installer 76 MB, terpasang 242 MB. Yang diuji memakai identitas uji. Installer dengan identitas asli sudah dibuat, tetapi belum dipasang.

## Belum diuji

- File series asli. Tidak ada contoh yang tersedia.
- Series dengan TMDB asli.
- Mencabut HDD saat menonton series. Baru disimulasikan.

## File yang dihapus (1 Januari 2027)

Diuji di aplikasi asli dengan data uji: 3 film dan 1 series berisi 3 episode.

| Uji | Hasil |
|---|---|
| Film dihapus, lalu diputar | LULUS. Player bilang filenya tidak ada. Film keluar dari daftar film, Beranda, dan Lanjutkan Menonton tanpa scan |
| Episode yang sudah ditonton dihapus, lalu scan | LULUS. Episode tidak tampil dan tidak dihitung. Series tetap di Lanjutkan Menonton, lanjut ke episode berikutnya |
| Semua episode dihapus | LULUS. Series tidak tampil |
| Halaman folder | LULUS. File yang dihapus terpisah dari file yang rusak, tanpa warna merah |
| File dikembalikan, lalu scan | LULUS. Film dan series muncul lagi dengan posisi, hitungan, dan favoritnya |

Kecepatan tidak berubah. Build lama dan baru dijalankan bergantian enam kali, dengan selisih nilai tengah paling banyak 4 ms.
