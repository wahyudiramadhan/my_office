# Uji terima fase 1

## Cek manual

### Task 8 — Viewer

Jalankan `cargo run -p my-office -- crates/pdf-core/tests/fixtures/hello-3p.pdf` (argumen CLI membuka file).

- [ ] Halaman 2 (landscape) tampil dengan orientasi dan proporsi benar.
- [ ] Zoom 25%–400% tetap tajam di layar Retina (gambar lama di-stretch sebentar, lalu dirender ulang ±150 ms).
- [ ] Putar 4× kembali ke orientasi awal.
- [ ] Tiga mode (Single page, Continuous, Two pages) berfungsi.
- [ ] PageDown / PageUp / Home / End berpindah halaman; nomor halaman di status bar ikut berubah.

### Task 9 — Sidebar (thumbnail dan outline)

Jalankan `cargo run -p my-office -- crates/pdf-core/tests/fixtures/outline.pdf`.

- [ ] Panel outline tampil; klik panah "Bab 2" membuka "Bab 2.1", klik "Bab 2.1" lompat ke halaman 3.
- [ ] Keyboard: Tab ke baris outline, panah kanan/kiri buka-tutup, Enter navigasi; di thumbnail Enter navigasi.
- [ ] Thumbnail halaman aktif diberi border aksen dan ikut ter-scroll saat halaman berganti; klik thumbnail lompat ke halaman itu.
- [ ] File tanpa outline (`hello-3p.pdf`): panel outline tidak tampil.
- [ ] File 600 halaman dari perf test: scroll thumbnail halus, RAM < 1 GB (Activity Monitor / Task Manager).

### Task 10 — Seleksi, salin, dan pencarian

Jalankan `cargo run -p my-office -- crates/pdf-core/tests/fixtures/hello-3p.pdf`.

- [ ] Seleksi "Dunia halaman" di halaman landscape (halaman 2) dengan drag, Ctrl/Cmd+C, lalu tempel di editor lain → teks sama. Kursor berubah jadi kursor teks di atas teks.
- [ ] Ctrl/Cmd+F, ketik "halaman" → status "3 results"; Enter / Shift+Enter (atau tombol ▼ / ▲) berpindah hasil dan berputar dari terakhir ke pertama; hit aktif oranye, hit lain kuning.
- [ ] Putar 90° (Ctrl/Cmd+R) → highlight hasil cari dan seleksi tetap pas di atas teks.
- [ ] Escape menutup bar pencarian dan menghapus highlight.
- [ ] `crates/pdf-core/tests/fixtures/scan-1p.pdf`: cari apa saja → status "This document has no searchable text", tanpa error.
- [ ] Debug: `MYOFFICE_DEBUG=1 MYOFFICE_DEBUG_SEARCH=halaman cargo run -p my-office -- crates/pdf-core/tests/fixtures/hello-3p.pdf` mencetak `search "halaman": 3 hits`.

### Task 11a — Home dashboard

Spec: `docs/superpowers/specs/2026-12-07-home-dashboard-design.md`.

#### Web (sudah diperiksa manual)

Jalankan `cd web && trunk serve`, buka di browser.

- [x] Home tampil saat start; New, Open, dan baris Recent nonaktif dengan teks "Loading PDF engine…" lalu aktif setelah PDFium siap.
- [x] New → PDF membuat `Untitled.pdf` (berikutnya `Untitled 2.pdf`, dst.) dan langsung membukanya.
- [x] Open memilih file PDF dan membukanya.
- [x] Recent dikelompokkan Today / Within 7 days / Within 30 days / Older; kolom Location berisi "Browser" dan ukuran file tampil.
- [x] Daftar Recent bertahan setelah reload halaman (IndexedDB).
- [x] Klik baris Recent langsung membuka file.
- [x] Kotak cari menyaring Recent tanpa beda huruf besar/kecil.
- [x] File korup tidak masuk Recent.
- [x] Tooltip "Coming soon" muncul di Docs / Sheets / Slides (rail dan menu New).

#### Desktop (GUI belum diperiksa manual — lakukan)

Jalankan `cargo run -p my-office` (tanpa argumen).

- [ ] Home tampil saat start tanpa argumen; dengan argumen file langsung ke viewer.
- [ ] Open memakai dialog file native (`rfd`, filter pdf) dan membuka file.
- [ ] New → PDF membuka dialog Save native (default `Untitled.pdf`); simpan lalu terbuka dan masuk Recent; Batal tidak melakukan apa-apa.
- [ ] Recent dikelompokkan Today / Within 7 days / Within 30 days / Older; Location tampil sebagai `~/…`, ukuran dibaca dari file.
- [ ] `recent.json` ada di folder data (`dirs::data_dir()/my-office/recent.json`), maks 10 entri; daftar bertahan setelah restart app.
- [ ] Klik baris Recent membuka file; kotak cari menyaring tanpa beda huruf besar/kecil.
- [ ] File korup tidak masuk Recent; `recent.json` rusak/hilang tidak membuat app gagal start.
- [ ] Tooltip "Coming soon" muncul di Docs / Sheets / Slides.
- [ ] Tombol Home di toolbar viewer kembali ke Home; item PDF di rail kembali ke dokumen yang terbuka.

#### Batasan yang diketahui (tindak lanjut)

- Web: hanya satu pembukaan file yang boleh tertunda pada satu waktu.
- Web: PDF kosong pertama setelah reload halaman bisa bergabung dengan PDF kosong pertama dari sesi sebelumnya di Recent (kunci entri = hash isi).
- Respons terlambat dari dokumen yang sudah ditutup meninggalkan entri cache yang bocor.
- Satu dokumen saja sampai 11b (multi-tab).
