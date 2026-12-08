# Combine files — Rencana Implementasi

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Alat Combine files menggabungkan beberapa PDF (urutan bisa diatur) menjadi dokumen baru "Combined.pdf" yang belum tersimpan, di desktop dan web.

**Architecture:** `DocStore::combine` di `pdf-core` membuat PDF baru dari halaman semua file lalu memuatnya sebagai entri baru yang dirty. Worker meneruskan `Request::Combine` → `Response::Combined`. Aplikasi menyimpan daftar file di `AppState`, dialog Slint baru (`combine.slint`) menampilkan dan mengubah urutannya.

**Tech Stack:** Rust, pdfium-render 0.8.37, Slint 1.19, rfd (desktop), wasm-bindgen + trunk (web).

**Spec:** `docs/superpowers/specs/2026-12-08-combine-files-design.md`

## Global Constraints

- Clean-room: jangan membuka kode sumber PdfCraft. Tanpa dependensi AGPL, tanpa dependensi baru.
- UI tidak memanggil PDFium; semua lewat `pdf-core` → worker, di bawah `store::lock()`.
- Perubahan di `app/src/app.rs`, `app/ui/main.slint`, `app/src/commands.rs`, `crates/pdf-core/src/edit.rs` sekecil mungkin (sesi Fill & Sign mengubah file yang sama).
- Teks UI `@tr("...")` bahasa Inggris; dokumen bahasa Indonesia.
- Cargo: `CARGO_TARGET_DIR=/Users/wahyudi.ramadhan/my_office/target` (disk sempit; jangan `cargo clean`; bila sisa < 3 GB hapus `target/*/incremental`).
- Subagen tidak menjalankan trunk dan tidak membuka GUI; pengecekan manual hanya di build web oleh controller.

## Review Focus

1. File berpassword di tengah daftar → pesan menyebut nama file itu, store tidak berubah, daftar di dialog tetap utuh (Task 1 test `encrypted_file_is_rejected_by_name`; Task 2 menjaga daftar saat gagal).
2. File rusak / bukan PDF ikut dipilih → pesan menyebut nama file, bukan panik (Task 1 test `corrupt_file_is_rejected_by_name`).
3. Combine dua kali berturut-turut dengan file sama → dua tab terpisah, bukan tab lama diaktifkan (Task 1 test `combining_twice_gives_two_documents`).
4. Menutup tab hasil gabungan tanpa simpan → dialog "Save changes?" (dirty) (Task 1 test `combined_is_new_unsaved_and_has_no_undo`; Task 2 set_dirty).
5. Tombol Combine ditekan dua kali cepat → hanya satu permintaan (Task 2: `combine-busy` mematikan tombol dan `combine_run` mengabaikan bila busy).

---

### Task 1: `DocStore::combine` di pdf-core

**Files:**
- Create: `crates/pdf-core/src/combine.rs`
- Modify: `crates/pdf-core/src/lib.rs` (tambah `mod combine;`)
- Modify: `crates/pdf-core/src/store.rs` (`load` jadi `pub(crate)`)
- Modify: `crates/pdf-core/src/edit.rs` (tambah satu konstruktor `History`, ±4 baris, dekat `impl History`)
- Test: `crates/pdf-core/tests/combine.rs`

**Interfaces:**
- Produces: `impl DocStore { pub fn combine(&mut self, name: &str, files: Vec<(String, Vec<u8>)>) -> Result<DocInfo, CoreError> }`
- Produces (crate-internal): `History::unsaved() -> History` (rev = last_rev = 1, saved_rev = 0, tanpa snapshot).

