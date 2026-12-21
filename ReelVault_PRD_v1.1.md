# PRODUCT REQUIREMENTS DOCUMENT (PRD)
# ReelVault – Offline Movie Library Desktop Application

**Version:** 1.1  
**Status:** Initial Product Requirements & Technical Decisions  
**Platform:** Desktop  
**Category:** Personal Media Library & Local Video Player

---

# 1. Product Overview

## 1.1 Product Description

ReelVault adalah aplikasi desktop untuk mengelola, mengorganisasi, dan memutar koleksi film atau video yang tersimpan secara lokal di laptop, komputer, maupun external hard disk.

Aplikasi mengadopsi pengalaman pengguna dari platform streaming seperti Netflix, Disney+, dan Plex. Pengguna dapat melihat koleksi film dalam bentuk poster, mencari film, menjelajahi kategori, melihat detail film, dan melanjutkan tontonan terakhir.

Berbeda dengan layanan streaming pada umumnya, ReelVault tidak menyediakan konten film melalui server streaming. Semua media berasal dari file lokal milik pengguna.

## 1.2 Problem Statement

Pengguna yang memiliki koleksi film dalam jumlah besar biasanya menyimpan file di berbagai folder atau hard disk.

Hal ini menimbulkan beberapa masalah:

- Sulit menemukan film tertentu karena koleksi tersebar di banyak folder.
- Tampilan koleksi hanya berupa nama file, bukan poster atau informasi film.
- Tidak tersedia informasi seperti sinopsis, genre, tahun rilis, dan rating.
- Pengguna harus mengingat posisi terakhir ketika menonton film.
- Pengelolaan subtitle dan koleksi film belum terorganisasi.
- Pengalaman menonton melalui File Explorer terasa kurang nyaman dibandingkan platform streaming.

## 1.3 Product Vision

Membangun aplikasi desktop yang mengubah kumpulan file film lokal menjadi sebuah media library yang rapi, menarik, mudah diakses, dan memberikan pengalaman seperti menggunakan platform streaming profesional.

## 1.4 Product Goals

1. Menyediakan satu tempat untuk mengelola seluruh koleksi film lokal.
2. Memberikan tampilan visual berupa poster dan informasi film.
3. Memudahkan pengguna menemukan film melalui pencarian dan filter.
4. Menyediakan video player terintegrasi.
5. Menyimpan riwayat dan progres tontonan secara otomatis.
6. Tetap dapat digunakan tanpa koneksi internet.
7. Mendukung penyimpanan film di laptop maupun external hard disk.

---

# 2. Target User

## 2.1 Primary User

Pengguna komputer yang memiliki koleksi film digital dalam jumlah banyak dan ingin mengelolanya melalui satu aplikasi.

## 2.2 User Persona

**Persona: Movie Collector**

Karakteristik:

- Memiliki ratusan file film.
- Menyimpan film dalam laptop dan external hard disk.
- Menyukai tampilan media library yang terorganisasi.
- Sering menonton ulang film.
- Menginginkan informasi film dan poster secara otomatis.

Kebutuhan utama:

- Melihat seluruh koleksi film dalam satu tampilan.
- Menemukan film dengan cepat.
- Melanjutkan film dari posisi terakhir.
- Mengelola film berdasarkan genre, tahun, atau koleksi.

---

# 3. Product Scope

## 3.1 MVP Features

| No. | Feature | Priority |
|---|---|---|
| 1 | Dashboard / Home | Must Have |
| 2 | Add Library Folder | Must Have |
| 3 | Automatic Media Scanner | Must Have |
| 4 | Movie Poster & Metadata | Must Have |
| 5 | Movie Detail Page | Must Have |
| 6 | Integrated Video Player | Must Have |
| 7 | Watch Progress Tracking | Must Have |
| 8 | Search & Filter | Must Have |
| 9 | Genre Categories | Must Have |
| 10 | Subtitle Support | Must Have |
| 11 | Favorites / Watchlist | Should Have |
| 12 | Manual Metadata Editing | Should Have |

## 3.2 Future Features

Fitur yang dapat dikembangkan setelah MVP:

- TV Shows dan episode management.
- Multiple user profiles.
- Advanced collection management.
- Duplicate movie detection.
- Automatic subtitle download.
- Hardware acceleration settings.
- Trailer integration.
- Custom themes.
- Network storage support (NAS).
- Advanced media statistics.
- Multiple audio track selection.
- Movie recommendations berdasarkan genre dan watch history.

## 3.3 Out of Scope

Untuk versi MVP, aplikasi tidak akan menyediakan:

- Film yang berasal dari server streaming.
- Fitur download film dari internet.
- Social features atau berbagi koleksi dengan pengguna lain.
- Cloud synchronization.
- Video transcoding.
- Sistem langganan berbayar.
- Online multiplayer atau watch party.

---

# 4. Functional Requirements

## 4.1 Dashboard / Home

Dashboard merupakan halaman utama yang menampilkan koleksi film dan aktivitas pengguna.

**Components:**

1. Sidebar Navigation.
2. Featured Movie / Hero Banner.
3. Continue Watching.
4. Recently Added.
5. Recently Watched.
6. My Watchlist.
7. Genre Collections.

