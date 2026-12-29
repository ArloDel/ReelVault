# ReelVault

Koleksi film, series, dan anime di laptop dan HDD-mu, rapi dalam satu aplikasi Windows. Pilih foldernya, ReelVault mencari isinya, mengambil poster dan info, lalu memutarnya. Tanpa akun dan tanpa server.

![Halaman beranda: film pilihan hari ini dan deretan Lanjutkan Menonton](docs/images/beranda.webp)

## Fitur

- **Scan folder dan subfolder.** Mengenali MP4, MKV, AVI, MOV, WMV, WebM, dan M4V.
- **Series dan anime.** Episode dikelompokkan per series dan musim dari nama filenya. Episode berikutnya terputar sendiri.
- **HDD eksternal.** Film tetap terdaftar saat drive dilepas, dan kembali bisa diputar saat drive dipasang, walau huruf drive berubah.
- **Pemutar di dalam aplikasi.** Memutar H.264, HEVC, AV1, dan lainnya, dengan pilihan audio, subtitle, dan kecepatan.
- **Lanjut dari posisi terakhir.** Posisi tonton tersimpan sendiri.
- **Cari dan saring.** Judul, tahun, genre, sutradara, pemeran, rating, durasi, dan resolusi. Diuji dengan 10.000 film dan 10.000 episode.
- **Daftar Tonton dan Favorit.**
- **Poster dan info dari TMDB.** Opsional. Semuanya juga bisa diisi dan diubah sendiri.
- **Bahasa Indonesia dan Inggris**, tema gelap dan terang.

File film hanya dibaca. ReelVault tidak pernah mengubah, memindahkan, atau menghapusnya.

## Tampilan

### Film

![Halaman Film: pencarian, filter, dan poster](docs/images/film.webp)

### Series

![Halaman series: daftar episode per musim dan tombol lanjutkan](docs/images/series.webp)

### Detail

![Halaman detail: sinopsis, pemeran, info file, dan tombol lanjutkan](docs/images/detail.webp)

### Pemutar

![Pemutar film dengan subtitle dan kontrol](docs/images/pemutar.webp)

### Library

![Halaman Library: daftar folder film](docs/images/library.webp)

Semua film, series, nama, dan poster di gambar ini karangan, dibuat khusus untuk contoh.

## Mulai memakai

Belum ada installer untuk diunduh. Buat sendiri lewat langkah di [Membangun dari kode](#membangun-dari-kode), lalu:

1. Jalankan installer. Tidak perlu izin admin. Installer belum ditandatangani, jadi Windows bisa memberi peringatan.
2. Buka ReelVault dan pilih folder film.
3. Untuk poster dan info otomatis, buat API key gratis di [themoviedb.org](https://www.themoviedb.org/settings/api) dan masukkan di Pengaturan.

Saat memperbarui, biarkan "Delete the application data" kosong. Pilihan itu menghapus library.

### Nama file series

Nama yang umum dikenali sendiri, misalnya:

| Nama file | Dibaca sebagai |
|---|---|
| `Pasar Malam S01E05.mkv` | Musim 1 episode 5 |
| `[Grup] Pasar Malam - 05 [1080p].mkv` | Episode 5 |
| `[Grup] Pasar Malam - SP1.mkv` | Spesial 1 |

Salah baca? Buka menu di samping episode, atau klik kanan kartu film. Dari sana nomornya bisa diubah, episode bisa dipindah ke series lain, dan episode bisa dijadikan film. Nama filenya tidak berubah.

### Tombol di pemutar

| Tombol | Fungsi |
|---|---|
| Spasi | Putar atau jeda |
| Kiri, Kanan | Mundur atau maju 10 detik |
| Atas, Bawah | Volume |
| M | Bisukan |
| F | Layar penuh |
| Esc | Keluar dari layar penuh, atau kembali |

## Data dan privasi

- Library, posisi tonton, dan poster tersimpan di komputermu, di `%LOCALAPPDATA%\com.reelvault.desktop`.
- Internet hanya dipakai untuk TMDB. Yang dikirim: judul, tahun, bahasa, dan API key kamu. Bisa dimatikan di Pengaturan.
- Tanpa internet, semua fitur lain tetap jalan.
- Database dicadangkan sekali sehari. Data library juga bisa diekspor dan diimpor.

## Membangun dari kode

Yang dibutuhkan:

- Windows 11. Windows 10 belum diuji.
- [Node.js](https://nodejs.org) dan [Rust](https://rustup.rs) versi terbaru
- [Syarat Tauri untuk Windows](https://v2.tauri.app/start/prerequisites/#windows): Microsoft C++ Build Tools dan WebView2

Tiga file ini tidak ada di Git karena besar. Tanpa file ini, build gagal. Versi yang dipakai dan SHA-256 ada di [docs/spike-mpv.md](docs/spike-mpv.md).

| File | Taruh di | Sumber |
|---|---|---|
| `libmpv-2.dll` (LGPL, x86_64) | `src-tauri/lib/` | [zhongfly/mpv-winbuild](https://github.com/zhongfly/mpv-winbuild/releases) |
| `libmpv-wrapper.dll` | `src-tauri/lib/` | [nini22P/libmpv-wrapper](https://github.com/nini22P/libmpv-wrapper/releases) |
| `ffprobe.exe` (LGPL), ganti nama jadi `ffprobe-x86_64-pc-windows-msvc.exe` | `src-tauri/binaries/` | [BtbN/FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds/releases) |

Lalu:

```powershell
npm install
npm run tauri dev     # jalankan saat mengembangkan
npm run tauri build   # buat installer
```

Installer muncul di `src-tauri/target/release/bundle/nsis/`.

### Tes

```powershell
npm test -- --run
cargo test --manifest-path src-tauri/Cargo.toml
```

Tes kecepatan dengan 10.000 film dan 10.000 episode hanya jalan di mode release:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --release --test large_library -- --nocapture
```

## Teknologi

Tauri 2 dan Rust di belakang, React dan TypeScript di depan. Data di SQLite, video diputar libmpv, info file dibaca FFprobe.

- Rancangan: [film](docs/superpowers/specs/2026-12-21-reelvault-design.md), [series](docs/superpowers/specs/2026-12-29-series-design.md)
- [Kebutuhan produk](ReelVault_PRD_v1.1.md)
- [Hasil uji akhir](docs/acceptance.md), termasuk yang belum diuji

## Kredit

- Pemutaran video oleh [mpv](https://mpv.io) dan pembacaan file oleh [FFmpeg](https://ffmpeg.org), keduanya di bawah LGPL.
- This product uses the TMDB API but is not endorsed or certified by TMDB.
