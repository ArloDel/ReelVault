# ReelVault – Rancangan Series dan Anime

Sumber: PRD 3.2 "TV Shows dan episode management", dan `2026-12-21-reelvault-design.md`. Aturan di dokumen lama tetap berlaku, kecuali yang disebut berubah di sini.

## Tujuan

Folder batch series atau anime masuk library sebagai **satu judul**, bukan puluhan kartu. Buka judulnya, pilih episode, lanjut otomatis ke episode berikutnya. Tetap jalan tanpa internet.

**Gagal bila:**
- Film biasa berubah jadi episode, atau riwayat tontonan film yang sudah ada hilang.
- File video diubah, dipindah, atau dihapus.
- Episode hilang dari tampilan karena nomornya tidak terbaca.

**Bukan bagian versi ini:** gambar tiap episode, poster tiap musim, daftar episode yang belum punya, urutan alternatif TMDB (episode groups), lewati intro, cari judul episode, unduh otomatis.

## Keadaan sekarang

- `Judul - 01.mkv` dan `Judul.S01E01.mkv` tanpa tahun: satu kartu film per file.
- `Judul.2019.S01E01.mkv`: semua episode menyatu jadi satu film, karena judul dan tahunnya sama.
- TMDB hanya ditanya soal film. Tombol berikutnya mengikuti urutan kartu.

## Pilihan cara menyimpan

| Cara | Untung | Rugi |
|---|---|---|
| **A. Series = baris di tabel `movie` dengan `kind = 'series'` (saran)** | Favorit, watchlist, sembunyikan, edit, poster, pencarian, genre, dan ekspor langsung ikut jalan | Nama tabel `movie` jadi kurang pas. Tiap query yang khusus film harus menyaring `kind` |
| B. Tabel `series`, `season`, `episode` terpisah | Nama paling rapi | Hampir semua fitur di atas dibuat dua kali |
| C. Tiap episode tetap film, hanya dikelompokkan di tampilan | Database hampir tidak berubah | Poster dan TMDB tetap salah, hitungan film kacau |

A dipilih karena file dan riwayat tontonan sudah menempel ke `media_file`, bukan ke film. Jadi satu judul dengan banyak file sudah didukung.

## Data

Migrasi `0003`, hanya menambah:

| Tabel | Tambahan |
|---|---|
| `movie` | `kind`: `movie` (bawaan) atau `series` |
| `media_file` | `season`, `episode`, `episode_end` (file berisi dua episode), `placement_locked` |
| `episode` (baru) | `movie_id`, `season`, `number`, `title`, `synopsis`. Kunci: tiga kolom pertama. Isinya dari TMDB, boleh kosong |

- `season = 0` berarti spesial. `episode` kosong pada series berarti nomor tidak terbaca. File itu tampil di bagian **Lainnya**.
- Nomor TMDB film dan series bisa sama untuk judul berbeda. Penggabungan judul kembar harus membandingkan `tmdb_id` **dan** `kind`.
- Backup sekarang dibuat **setelah** migrasi. Ubah: bila ada migrasi yang belum jalan, buat backup dulu.
- Setelah migrasi, ReelVault versi lama tidak bisa membuka database ini.

## Aturan mengenali episode

1. **Tanda kuat**, selalu dianggap episode: `S01E02`, `1x02`, dan gaya anime `[Grup] Judul - 05`.
2. **Tanda lemah**, hanya dianggap episode bila minimal 3 file di folder yang sama punya judul sama dan nomor berbeda: `Judul Episode 05`, `Judul Ep 05`, `Judul E05`, `Judul - 05`, `Judul 05`, `Judul [05]`, dan `05` saja. Bentuk `05 Nama` hanya berlaku di dalam folder musim, supaya folder peringkat film (`01 Heat`, `02 Dune`) tetap film.
3. Bila nama file memuat tahun, tanda lemah hanya berlaku bila tahunnya juga sama di semua file itu. Jadi `Star Wars Episode 4 (1977)` dan `Judul 3 (2010)` tetap film.
4. Angka resolusi, codec, dan versi (`1080p`, `x265`, `10bit`, `v2`) dibuang dulu sebelum nomor dicari.
5. **Judul** diambil dari nama file. Bila kosong, dari folder, tanpa tanda grup, kata `Batch`, dan rentang seperti `01-24`. Folder seperti `Season 2`, `S2`, atau `Musim 2` memberi nomor musim, dan judulnya dari folder di atasnya. Tidak ada judul sama sekali: tetap film.
6. **Musim** dicari di nama file, lalu folder, lalu ujung judul (`Judul S2`, `Judul 2nd Season`). Tidak ada: musim 1.
7. `OVA`, `Special`, dan `SP` masuk musim 0. Lagu pembuka dan penutup (`NCOP`, `NCED`) masuk Lainnya.
8. **Satu series** = judul (dinormalkan) sama. Tahun ikut dibandingkan hanya bila kedua sisi punya tahun.

Tiap scan juga memeriksa film yang sudah ada di library. Film pindah jadi episode bila namanya sekarang terbaca sebagai episode **dan** film itu belum cocok di TMDB, belum diedit, dan penempatannya tidak dikunci. Ini dipakai untuk library lama, dan untuk anime mingguan yang baru dikenali setelah file ketiga datang. Riwayat, favorit, dan watchlist ikut pindah. Arah sebaliknya tidak pernah otomatis.

File yang ganti nama dibaca ulang nomornya, kecuali penempatannya dikunci.

## TMDB