**Acceptance Criteria:**

- Pengguna dapat melihat koleksi film setelah library selesai dipindai.
- Bagian Continue Watching hanya menampilkan film yang pernah ditonton dan belum selesai.
- Pengguna dapat membuka halaman detail dari setiap film.
- Pengguna dapat langsung memutar film dari Continue Watching.
- Dashboard menampilkan empty state apabila belum ada folder library yang ditambahkan.

## 4.2 Library Folder Management

Pengguna dapat menambahkan satu atau beberapa folder yang berisi koleksi film.

**Functional Requirements:**

- Menambahkan folder dari laptop.
- Menambahkan folder dari external hard disk.
- Menghapus folder dari daftar library tanpa menghapus file aslinya.
- Menjalankan pemindaian ulang secara manual.
- Memindai subfolder secara otomatis.
- Menampilkan status proses scanning.
- Mengidentifikasi file yang tidak lagi tersedia.

**Example Folder Structure:**

```text
Movies/
├── Action/
│   ├── John Wick (2014).mkv
│   └── Mad Max Fury Road (2015).mp4
├── Adventure/
│   ├── Interstellar (2014).mkv
│   └── Dune (2021).mkv
└── Comedy/
    └── The Grand Budapest Hotel (2014).mp4
```

**Acceptance Criteria:**

- Pengguna dapat menambahkan beberapa folder secara bertahap.
- Scanner mampu membaca file video dalam subfolder.
- File yang sama tidak ditampilkan sebagai dua film hanya karena proses scanning dijalankan berulang.
- File asli tidak dipindahkan, diubah, atau dihapus oleh proses scanning.
- Ketika external hard disk dilepas, informasi film tetap tersimpan di database.
- Film yang sumber filenya sedang tidak tersedia diberi status unavailable.

## 4.3 Automatic Media Scanner

Sistem melakukan scanning terhadap folder yang telah didaftarkan pengguna.

**Scanning Process:**

1. Pengguna memilih folder.
2. Sistem membaca seluruh file dan subfolder.
3. Sistem memfilter file berdasarkan ekstensi video yang didukung.
4. Sistem membaca informasi file.
5. Sistem mencoba mengidentifikasi judul dan tahun film dari nama file.
6. Sistem mengambil metadata tambahan jika tersedia.
7. Sistem menyimpan hasil identifikasi ke database lokal.
8. Film ditampilkan di dashboard.

**Supported Video Extensions Target:**

- MP4
- MKV
- AVI
- MOV
- WMV
- WebM
- M4V

Dukungan pemutaran bergantung pada codec dan kemampuan media playback engine yang digunakan. Daftar format yang benar-benar didukung harus divalidasi dalam pengujian MVP.

**Media Information:**

- File name.
- File path.
- File size.
- Container format.
- Duration.
- Resolution.
- Video codec jika tersedia.
- Audio codec jika tersedia.
- Last modified date.

## 4.4 Movie Metadata Management

Sistem menyediakan informasi tambahan untuk setiap film.

**Metadata:**

| Field | Description |
|---|---|
| Title | Judul film |
| Original Title | Judul asli |
| Release Year | Tahun rilis |
| Genre | Kategori film |
| Synopsis | Ringkasan cerita |
| Rating | Rating film dari sumber metadata |
| Runtime | Durasi film |
| Director | Sutradara |
| Cast | Daftar pemeran |
| Poster | Poster film |
| Backdrop | Gambar background film |
| File Location | Lokasi file lokal |

**Metadata Retrieval Strategy: Hybrid**

1. Membaca informasi dari nama file dan struktur folder.
2. Mencoba mencocokkan film dengan layanan metadata eksternal jika internet tersedia dan fitur tersebut diaktifkan.
3. Menyediakan opsi konfirmasi hasil pencocokan.
4. Menyediakan pengisian metadata secara manual jika pencocokan gagal.

Metadata dan artwork yang sudah berhasil disimpan harus tetap dapat ditampilkan ketika aplikasi digunakan secara offline.

## 4.5 Movie Detail Page

Halaman detail menampilkan informasi lengkap sebuah film.

**UI Components:**

- Large Backdrop.
- Movie Poster.
- Movie Title.
- Release Year.
- Genre.
- Runtime.
- Rating.
- Synopsis.
- Director.
- Cast.
- Play Button.
- Resume Button.
- Add to Watchlist.
- File Information.

**Acceptance Criteria:**

- Pengguna dapat membuka detail film melalui poster.
- Tombol Play memulai film dari awal.
- Tombol Resume melanjutkan dari progres terakhir jika tersedia.
- Pengguna dapat memasukkan film ke watchlist.
- Informasi film tetap tersedia meskipun sedang offline.

## 4.6 Integrated Video Player

Aplikasi memiliki video player terintegrasi untuk memutar file lokal.

**Player Controls:**

- Play / Pause.
- Seek Forward.
- Seek Backward.
- Timeline.
- Volume Control.
- Fullscreen.
- Playback Speed.
- Subtitle Selection.
- Audio Track Selection jika didukung.
- Aspect Ratio.
- Next / Previous Movie.
- Resume Playback.

**Subtitle Support Target:**

