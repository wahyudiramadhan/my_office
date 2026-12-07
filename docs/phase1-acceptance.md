# Uji terima fase 1

## Cek manual

### Task 8 — Viewer

Jalankan `cargo run -p my-office -- crates/pdf-core/tests/fixtures/hello-3p.pdf` (argumen CLI membuka file).

- [ ] Halaman 2 (landscape) tampil dengan orientasi dan proporsi benar.
- [ ] Zoom 25%–400% tetap tajam di layar Retina (gambar lama di-stretch sebentar, lalu dirender ulang ±150 ms).
- [ ] Putar 4× kembali ke orientasi awal.
- [ ] Tiga mode (Single page, Continuous, Two pages) berfungsi.
- [ ] PageDown / PageUp / Home / End berpindah halaman; nomor halaman di status bar ikut berubah.
