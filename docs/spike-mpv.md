# Uji MPV (Task 2)

**Keputusan: cara A dipakai.** libmpv menggambar di jendela Tauri, di bawah webview transparan.

Diuji 2026-12-21 di Windows 11, RTX 3050 Laptop, layar 1536 x 864 skala 125%.

## Versi

| Bagian | Versi | SHA-256 arsip |
|---|---|---|
| `tauri-plugin-libmpv` + `-api` | 0.3.2 | - |
| `libmpv-2.dll` (LGPL, x86_64) | zhongfly/mpv-winbuild 2026-12-20-ec87451370 | `6b21e1873a82c0957cb10b94226cf5854122330ade171d3bffc82da6ec5688f8` |
| `libmpv-wrapper.dll` | nini22P/libmpv-wrapper v0.1.1 | `d2ff8b2edcd34d2968e544adaa915e5e5c48eb1a0995945005269c2af119a492` |
| `ffprobe.exe` (LGPL v3, Task 5) | BtbN/FFmpeg-Builds autobuild-2026-12-20-12-53, `ffmpeg-n9.1-55-g7b14643730-win64-lgpl-9.1.zip` | `73d47bd4e22331c0512db0c772e449aec9c623d70dbc94fe8fc4981cabe5204c` |

Kedua DLL tidak masuk Git (104 MB). Taruh di `src-tauri/lib/` sebelum build. Tanpa DLL itu, build gagal.

`ffprobe.exe` (138 MB) juga tidak masuk Git. Taruh sebagai `src-tauri/binaries/ffprobe-x86_64-pc-windows-msvc.exe`. Tanpa file itu, build dan tes gagal.

## Hasil

| Butir | Hasil | Bukti |
|---|---|---|
| Video tampil, UI di atasnya | LULUS | Screenshot; hardware decode `d3d11va` |
| Klik sampai ke UI | LULUS | Jendela di bawah kursor = webview, bukan mpv |
| Resize, minimize, fullscreen | LULUS | Video terus jalan |
| Pindah monitor | BELUM DIUJI | Laptop hanya punya satu layar |
| 20 seek cepat | LULUS | Klip dan film asli 2 jam 28 menit |
| Subtitle SRT, ASS, VTT luar; SRT, ASS dalam | LULUS | Teks tiap subtitle terbaca |
| Ganti audio, kecepatan 0.5x dan 2x | LULUS | Laju terukur 0,50 dan 1,98-2,00 |
| Tutup dan buka lagi | LULUS | 30 kali + 10 kali tanpa crash |
| File rusak | LULUS | Event `end-file` dengan `reason: "error"`, player tetap jalan |
| Tutup jendela saat memutar | LULUS | 7 dari 7 keluar dengan kode 0 |
| Suara terdengar | BELUM DIUJI | Uji berjalan dengan volume 0 |
| Installer NSIS (32 MB) | LULUS | Dipasang, semua uji lulus dari folder pasang, lalu dicopot bersih |

## Wajib untuk Task 13

1. **Jangan `getProperty(..., "node")`.** Wrapper 0.1.1 salah tipe pointer. Aplikasi pasti crash (`0xc0000005`). Pakai `JSON.parse(await getProperty("track-list", "string"))`. Memantau (`observedProperties`) dengan `node` aman.
2. **Ganti track lewat `command("set", ["sid", "2"])`.** `setProperty` mengirim angka bulat sebagai desimal, lalu `aid` dan `sid` menolaknya.
3. **`init` dan `destroy` harus antre.** `init` dilewati diam-diam bila instance lama belum tertutup. React StrictMode memicu ini.
4. **Latar solid ada di layout, bukan di `body`.** Halaman player harus transparan.

## Risiko yang tersisa

- Kode plugin 0.3.2 membebaskan data event saat `destroy`, padahal tugas async mungkin masih membacanya. Dari kode terlihat berbahaya, tapi tidak pernah muncul dalam 12 run uji. Bila ada crash saat player ditutup, periksa ini dulu.
- Pembaruan terakhir plugin: November 2025. Bila berhenti dirawat, kode plugin cukup kecil untuk disalin ke proyek ini.