- SRT.
- ASS / SSA.
- VTT.

Subtitle dapat dibaca dari file eksternal yang memiliki hubungan dengan film atau dari track subtitle internal, bergantung pada playback engine.

Example:

```text
Interstellar (2014).mkv
Interstellar (2014).srt
Interstellar (2014).en.srt
Interstellar (2014).id.srt
```

**Watch Progress Tracking:**

- Menyimpan posisi terakhir pengguna.
- Menyimpan progres secara berkala.
- Menyimpan progres ketika player ditutup.
- Menandai film selesai ketika progres mencapai ambang yang ditentukan, misalnya 90%.
- Pengguna dapat memutar ulang film dari awal.

**Acceptance Criteria:**

- Video dapat dimainkan langsung dari lokasi file.
- Progres tersimpan meskipun aplikasi ditutup.
- Aplikasi dapat melanjutkan tontonan dari posisi terakhir.
- Player menampilkan pesan error yang jelas ketika file hilang atau tidak dapat diputar.
- Proses pemutaran tidak mengubah file sumber.

## 4.7 Search & Filter

Pengguna dapat mencari film melalui search bar.

**Search By:**

- Judul film.
- Tahun rilis.
- Genre.
- Sutradara.
- Pemeran.

**Filter By:**

- Genre.
- Tahun rilis.
- Rating.
- Durasi.
- Resolution.
- Recently Added.
- Recently Watched.
- Favorites.

**Sorting:**

- A-Z.
- Z-A.
- Newest Added.
- Oldest Added.
- Release Year.
- Highest Rating.
- Recently Watched.

## 4.8 Watchlist & Favorites

Pengguna dapat menyimpan film yang ingin ditonton atau film favorit.

**Functional Requirements:**

- Add to Watchlist.
- Remove from Watchlist.
- Mark as Favorite.
- Menampilkan daftar Watchlist.
- Menampilkan daftar Favorites.

## 4.9 Settings

Pengguna dapat mengatur preferensi aplikasi.

**General**

- Startup behavior.
- Theme selection.
- Language.
- Default landing page.

**Library**

- Registered folders.
- Automatic scanning.
- Scan on application startup.
- Excluded folders.
- Manual rescan.

**Playback**

- Default playback speed.
- Subtitle preference.
- Default audio language.
- Resume playback behavior.
- Hardware acceleration jika tersedia.

**Metadata**

- Metadata lookup enable/disable.
- Metadata provider configuration.
- Manual refresh metadata.

**Storage**

- Database location.
- Artwork cache location.
- Clear cache.
- Export/import library metadata.

---

# 5. User Journey

## 5.1 First-Time User Flow

```text
Open Application
       |
       v
Welcome Screen
       |
       v
Add Movie Folder
       |
       v
Select Folder
       |
       v
Start Scanning
       |
       v
Read Video Files
       |
       v
Identify Movie Metadata
       |
       v
Generate Movie Library
       |
       v
Display Dashboard
```

## 5.2 Movie Playback Flow

```text
Dashboard
    |
    v
Select Movie
    |
    v
Movie Detail Page
    |
    v
Click Play / Resume
    |
    v
Validate File Availability
    |
    v
Open Video Player
    |
    v
Play Movie
    |
    v
Save Playback Progress
```

## 5.3 Library Rescan Flow

```text
User Starts Rescan
        |
        v
Read Registered Folders
        |
        v
Scan New and Existing Files
        |
        v
Compare With Local Database
        |
        v
Update Library Records
        |
        v
Preserve Existing Metadata
        |
        v
Show Scan Summary
```

---

# 6. User Interface & User Experience

## 6.1 Design Direction

Aplikasi menggunakan gaya visual modern seperti platform streaming premium.

**Design Principles:**

- Dark theme sebagai tampilan utama.
- Layout berbasis poster dan horizontal movie carousel.
- Mengutamakan visual artwork film.
- Navigasi sederhana dan minimalis.
- Transisi dan hover animation yang halus.
- Tetap nyaman digunakan pada berbagai ukuran jendela desktop.

Desain boleh mengambil inspirasi dari Netflix, Plex, dan Disney+, tetapi menggunakan identitas visual, komponen, dan branding ReelVault sendiri.

## 6.2 Main Navigation

```text
REELVAULT

Home
Movies
Genres
Collections

My Library
Watchlist
Favorites
Recently Watched

Settings
```

## 6.3 Main Dashboard Layout

**Hero Section**

Menampilkan satu film pilihan dengan backdrop berukuran besar.

Informasi:

- Movie title.
- Synopsis singkat.
- Year.
- Genre.
- Play button.
- More Info button.

**Continue Watching**

Carousel yang menampilkan:

- Poster film.
- Progress bar.
- Judul film.
- Tombol Resume.

**Recently Added**

Film yang baru dimasukkan ke library.

**Popular Genres**

Kategori seperti:

- Action.
- Adventure.
- Animation.
- Comedy.
- Drama.
- Horror.
- Sci-Fi.
- Thriller.

## 6.4 Movie Card

Setiap movie card menampilkan:

- Poster.
- Judul film.
- Tahun rilis.
- Rating jika tersedia.

Interaksi:

- Hover: menampilkan informasi singkat dan tombol Play.
- Click: membuka detail film.
- Context menu: edit metadata, favorite, rescan, atau remove from library.

## 6.5 Required Screens

1. Welcome / Onboarding Screen.
2. Dashboard.
3. Movie Library.
4. Genre Page.
5. Movie Detail Page.
6. Video Player.
7. Watchlist Page.
8. Favorites Page.
9. Recently Watched Page.
10. Library Management.
11. Settings Page.
12. Empty State dan Error State.

---

# 7. Data Requirements

Seluruh informasi library disimpan pada database lokal.

## 7.1 Main Entities

**Movie**

| Field | Type | Description |
|---|---|---|
| id | UUID | Primary identifier |
| title | String | Movie title |
| original_title | String | Original title |
| release_year | Integer | Release year |
| synopsis | Text | Movie overview |
| runtime | Integer | Duration in minutes |
| rating | Decimal | External or user rating |
| poster_path | String | Local poster cache path |
| backdrop_path | String | Local backdrop cache path |
| created_at | Datetime | Created timestamp |
| updated_at | Datetime | Updated timestamp |

**Media File**

| Field | Type | Description |
|---|---|---|
| id | UUID | Primary identifier |
| movie_id | UUID | Related movie |
| library_folder_id | UUID | Source library |
| file_path | String | Absolute path |
| file_name | String | Original filename |
| file_size | Integer | File size |
| container | String | Container format |
| duration | Integer | Duration in seconds |
| resolution | String | Video resolution |
| availability | Boolean | File availability |

**Library Folder**

| Field | Type | Description |
|---|---|---|
| id | UUID | Primary identifier |
| name | String | Folder name |
| folder_path | String | Absolute folder path |
| last_scanned_at | Datetime | Last scan |
| is_enabled | Boolean | Scanning status |

**Watch Progress**

| Field | Type | Description |
|---|---|---|
| id | UUID | Primary identifier |
| movie_id | UUID | Related movie |
| position | Integer | Last position in seconds |
| duration | Integer | Total duration |
| completed | Boolean | Completion status |
| last_watched_at | Datetime | Last playback time |

**Genre**

| Field | Type | Description |
|---|---|---|
| id | UUID | Primary identifier |
| name | String | Genre name |

**Movie Genre**

| Field | Type | Description |
|---|---|---|
| movie_id | UUID | Movie reference |
| genre_id | UUID | Genre reference |

**Collection**

| Field | Type | Description |
|---|---|---|
| id | UUID | Primary identifier |
| name | String | Collection name |
| description | Text | Collection description |
| created_at | Datetime | Created timestamp |

**Movie Collection**

| Field | Type | Description |
|---|---|---|
| movie_id | UUID | Movie reference |
| collection_id | UUID | Collection reference |

---

# 8. Non-Functional Requirements

## 8.1 Performance

- Dashboard harus dapat ditampilkan tanpa memuat semua artwork beresolusi penuh sekaligus.
- Artwork harus menggunakan thumbnail/cache.
- Proses scanning berjalan tanpa membuat UI freeze.
- Database harus mendukung koleksi minimal 10.000 media records sebagai target pengujian.
- Search harus memberikan respons yang cepat pada koleksi normal pengguna.
- Video playback tidak boleh terganggu oleh proses scanning yang berjalan di background.

## 8.2 Offline Capability

Fitur inti harus dapat berjalan tanpa internet.

Fitur offline:

- Membuka aplikasi.
- Melihat koleksi film yang telah diindeks.
- Membuka detail film.
- Memutar film.
- Melanjutkan tontonan.
- Mengelola watchlist.
- Mengedit metadata manual.
- Melakukan scanning folder lokal yang tersedia.

Internet hanya dibutuhkan untuk fitur opsional seperti pengambilan metadata dan artwork eksternal.

## 8.3 Privacy & Security

- Seluruh data library disimpan secara lokal.
- File film tidak pernah diunggah ke server ReelVault.
- Tidak ada pengiriman file media ke layanan metadata.
- Pencarian metadata eksternal hanya mengirim informasi yang diperlukan, seperti judul dan tahun.
- Pengguna dapat menonaktifkan akses metadata eksternal.
- Database dan artwork cache tidak dapat diakses melalui jaringan tanpa izin pengguna.

## 8.4 Reliability

- Scanning harus dapat dilanjutkan atau diulang setelah aplikasi mengalami gangguan.
- Database harus menggunakan mekanisme transaksi untuk menjaga konsistensi.
- File yang hilang tidak boleh menyebabkan metadata dan riwayat tontonan terhapus otomatis.
- Aplikasi harus menangani kondisi external hard disk terputus.
- Kegagalan pembacaan suatu file tidak boleh menghentikan scanning seluruh library.

---

# 9. Technical Decisions & Application Architecture

Bagian ini menetapkan pilihan teknologi awal yang digunakan sebagai baseline pengembangan MVP ReelVault.

Pilihan teknologi berikut dianggap sebagai keputusan awal proyek. Perubahan hanya dilakukan apabila ditemukan kendala teknis yang signifikan selama implementation spike atau pengujian.

## 9.1 Finalized MVP Technology Stack