- [ ] **Step 1: Tulis test yang gagal** di `crates/pdf-core/tests/combine.rs` (pakai `mod common; use common::{fixture, store};` seperti `tests/edit.rs`; `bytes(name)` = `std::fs::read(fixture(name))`; teks halaman = gabungan `text_layer(..).text`):
  - `combine_keeps_order_and_page_count`: file `[hello-3p.pdf, two-lines.pdf, hello-3p.pdf]` → `page_count` = 3 + n(two-lines) + 3; teks halaman 0..3 sama dengan hello-3p halaman 0..3, halaman 3 sama dengan two-lines halaman 0, halaman terakhir sama dengan hello-3p halaman 2 (bandingkan dengan teks dari dokumen sumber yang dibuka di store yang sama). `info.path == Path::new("Combined.pdf")`.
  - `combined_is_new_unsaved_and_has_no_undo`: `is_dirty(id)` true, `can_undo(id)` false; `lopdf::Document::load_mem(s.bytes(id))` punya jumlah halaman = `page_count`; `mark_saved(id)` → `is_dirty` false.
  - `combining_twice_gives_two_documents`: dua kali combine input sama → `DocId` berbeda.
  - `needs_at_least_two_files`: 0 dan 1 file → `CoreError::InvalidEdit(m)` dengan `m == "pick at least two files"`.
  - `encrypted_file_is_rejected_by_name`: `[hello-3p.pdf, encrypted.pdf]` → `InvalidEdit(m)` dengan `m.contains("encrypted.pdf") && m.contains("password-protected")`.
  - `corrupt_file_is_rejected_by_name`: `[hello-3p.pdf, ("broken.pdf", isi corrupt.pdf)]` → `InvalidEdit(m)` dengan `m.contains("broken.pdf")`.

- [ ] **Step 2: Jalankan, pastikan gagal kompilasi** (`combine` belum ada):
  `CARGO_TARGET_DIR=/Users/wahyudi.ramadhan/my_office/target cargo test -p pdf-core --test combine`

- [ ] **Step 3: Implementasi.** Di bawah `lock()`: tolak < 2 file; `pdfium().create_new_pdf()`; per file `load_pdf_from_byte_vec(bytes, None)` — galat `PasswordError` → `InvalidEdit(format!("\"{name}\" is password-protected"))`, galat lain → `InvalidEdit(format!("\"{name}\" can't be read"))`; 0 halaman → `"\"{name}\" has no pages"`; total > `u16::MAX` → `"too many pages"`; `copy_page_range_from_document(&src, 0..=n-1, out.pages().len())`. `save_to_bytes`, lepas dokumen keluaran, lalu `self.load(PathBuf::from(format!("{name}#combined#{}", self.next_id)), PathBuf::from(name), bytes, None)` dan set `history = History::unsaved()` pada entri baru. Doc comment satu baris seperti di spec.

- [ ] **Step 4: Jalankan test, pastikan lolos**, lalu `cargo test -p pdf-core` (semua) dan `cargo clippy -p pdf-core --all-targets -- -D warnings`.

- [ ] **Step 5: Commit** `feat(pdf-core): combine several PDFs into a new unsaved document`

### Task 2: Worker, perintah, dialog, desktop + web

**Files:**
- Create: `app/ui/combine.slint` (komponen `CombineBody`)
- Modify: `app/src/worker.rs`, `app/src/commands.rs`, `app/src/app.rs`, `app/ui/main.slint`, `web/src/lib.rs`, `web/index.html`

**Interfaces:**
- Consumes: `DocStore::combine` (Task 1).
- Produces:
  - `Request::Combine(Vec<(String, Vec<u8>)>)` → `Response::Combined(Result<DocInfo, CoreError>)`; `panicked` → `Combined(Err(..))`.
  - `Action::Combine`; `action("tool.combine") == Some(Combine)`; tambahkan `"tool.combine"` ke daftar `only_listed_commands_are_active`.
  - `pub fn combine_add(ui: &MainWindow, name: String, bytes: Vec<u8>)` di `app.rs` (dipakai desktop dan web).
  - `#[wasm_bindgen] pub fn combine_add_pdf(name: String, bytes: Vec<u8>) -> Result<(), JsValue>` di `web/src/lib.rs` (pola `insert_pdf`: `invoke_from_event_loop`).
  - Slint `MainWindow`: `in property <[string]> combine-names`, `in property <bool> combine-busy`, callback `combine-add()`, `combine-move(int /* index */, int /* -1 | 1 */)`, `combine-remove(int)`, `combine-run()`, `combine-cancel()`, `public function open-combine()`, `public function close-combine()`.

- [ ] **Step 1: Test perintah gagal dulu**: tambahkan `"tool.combine"` ke `active` di `commands.rs::only_listed_commands_are_active`; jalankan `cargo test -p my_office only_listed` → FAIL.