- Cari di `/search/tv`, detail dari `/tv/{id}`, episode dari `/tv/{id}/season/{n}`. API key sama. Hanya musim yang punya file yang diambil.
- **Cocok otomatis** bila tepat satu hasil punya judul sama. Bila tahunnya diketahui, tahun juga harus sama. Ini lebih longgar dari film, karena nama file series jarang memuat tahun.
- Nama anime sering memakai ejaan Jepang. Bila tidak ada judul yang sama, periksa judul alternatif tiga hasil teratas (`/tv/{id}/alternative_titles`). Tepat satu cocok: ambil. Selain itu masuk **Perlu dicek**.
- Judul episode bahasa Indonesia sering kosong di TMDB. Pakai bahasa Inggris bila begitu.
- Episode baru untuk series yang sudah cocok membuat series itu dicari sekali lagi.
- Gagal di tengah jalan: tidak ada yang disimpan, series tetap antre.

**Nomor lanjut.** File `Judul - 25` padahal musim 1 hanya 24 episode: bila nama file dan folder tidak menyebut musim, hitung terus ke musim berikutnya, jadi M2 E1. Bila musim disebut tapi tidak ada di TMDB, nomor dibiarkan dan episode tampil tanpa judul. Tidak ditebak.

## Memutar

- **Putar di series** memilih: file yang terakhir ditonton bila belum selesai, lalu episode setelah yang terakhir selesai, lalu episode pertama. Spesial dan Lainnya tidak pernah dipilih otomatis.
- Satu episode dengan beberapa file: pilih seperti film (yang terakhir ditonton, lalu paling tajam). Episode dihitung selesai bila salah satu filenya selesai.
- **Berikutnya dan sebelumnya** mengikuti urutan episode, juga melewati batas musim.
- **Lanjut otomatis:** di akhir episode muncul hitung mundur 8 detik dengan tombol Putar dan Batal. Bisa dimatikan di Pengaturan. Pemeriksaan drive tercabut jalan lebih dulu, supaya HDD yang lepas tidak terbaca sebagai episode selesai.
- Audio, subtitle, dan kecepatan yang dipilih saat menonton ikut ke episode berikutnya. Cara MPV menangani ini harus diuji di aplikasi asli.
- **Lanjutkan menonton** menampilkan satu kartu per series dengan label seperti `M1 E5`. Series yang episodenya baru selesai tetap ada selama masih ada episode berikutnya.

## Tampilan

- Menu baru **Series** di bawah Film. Halaman Film hanya berisi film.
- Beranda, watchlist, favorit, baru ditonton, dan genre berisi keduanya. Genre membuka halaman daftar sendiri, bukan halaman Film.
- Kartu series: poster, judul, dan `12 dari 24 ditonton`. Film pilihan besar di Beranda tetap film saja.

```text
< Kembali
[poster]  Judul Series                     2019   8.4
          Drama, Fantasi
          [> Lanjutkan M1 E5]  [Watchlist] [Favorit] [Edit]
          Sinopsis...

Musim 1 | Musim 2 | Spesial | Lainnya           5 dari 24 ditonton
---------------------------------------------------------------
 4   Judul episode                          23:40   Ditonton   ...
 5   Judul episode                          23:41   ====----   ...
 6   Judul episode                          23:40              ...
```

Menu `...` di tiap episode: tandai ditonton atau belum, ubah nomor, detail file, jadikan film.

## Membetulkan manual

Pengenalan nama file tidak akan selalu benar. Jadi ini wajib ada, bukan tambahan:

- **Ubah nomor:** pilih cakupan (episode ini, ini dan sesudahnya, atau satu musim), lalu isi "mulai dari musim X episode Y". Urutan sisanya mengikuti.
- **Pindah ke series:** dari kartu film atau dari episode, pilih series yang ada atau buat baru.
- **Jadikan film:** mengeluarkan file dari series.
- **Tandai ditonton:** satu episode, satu musim, atau sampai episode ini.

Tiga yang pertama mengunci penempatan file. Scan dan TMDB tidak mengubahnya lagi.

## Ekspor dan impor

- Format naik ke versi 2: menambah `kind` pada judul, dan musim, episode, serta kunci penempatan pada file. Impor tetap menerima versi 1.
- Bila file series dikenali dari judul saja, riwayat ditempel ke episode dengan nomor sama. Aturan film (tempel ke file terbaik) akan menumpuk semua riwayat di satu file.

## Pengujian

- Pembaca nama file: tabel contoh untuk tiap aturan di atas, termasuk film berangka (`Ocean's 8`, `Star Wars Episode 4 (1977)`, `01 Heat`) yang harus tetap film.
- Semua tes film yang sekarang harus tetap lulus tanpa diubah artinya.
- Tes besar: 10.000 film ditambah 200 series berisi 50 episode, tiap daftar tetap di bawah 100 ms.
- Aplikasi asli diuji dengan identitas `com.reelvault.test` dan file contoh, bukan library asli.

## Keputusan yang kuambil

- Satu menu Series untuk series dan anime. Tidak ada menu anime sendiri.
- Tidak ada gambar episode dulu. Tampilan cukup dengan nomor, judul, dan progres, dan unduhan tetap kecil.
- Kolom sutradara pada series diisi pembuat series dari TMDB, dengan label Kreator.

## Risiko terbuka

- **Contoh nama file asli belum ada.** Dari 276 video di drive yang tersambung, tidak ada folder yang tampak seperti batch. Aturan di atas disusun dari pola umum dan perlu dicoba dengan file asli.
- Pembagian musim anime di TMDB sering beda dengan nama file. Hitung lanjut hanya menolong sebagian. Sisanya lewat Ubah nomor.
- Tanda lemah bisa salah pada koleksi film bernomor tanpa tahun (`Judul 1`, `Judul 2`, `Judul 3` di satu folder). Obatnya: Jadikan film.