| Layer | Technology | Responsibility |
|---|---|---|
| Desktop Framework | Tauri 2 | Desktop runtime dan native integration |
| Frontend Framework | React | UI rendering dan component architecture |
| Programming Language | TypeScript | Frontend development dan type safety |
| Styling | Tailwind CSS | Utility-first styling |
| UI Components | shadcn/ui | Reusable UI components |
| Backend | Rust | Business logic dan system integration |
| Database | SQLite | Local relational database |
| Database Access | SQLx | Database query dan migration |
| Video Playback | MPV / libmpv | Video playback engine |
| Media Inspection | FFprobe | Membaca informasi teknis video |
| Media Storage | Local Filesystem | Sumber video dan external subtitles |
| Artwork Storage | Local Filesystem Cache | Poster dan backdrop |
| Architecture | Offline-first | Operasi utama tanpa koneksi internet |

### 9.1.1 Tauri 2 – Desktop Framework

Tauri 2 menjadi framework utama untuk membangun aplikasi desktop.

Tanggung jawab:

- Menjalankan React frontend dalam desktop application.
- Menyediakan akses ke native desktop APIs.
- Menghubungkan frontend dengan backend Rust.
- Menyediakan window management.
- Menyediakan application packaging.
- Mengatur akses filesystem melalui backend dan permission capabilities.

Alasan pemilihan:

- Relatif ringan dibandingkan pendekatan desktop berbasis Chromium penuh.
- Mendukung pengembangan aplikasi desktop lintas platform.
- Memiliki integrasi native dengan Rust.
- Cocok untuk aplikasi yang membutuhkan akses ke local filesystem.

### 9.1.2 React + TypeScript – Frontend

React digunakan untuk membangun seluruh UI aplikasi.

TypeScript digunakan sebagai bahasa utama frontend untuk memastikan konsistensi struktur data dan mempermudah pengembangan skala besar.

Tanggung jawab:

- Dashboard.
- Movie Library.
- Movie Cards.
- Movie Detail Page.
- Video Player UI.
- Search dan Filter.
- Watchlist.
- Settings.
- State management.
- User interaction.

### 9.1.3 Tailwind CSS + shadcn/ui – UI System

Tailwind CSS digunakan sebagai styling framework.

shadcn/ui digunakan untuk menyediakan reusable UI components.

Tanggung jawab:

- Layout system.
- Responsive interface.
- Sidebar navigation.
- Dialog dan modal.
- Dropdown.
- Tooltip.
- Input dan form.
- Button.
- Toast notification.
- Loading dan empty state.

Komponen visual khusus seperti Movie Card, Movie Carousel, Hero Banner, dan Video Player Controls dikembangkan sesuai design system ReelVault.

### 9.1.4 Rust – Backend

Rust menjadi backend utama yang berjalan melalui Tauri.

Tanggung jawab:

- File system access.
- Library folder management.
- Media scanner.
- Video file validation.
- Metadata extraction.
- Database operations.
- Playback integration.
- Watch progress management.
- Artwork cache management.

Rust menangani proses yang membutuhkan akses sistem dan operasi background agar tidak membebani frontend.

### 9.1.5 SQLite + SQLx – Database

SQLite dipilih sebagai database lokal utama.

SQLx digunakan sebagai database access layer.

Database menyimpan:

- Movie metadata.
- Media file information.
- Library folder.
- Genre.
- Collections.
- Watch progress.
- Favorites.
- Watchlist.
- Application settings.

Seluruh database berada di local application data directory.

Sistem database menggunakan migration untuk mengelola perubahan struktur tabel.

### 9.1.6 MPV / libmpv – Video Playback Engine

MPV menjadi media playback engine utama.

Aplikasi akan mengintegrasikan MPV melalui libmpv atau mekanisme embedding yang kompatibel dengan Tauri.

Tanggung jawab:

- Membaca dan memutar file video.
- Playback control.
- Subtitle rendering.
- Audio track selection.
- Playback speed.
- Video seeking.
- Fullscreen.
- Hardware acceleration jika tersedia.
- Playback event monitoring.

MPV dipilih sebagai fondasi playback agar aplikasi tidak bergantung sepenuhnya pada dukungan codec bawaan browser.

Implementasi integrasi harus diuji pada platform desktop target, termasuk komunikasi playback events dengan React frontend.

### 9.1.7 FFprobe – Media Inspection

FFprobe digunakan untuk membaca metadata teknis dari file video.

Informasi yang diambil:

- Container format.
- Duration.
- Video codec.
- Audio codec.
- Resolution.
- Frame rate.
- Audio streams.
- Subtitle streams.

FFprobe hanya digunakan untuk inspeksi file dan tidak bertanggung jawab terhadap proses playback.

### 9.1.8 Local Filesystem – Storage

Local filesystem digunakan untuk menyimpan dan mengakses seluruh media.

Sumber media dapat berupa:

- Internal SSD.
- Internal HDD.
- External HDD.
- External SSD.
- Folder lokal lainnya yang dapat diakses oleh sistem operasi.

File film tidak disalin ke application storage ketika didaftarkan ke library.

Aplikasi hanya menyimpan referensi lokasi file serta informasi metadata.

