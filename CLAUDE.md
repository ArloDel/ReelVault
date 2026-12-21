# Aturan proyek ReelVault

## Commit: sebanyak mungkin, sekecil mungkin

- Satu perubahan utuh = satu commit. Commit langsung setelah jadi, jangan ditumpuk sampai task selesai.
- Pecah per langkah. Contoh urutan: dependency, migrasi, tiap fungsi beserta tesnya, tiap command, tiap komponen, tiap halaman, teks bahasa, dokumen.
- Pesan commit perlu kata "dan"? Pecah jadi dua.
- Refactor, format, dan perbaikan bug selalu terpisah dari fitur.
- Tiap commit harus bisa di-build dan tesnya lulus. Tes yang masih gagal di-commit bersama kode yang meluluskannya.
- Dilarang mengejar angka: tanpa commit kosong, tanpa memecah satu perubahan yang tidak bisa berdiri sendiri.
- Stage file satu per satu (`git add <file>`), bukan `git add -A`.
- Format pesan: `feat:`, `fix:`, `test:`, `refactor:`, `docs:`, `chore:`, lalu isi singkat dalam bahasa Inggris.
- Baris "Commit ..." di akhir tiap task pada `docs/superpowers/plans/` adalah commit penutup, bukan satu-satunya.
- Commit di branch kerja, bukan `main`. Push hanya bila diminta.
