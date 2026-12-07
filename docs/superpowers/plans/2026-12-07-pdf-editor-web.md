# PDF Editor — Versi Web Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Viewer PDF yang sama dengan Fase 1 desktop, jalan di browser (Chrome, Edge, Safari, Firefox terbaru), termasuk mode terang/gelap.

**Keputusan PM (2026-12-07):**
- Arsitektur: **satu codebase Rust**. Slint dikompilasi ke `wasm32-unknown-unknown`, PDFium lewat fitur `wasm` di `pdfium-render` 0.8.37. Opsi pdf.js + frontend TS terpisah ditolak karena UI-nya harus ditulis dua kali.
- Jadwal: **mulai setelah Fase 1 desktop lolos acceptance** (`docs/phase1-acceptance.md`). Kalau dimulai sekarang, kode yang masih berubah (Task 9–11) ikut di-port.
- Mode terang/gelap sudah ada di desktop (`Palette.color-scheme` + `app/src/settings.rs`). Di web hanya penyimpanannya yang diganti ke `localStorage`.

**Tech Stack:** Slint 1.x (`backend-winit` + `renderer-femtovg` untuk wasm), `pdfium-render` fitur `wasm`, PDFium WASM dari `paulocoutinhox/pdfium-lib` (BSD/Apache), `wasm-bindgen`, `trunk` atau `wasm-pack` untuk build, `web-sys` (localStorage, File, drag-drop).

## Global Constraints

- File tidak pernah dikirim ke server; semua render di browser. Hosting cukup file statis.
- Ukuran unduhan awal: PDFium WASM ±5 MB + wasm aplikasi. Muat PDFium secara lazy setelah UI tampil.
- Lisensi sama dengan desktop: tidak boleh AGPL/GPL; atribusi Slint tetap tampil.
- Kode desktop tetap dikompilasi dan semua test `cargo test --workspace` tetap lulus. Perbedaan platform dipisah dengan `#[cfg(target_arch = "wasm32")]`.

## Bagian yang belum jalan di wasm32

| Kode sekarang | Masalah di web | Pengganti |
|---|---|---|
| `app/src/worker.rs`: `std::thread` | Tidak ada thread biasa di wasm | Proses request secara sinkron di thread utama lewat `slint::Timer` (satu request per tick supaya UI tetap responsif) |
| `pdf-core/src/store.rs`: `fs::canonicalize`, `fs::read` | Tidak ada filesystem | API `open_bytes(name, bytes)`; ID dokumen dari nama + ukuran + hash |
| `pdf-core/src/engine.rs`: `bind_to_library` | Library dinamis tidak ada | Binding wasm dari `pdfium-render` |
| `app/src/recent.rs`, `app/src/settings.rs`: `fs` | Tidak ada filesystem | `localStorage` (recent hanya menyimpan nama, bukan isi file) |
| `rfd` (Task 11) | Dialog native tidak ada | `rfd::AsyncFileDialog` (input `<input type=file>`) |
| winit `DroppedFile` | Tidak muncul di browser | Event `drop` pada elemen canvas lewat `web-sys` |
| fitur `renderer-skia` | Tidak didukung di wasm | `renderer-femtovg` khusus target wasm |

## Risiko

- Slint menggambar UI ke `<canvas>`: aksesibilitas, IME, dan Find bawaan browser lebih lemah daripada HTML biasa.
- Binary PDFium WASM dari pihak ketiga; versinya harus cocok dengan `pdfium-render` 0.8.37.
- Safari punya batas memori wasm yang lebih ketat; file 200 MB mungkin gagal.

---

### Task W0: Spike kelayakan (maksimal 1 hari)

- [ ] **Step 1:** Crate contoh kecil: Slint wasm + `pdfium-render` wasm, buka `hello-3p.pdf` dari `<input type=file>`, tampilkan halaman 1.
- [ ] **Step 2:** Uji di Chrome dan Safari. Catat ukuran unduhan dan waktu halaman pertama tampil.
- [ ] **Step 3:** Keputusan: lulus → lanjut W1. Gagal (render tidak jalan, atau halaman pertama > 3 detik) → kembali ke PM, alternatif pdf.js + TS.

### Task W1: `pdf-core` bisa dikompilasi ke wasm32

- [ ] **Step 1:** Fitur Cargo `wasm` di `pdf-core` yang mengaktifkan `pdfium-render/wasm`; `open_bytes` di `DocStore`.
- [ ] **Step 2:** Test desktop `open_bytes` sama dengan `open` untuk fixture yang sama.
- [ ] **Step 3:** `cargo build -p pdf-core --target wasm32-unknown-unknown --features wasm` lulus.

### Task W2: App bisa dikompilasi ke wasm32

- [ ] **Step 1:** Feature Slint per target di `app/Cargo.toml` (skia desktop, femtovg wasm).
- [ ] **Step 2:** Worker versi wasm berbasis `slint::Timer`; antarmuka `Request`/respons tidak berubah.
- [ ] **Step 3:** `settings.rs` dan `recent.rs` versi `localStorage`.
- [ ] **Step 4:** Entry point `#[wasm_bindgen(start)]` dan `index.html` (lewat `trunk`).

### Task W3: Buka file di web

- [ ] **Step 1:** Tombol "Buka PDF" → `AsyncFileDialog`; drag-drop ke canvas.
- [ ] **Step 2:** Password, error, dan tab memakai alur yang sama dengan desktop (`open_flow`).

### Task W4: Verifikasi dan deploy

- [ ] **Step 1:** Jalankan skenario `docs/phase1-acceptance.md` yang relevan di Chrome, Edge, Safari, Firefox, dalam mode terang dan gelap.
- [ ] **Step 2:** Build rilis statis; pastikan tidak ada request jaringan selain aset aplikasi.
- [ ] **Step 3:** Commit `feat(web): wasm build of the PDF viewer`.