Artwork yang diperoleh dari metadata provider disimpan dalam local cache agar tetap dapat digunakan secara offline.

## 9.2 Application Architecture

ReelVault menggunakan pendekatan desktop client dengan local database dan media playback engine.

```text
+------------------------------------------------+
|                 REELVAULT UI                   |
|                                                |
| Dashboard | Library | Movie Detail | Player    |
| Watchlist | Favorites | Settings               |
|                                                |
| React + TypeScript + Tailwind CSS              |
+------------------------+-----------------------+
                         |
                         v
+------------------------------------------------+
|               TAURI 2 BRIDGE                   |
|                                                |
|        Commands / Events / IPC                 |
+------------------------+-----------------------+
                         |
                         v
+------------------------------------------------+
|               RUST BACKEND                     |
|                                                |
| Library Manager                                |
| Media Scanner                                  |
| Metadata Manager                               |
| Playback Manager                               |
| Watch Progress Manager                         |
| Search & Filter Service                        |
| File System Manager                            |
+------------+----------------------+------------+
             |                      |
             v                      v
+----------------------+  +----------------------+
|   LOCAL DATABASE     |  |   MEDIA ENGINE       |
|                      |  |                      |
| SQLite + SQLx        |  | MPV / libmpv         |
|                      |  | FFprobe              |
| Movies               |  | Playback             |
| Media Files          |  | Subtitle             |
| Genres               |  | Audio Tracks         |
| Watch Progress       |  | Playback Events      |
| Library Folders      |  |                      |
+----------------------+  +----------------------+
             |
             v
+------------------------------------------------+
|                LOCAL STORAGE                   |
|                                                |
| Movies Folder                                  |
| External Hard Disk                             |
| External SSD                                   |
| Artwork Cache                                  |
| Application Data                               |
+------------------------------------------------+
```

## 9.3 Frontend Architecture

Frontend menggunakan component-based architecture.

Suggested structure:

```text
src/
├── components/
│   ├── layout/
│   ├── movie-card/
│   ├── carousel/
│   ├── player/
│   └── common/
│
├── pages/
│   ├── home/
│   ├── movies/
│   ├── genres/
│   ├── movie-detail/
│   ├── watchlist/
│   ├── favorites/
│   └── settings/
│
├── services/
│   ├── library-service/
│   ├── scanner-service/
│   ├── metadata-service/
│   ├── playback-service/
│   └── progress-service/
│
├── hooks/
├── stores/
├── types/
├── utils/
└── styles/
```

**Frontend Responsibilities:**

- Rendering interface.
- Managing UI state.
- Calling Tauri commands.
- Listening to backend events.
- Rendering movie information.
- Managing player controls.
- Displaying scanning progress.

Frontend tidak boleh membaca seluruh filesystem secara langsung. Operasi filesystem dilakukan melalui Rust backend.

## 9.4 Backend Architecture

Suggested structure:

```text
src-tauri/
├── src/
│   ├── main.rs
│   ├── lib.rs
│   │
│   ├── commands/
│   │   ├── library.rs
│   │   ├── scanner.rs
│   │   ├── movie.rs
│   │   ├── playback.rs
│   │   └── settings.rs
│   │
│   ├── database/
│   │   ├── connection.rs
│   │   ├── models/
│   │   └── repositories/
│   │
│   ├── scanner/
│   │   ├── directory_scanner.rs
│   │   ├── file_detector.rs
│   │   └── duplicate_checker.rs
│   │
│   ├── media/
│   │   ├── ffprobe.rs
│   │   ├── mpv.rs
│   │   └── subtitle.rs
│   │
│   ├── metadata/
│   │   ├── metadata_provider.rs
│   │   └── metadata_matcher.rs
│   │
│   └── services/
│
└── migrations/
```

**Backend Responsibilities:**

- Mengelola business logic.
- Memproses file scanning.
- Mengakses database.
- Mengatur media playback engine.
- Mengelola metadata film.
- Mengirim event kepada frontend.
- Menjalankan proses background.

## 9.5 Communication Between Frontend & Backend

Komunikasi menggunakan Tauri Commands dan Events.

**Commands:**

Digunakan untuk request dari frontend menuju backend.

Contoh:

```text
add_library_folder(path)
remove_library_folder(folder_id)
scan_library(folder_id)
get_movies()
get_movie_detail(movie_id)
search_movies(keyword)
play_movie(media_id)
pause_movie()
resume_movie()
seek_movie(position)
get_watch_progress(movie_id)
save_watch_progress(movie_id, position)
```

**Events:**

Digunakan untuk mengirim update dari backend kepada frontend.

Contoh:

```text
scan_started
scan_progress
scan_completed
scan_error

playback_started
playback_paused
playback_position_changed
playback_completed
playback_error
```

Frontend harus menerima scanning dan playback updates tanpa melakukan polling berlebihan.

## 9.6 Database Architecture

Database utama menggunakan SQLite.

Relasi utama:

```text
Library Folder
      |
      | 1:N
      v
Media File
      |
      | N:1
      v
Movie
  |
  |---- Movie Genre ---- Genre
  |
  |---- Movie Collection ---- Collection
  |
  |---- Watch Progress
  |
  |---- Favorite
  |
  |---- Watchlist
```