- [ ] **Step 2: `commands.rs`**: varian `Combine`, mapping `"tool.combine" => Combine`. Test lolos.

- [ ] **Step 3: `worker.rs`**: varian Request/Response di atas, `handle` memanggil `store.combine("Combined.pdf", files)`, `panicked` menangani.

- [ ] **Step 4: `combine.slint` + `main.slint`**: `CombineBody` bergaya kartu dialog (`Palette.background`, radius 8, border, shadow, Escape = cancel), judul `@tr("Combine files")`, baris per nama (teks dipotong `overflow: elide`, tombol ikon `chevron-up`/`chevron-down`/`x` dari `ui/icons/*.svg` via `@image-url`; naik nonaktif di baris pertama, turun di baris terakhir), teks `@tr("Add at least two PDF files.")` bila < 2, tombol `@tr("Add files…")`, `@tr("Cancel")`, dan primary `combine-busy ? @tr("Combining…") : @tr("Combine")` (enabled bila ≥ 2 dan tidak busy). Di `main.slint`: import, properti/callback di atas, `PopupWindow` 440px terpusat seperti `confirm` (`close-policy: no-auto-close`), `open-combine()`/`close-combine()` (tutup + `root.refocus()`).

- [ ] **Step 5: `app.rs`**:
  - `AppState.combine_files: Vec<(String, Vec<u8>)>`; `refresh_combine(ui, &AppState)` mengisi `combine-names`.
  - `run_command`: `Combine` → `open-combine()` lalu buka pemilih (lihat bawah).
  - Pemilih: desktop `rfd::AsyncFileDialog::new().add_filter("PDF", &["pdf"]).pick_files()` di `slint::spawn_local`, baca tiap `f.read().await`, `combine_add`; web `crate::web::pick_file("combine")`. Dipakai juga oleh callback `combine-add`.
  - `combine-move`/`combine-remove` mengubah `combine_files` (`swap`/`remove`, abaikan indeks di luar batas) lalu `refresh_combine`.
  - `combine-run`: abaikan bila `combine-busy` atau < 2; set busy, kirim `Request::Combine(combine_files.clone())`.
  - `combine-cancel`: kosongkan daftar, `close-combine()`.
  - `Response::Combined(Ok(info))`: busy false, kosongkan daftar, `close-combine()`, `set_dirty(id, true)`, lalu buka tab dengan jalur yang sama seperti `Response::Opened(Ok(info), PathBuf::new())` (hindari menyalin badan Opened; boleh memanggil ulang `handle_response` setelah melepas borrow). Di cabang Opened desktop, `push_recent` hanya bila `info.path.is_absolute()`.
  - `Response::Combined(Err(e))`: busy false; toast `"Couldn't combine: {m}"` (`m` = pesan `InvalidEdit`, selain itu `e.to_string()`); daftar tetap.

- [ ] **Step 6: Web**: `web/index.html` tambah `<input type="file" id="combine" accept="application/pdf,.pdf" multiple hidden>` dan listener `change` yang memanggil `app.combine_add_pdf(f.name, new Uint8Array(await f.arrayBuffer()))` untuk tiap file berurutan lalu mengosongkan `value`; `web/src/lib.rs` tambah `combine_add_pdf`.

- [ ] **Step 7: Verifikasi**:
  - `cargo test --workspace` lolos
  - `cargo clippy --workspace --all-targets -- -D warnings` bersih
  - `cargo clippy -p my_office -p web --target wasm32-unknown-unknown -- -D warnings` bersih (nama paket sesuai `Cargo.toml`)

- [ ] **Step 8: Commit** `feat(app): combine files dialog on desktop and web`

### Task 3 (controller): pengecekan manual di web

- [ ] `trunk serve --release` (konfigurasi "web", port 8080). Pilih Combine files → pilih 2 file (hello-3p, two-lines) → urutan dibalik → Combine → tab "Combined.pdf" dirty dengan jumlah halaman benar → Save mengunduh. Tambah `encrypted.pdf` → toast menyebut nama file, daftar tetap.
- [ ] Catat hasil di spec (bagian "Hasil penerimaan") dan commit.
