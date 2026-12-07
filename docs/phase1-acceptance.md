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