**Database Requirements:**

- Foreign key constraints.
- Database migrations.
- Indexed search fields.
- Transaction support.
- Safe database initialization.
- Backup and recovery strategy.

## 9.7 Media Scanning Architecture

Scanning dijalankan menggunakan background task pada Rust backend.

Scanning process:

```text
User Selects Folder
        |
        v
Rust Backend Receives Path
        |
        v
Directory Scanner
        |
        v
Detect Supported Video Files
        |
        v
Read File Information
        |
        v
FFprobe Inspection
        |
        v
Movie Identification
        |
        v
Database Comparison
        |
        v
Insert / Update Records
        |
        v
Emit Scan Progress Events
        |
        v
Update Frontend
```

**Scanning Rules:**

- Jangan memblokir UI.
- Hindari scanning ulang file yang belum berubah.
- Gunakan file path dan karakteristik file untuk identifikasi media.
- Pertahankan metadata yang sudah dikonfirmasi pengguna.
- Simpan error per file.
- Jangan menghapus data film secara otomatis ketika file tidak ditemukan.
- Dukung scanning berulang dan incremental scanning.

## 9.8 Metadata Provider Integration

Metadata provider bersifat opsional.

Arsitektur menggunakan abstraction agar provider dapat diganti tanpa mengubah keseluruhan business logic.

```text
Metadata Service
       |
       v
Metadata Provider Interface
       |
       +---- Provider A
       |
       +---- Provider B
       |
       v
Metadata Matching
       |
       v
Movie Database
```

Metadata yang sudah diunduh disimpan secara lokal.

Ketika internet tidak tersedia, aplikasi menggunakan metadata cache yang sudah tersimpan.

## 9.9 Media Playback Architecture

Playback menggunakan MPV/libmpv sebagai engine utama.

```text
React Player UI
       |
       v
Tauri Backend
       |
       v
Playback Manager
       |
       v
MPV / libmpv
       |
       v
Local Video File
       |
       v
Playback Events
       |
       v
Watch Progress Manager
       |
       v
SQLite Database
```

Playback manager bertanggung jawab mengatur:

- Initialize player.
- Open media file.
- Playback controls.
- Subtitle selection.
- Audio track selection.
- Seeking.
- Current playback position.
- Playback completion.
- Error handling.

Implementasi video rendering dan komunikasi player dengan window desktop menjadi technical spike wajib sebelum development player secara penuh.

## 9.10 Technology Integration & Validation

Sebelum masuk ke implementasi seluruh fitur MVP, developer harus melakukan technical validation terhadap integrasi berikut:

| Technical Spike | Validation Objective |
|---|---|
| Tauri 2 + React | Desktop application berjalan stabil |
| Tauri + Rust | Commands dan events berjalan |
| SQLite + SQLx | CRUD dan migrations berjalan |
| Rust + FFprobe | Metadata file video berhasil dibaca |
| Tauri + MPV | Video dapat dimainkan dalam desktop application |
| MPV + Subtitle | Subtitle eksternal dan internal dapat digunakan |
| Background Scanner | Scanning tidak membuat UI freeze |
| External HDD | File dapat diakses setelah drive terhubung kembali |

**Definition of Done:**

Seluruh integrasi yang menjadi ketergantungan fitur utama MVP harus berhasil diuji sebelum fitur terkait dinyatakan selesai.

---

# 10. Important Business Rules

## 10.1 File Management

ReelVault hanya mengelola referensi dan informasi file.

Aplikasi tidak boleh mengubah lokasi atau isi file film secara otomatis.

## 10.2 Movie Identification

Dua file film yang memiliki judul sama tetapi berada di lokasi berbeda harus dapat dikelola dengan aman.

Satu entitas Movie dapat memiliki lebih dari satu Media File apabila pengguna memang memiliki beberapa salinan atau versi film.

## 10.3 Missing File

Jika file tidak ditemukan:

- Movie record tetap disimpan.
- Watch progress tetap dipertahankan.
- Informasi metadata tetap ditampilkan.
- Status media berubah menjadi unavailable.
- Pengguna dapat menghubungkan kembali file melalui proses rescan atau relink.

## 10.4 Metadata Matching

Jika hasil pencocokan metadata memiliki beberapa kemungkinan, pengguna harus dapat memilih hasil yang benar atau mengisi metadata secara manual.

## 10.5 Playback Progress

Progres harus dihubungkan dengan media yang relevan agar pengguna tidak kehilangan posisi tontonan ketika memiliki beberapa versi file film yang sama.

---

# 11. MVP Development Roadmap

## Phase 1 – Project Foundation

- Setup Tauri 2.
- Setup React + TypeScript.
- Setup Tailwind CSS dan shadcn/ui.
- Setup Rust backend.
- Setup SQLite dan SQLx.
- Setup application architecture.
- Setup navigation dan layout dasar.
- Setup theme.
- Setup database migrations.

**Deliverable:** Aplikasi desktop dengan dashboard awal dan struktur backend yang siap dikembangkan.

## Phase 2 – Library Management

- Add library folder.
- Media scanner.
- Video file detection.
- File information extraction menggunakan FFprobe.
- Database integration.
- Rescan functionality.
- Missing file handling.

**Deliverable:** Pengguna dapat mendaftarkan folder dan melihat seluruh koleksi film yang ditemukan.

## Phase 3 – Metadata & Movie Library UI

- Movie metadata model.
- Metadata lookup.
- Manual metadata editor.
- Artwork caching.
- Movie detail page.
- Search and filtering.

**Deliverable:** Koleksi film dapat ditampilkan dengan poster, sinopsis, dan informasi film.

## Phase 4 – Video Player

- MPV/libmpv integration.
- Playback controls.
- Subtitle support.
- Audio track selection.
- Fullscreen support.
- Playback progress tracking.
- Playback error handling.

**Deliverable:** Film dapat diputar langsung dari aplikasi desktop.

## Phase 5 – Personalization & Polish

- Watchlist.
- Favorites.
- Recently Watched.
- Settings.
- Error handling.
- Performance optimization.
- Application packaging.
- Installation testing.

**Deliverable:** MVP siap digunakan secara lokal.

---

# 12. MVP Acceptance Criteria

MVP dinyatakan berhasil apabila:

1. Pengguna dapat menginstal dan menjalankan aplikasi desktop.
2. Pengguna dapat menambahkan folder film dari laptop atau external hard disk.
3. Aplikasi mampu melakukan scanning terhadap file video dan subfolder.
4. Hasil scanning tersimpan dalam database lokal.
5. Pengguna dapat melihat poster dan informasi film.
6. Pengguna dapat mencari dan memfilter film.
7. Pengguna dapat membuka halaman detail film.
8. Pengguna dapat memutar film langsung dari aplikasi.
9. Pengguna dapat memilih subtitle yang tersedia.
10. Aplikasi dapat menyimpan dan melanjutkan progres tontonan.
11. Watchlist dan Favorites berfungsi.
12. Fitur inti tetap dapat digunakan tanpa internet.
13. Aplikasi tidak memodifikasi atau menghapus file film milik pengguna.
14. Aplikasi dapat menangani external hard disk yang dilepas dan dipasang kembali.

---

# 13. Success Metrics

Target awal untuk mengevaluasi MVP:

| Metric | Target |
|---|---|
| Library Scan Success | Minimal 95% file yang didukung berhasil diindeks |
| Duplicate Records | Tidak ada duplikasi akibat rescan normal |
| Playback Progress Persistence | Minimal 99% pada skenario pengujian normal |
| Offline Core Feature Availability | 100% fitur inti dapat digunakan offline |
| UI Responsiveness | UI tidak freeze ketika scanning berjalan |
| Data Integrity | Tidak kehilangan metadata ketika media tidak tersedia |

Target di atas merupakan sasaran pengujian awal, bukan hasil performa yang telah terbukti.

---

# 14. Potential Risks & Mitigation

| Risk | Impact | Mitigation |
|---|---|---|
| Metadata salah | Informasi film tidak akurat | Konfirmasi hasil matching dan manual editing |
| File berpindah lokasi | Film tidak dapat diputar | Rescan dan relink media |
| External HDD terputus | Media unavailable | Simpan metadata dan tampilkan status |
| Codec tidak didukung | Playback gagal | Gunakan media engine dengan dukungan codec luas |
| Library besar | Scanning lambat | Background processing dan incremental scanning |
| Database corrupt | Kehilangan data library | Transaction, backup, dan recovery |
| Artwork terlalu besar | Konsumsi storage tinggi | Thumbnail dan cache management |
| MPV integration issue | Playback tidak berjalan sesuai harapan | Technical spike dan validasi embedding |
| Native dependency issue | Kesulitan packaging | Uji dependency dan installer sejak awal |

---

# 15. Final Product Definition

ReelVault adalah aplikasi desktop media library yang memungkinkan pengguna mengelola koleksi film lokal dengan pengalaman antarmuka seperti layanan streaming modern.

Fokus utama MVP adalah:

**Discover → Organize → Browse → Play → Resume**

Pengguna cukup menambahkan folder berisi file film, kemudian ReelVault akan mengindeks koleksi tersebut, menampilkan poster dan informasi film, serta menyediakan pemutaran langsung melalui aplikasi desktop.

## 15.1 Final MVP Technology Decisions

Keputusan teknologi awal proyek:

| Category | Final Decision |
|---|---|
| Desktop Framework | Tauri 2 |
| Frontend Framework | React |
| Language | TypeScript |
| Styling | Tailwind CSS |
| UI Components | shadcn/ui |
| Backend | Rust |
| Database | SQLite |
| Database Access | SQLx |
| Media Playback | MPV / libmpv |
| Media Inspection | FFprobe |
| Storage | Local Filesystem |
| Architecture | Offline-first |

## 15.2 Product Success Definition

Keberhasilan produk bukan ditentukan oleh banyaknya fitur streaming, melainkan oleh seberapa baik aplikasi mengubah koleksi file lokal menjadi pengalaman media library yang nyaman, cepat, dan terorganisasi.

ReelVault harus mampu memberikan pengalaman seperti memiliki layanan streaming pribadi, tanpa ketergantungan pada server streaming dan tanpa harus mengunggah file film ke internet.

---

**End of PRD – ReelVault v1.1**
