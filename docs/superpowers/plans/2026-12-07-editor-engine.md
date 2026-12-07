# Engine Edit PDF (fondasi + kelola halaman) — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `pdf-core` mendapat sesi edit (edit, undo/redo, dirty, simpan atomik) di atas PDFium. Sesi ini dibuktikan ujung ke ujung lewat kelola halaman di grid Organize: rotate, delete, insert, extract, dan split.

**Architecture:** Setiap dokumen terbuka menyimpan byte file kerja. Sebuah edit dijalankan lewat `pdfium-render`, diserialisasi, lalu dokumen dibuka ulang dari byte hasilnya, sehingga yang tampil sama dengan yang tersimpan. Undo/redo memakai tumpukan snapshot byte. Simpan ditulis ke file sementara lalu di-rename. UI tetap hanya berbicara ke `pdf-core` lewat worker.

**Tech Stack:** Rust, `pdfium-render` 0.8.37, Slint 1.19, `rfd` 0.18 (dialog simpan dan konfirmasi).

**Spec:** `docs/superpowers/specs/2026-12-07-editor-engine-design.md` (lihat bagian "Temuan saat menyusun plan"). Plan ini dijalankan **setelah** `2026-12-07-editor-layout.md`, karena memakai `commands.rs`, `TabRow.dirty`, toast, dan grid Organize dari plan itu.

**Di luar plan ini (plan berikutnya, satu per fitur):** anotasi dan panel Comments, isi form dan banner form, lampiran/layer, menyusun ulang halaman dengan drag, edit di web, dan simpan incremental.

## Global Constraints

- Clean-room: **jangan membuka file sumber PdfCraft** (`github.com/storytold/pdfcraft`, `crates/*/src`). Desain hanya dari spec ini, ISO 32000, dan dokumentasi PDFium/`pdfium-render`.
- Tidak ada dependensi baru selain yang sudah ada di workspace.
- File asli user tidak pernah ditulis sebelum Save. Save = tulis `<nama>.tmp` di folder yang sama → `sync_all` → `rename`. Kalau gagal, file asli utuh dan `.tmp` dihapus.
- Riwayat undo maksimal 20 langkah **dan** total snapshot maksimal 256 MiB per dokumen. Snapshot tertua dibuang lebih dulu, tetapi snapshot "terakhir disimpan" tidak pernah dibuang selama masih dibutuhkan untuk `is_dirty`.
- Web (wasm32): semua perintah edit tetap "Segera" karena simpan PDFium gagal di build wasm (lihat komentar di `blank_a4_pdf`, `crates/pdf-core/src/store.rs`).
- Semua akses PDFium memegang `store::lock()` seperti kode sekarang.

## Review Focus

- Save ke folder read-only atau disk penuh → toast error, file asli utuh, tidak ada `.tmp` tertinggal, dan dokumen tetap dirty (Task 3, test `atomic_write_failure_keeps_original`).
- Dokumen terenkripsi (`encrypted.pdf`, dibuka dengan password) lalu diedit dan disimpan → hasilnya masih meminta password yang sama. Kalau PDFium membuang enkripsi, Save diblokir dengan pesan, jangan diam-diam menyimpan tanpa password (Task 1 test `encrypted_roundtrip_keeps_password`, Task 2 perilaku `CoreError::EncryptionLost`).
- Menghapus semua halaman → ditolak dengan pesan, bukan menghasilkan PDF 0 halaman (Task 2, test `delete_all_pages_is_rejected`).
- Menutup tab atau keluar app dengan dokumen dirty → muncul pilihan Save / Don't save / Cancel, dan Cancel membatalkan penutupan (Task 4, manual).
- Insert dari file yang terenkripsi atau rusak → toast error dan dokumen tidak berubah (riwayat undo tidak bertambah) (Task 2, test `insert_corrupt_leaves_doc_unchanged`).

---

### Task 1: Uji coba risiko PDFium (spike sebagai test)

Membuktikan risiko 1, 2, dan 4 di spec dengan test nyata, lalu mencatat hasilnya. Risiko 5 (wasm) sudah terbukti gagal. Risiko 3 (appearance stream) ditunda ke plan anotasi.

**Files:**
- Create: `crates/pdf-core/tests/edit_spike.rs`
- Modify: `docs/superpowers/specs/2026-12-07-editor-engine-design.md` (isi hasil di bagian "Temuan saat menyusun plan")

- [ ] **Step 1: Tulis test** (memakai `pdfium-render` langsung lewat helper `tests/common`):
  - `full_save_roundtrip_keeps_pages`: buka `hello-3p.pdf`, `set_rotation` halaman 0 ke 90°, `save_to_bytes`, lalu buka ulang → 3 halaman, halaman 0 berotasi 90, teks halaman 1 tetap bisa diekstrak.
  - `reopen_cost_100_pages`: buat dokumen 102 halaman (salin `hello-3p.pdf` 34×), lalu ukur `save_to_bytes` + buka ulang. Cetak waktunya dengan `eprintln!`, dan assert < 1500 ms (build release: `cargo test --release`).
  - `encrypted_roundtrip_keeps_password`: buka `encrypted.pdf` dengan password fixture, lalu `save_to_bytes`; buka ulang tanpa password → assert `PasswordRequired`. **Catat hasilnya, apa pun itu**: bila gagal, ganti test menjadi `encrypted_save_loses_password` yang mengunci perilaku itu, dan Task 2 memakai `EncryptionLost`.
  - `checkbox_set_updates_value`: hanya jalan bila ada fixture form. Bila tidak ada fixture, tunda ke plan form dan catat di spec.
- [ ] **Step 2:** `cargo test -p pdf-core --release --test edit_spike -- --nocapture` → catat waktu dan hasil.
- [ ] **Step 3:** Tulis hasilnya di spec (3–6 baris). Kalau `reopen_cost` melebihi batas, ubah Task 2 menjadi "tanpa buka ulang setelah edit; buka ulang hanya saat undo/redo" dan catat di spec.
- [ ] **Step 4:** Commit `test(pdf-core): pdfium edit spike`.

---

### Task 2: Sesi edit di `pdf-core`

**Files:**
- Create: `crates/pdf-core/src/edit.rs`, `crates/pdf-core/tests/edit.rs`
- Modify: `crates/pdf-core/src/store.rs` (`Entry` menyimpan `bytes: Vec<u8>` dan `history: History`; `load` menyimpan salinan byte), `crates/pdf-core/src/error.rs`, `crates/pdf-core/src/lib.rs`

**Interfaces:**
- Produces:
  - `pub enum EditOp { RotatePages { pages: Vec<u16>, quarter_turns: i8 /* +1 = 90° searah jarum jam, -1 berlawanan */ }, DeletePages { pages: Vec<u16> }, InsertFromBytes { at: u16, bytes: Vec<u8>, password: Option<String> } }`.
  - `CoreError::InvalidEdit(String)` dan `CoreError::EncryptionLost` (yang terakhir hanya bila Task 1 membuktikan enkripsi hilang).
  - `DocStore::edit(&mut self, id: DocId, op: EditOp) -> Result<DocInfo, CoreError>`: jalankan op → `save_to_bytes` → buka ulang dari byte baru (`DocId` dan `path` tetap) → dorong snapshot lama ke undo → kosongkan redo. Gagal di langkah mana pun → dokumen dan riwayat tidak berubah.
  - `DocStore::undo(&mut self, id) -> Result<Option<DocInfo>, CoreError>` / `redo(...)`: `None` bila tumpukan kosong.
  - `DocStore::can_undo(&self, id) -> bool`, `can_redo`, `is_dirty(&self, id) -> bool` (byte sekarang ≠ snapshot terakhir disimpan; bandingkan dengan nomor revisi, bukan isi byte).
  - `DocStore::bytes(&self, id) -> Result<&[u8], CoreError>`, `DocStore::mark_saved(&mut self, id)`.
  - `DocStore::extract(&self, id, pages: &[u16]) -> Result<Vec<u8>, CoreError>`: dokumen baru lewat `copy_pages_from_document`, lalu `save_to_bytes`.
  - `DocStore::split(&self, id, starts: &[u16]) -> Result<Vec<Vec<u8>>, CoreError>`: memotong dokumen **sebelum** setiap halaman di `starts` (0 diabaikan, nilai di-dedup dan diurutkan). Contoh: 10 halaman, `starts=[3,7]` → bagian 0–2, 3–6, 7–9.
  - `pub(crate) struct History`: tumpukan undo/redo berisi `(revision: u64, bytes: Vec<u8>)`, dengan `saved_rev: u64`. Batasnya mengikuti Global Constraints.
- Validasi: halaman di luar rentang → `PageOutOfRange`; `pages` kosong → `InvalidEdit("no pages selected")`; delete semua halaman → `InvalidEdit("cannot delete every page")`; `quarter_turns` dinormalisasi mod 4 dan ditambahkan ke rotasi yang sudah ada.

- [ ] **Step 1: Tulis test** di `tests/edit.rs` (fixture `hello-3p.pdf`, `encrypted.pdf`, `corrupt.pdf`):
  - `rotate_then_undo_redo`: rotate [0] +1 → halaman 0 berotasi 90, `is_dirty`; undo → 0°, tidak dirty; redo → 90°, dirty.
  - `rotate_ccw_wraps`: rotate [1] −1 → 270°.
  - `delete_pages_updates_info`: delete [0,2] → `page_count == 1`, dan teks halaman 0 = teks halaman 1 dulu.
  - `delete_all_pages_is_rejected`: delete [0,1,2] → `InvalidEdit`; `page_count` tetap 3; `can_undo` false.
  - `insert_from_bytes_at_end_and_start`: insert `hello-3p` di 3 → 6 halaman; undo; insert di 0 → 6 halaman, dan halaman 3 = halaman 0 asli.
  - `insert_corrupt_leaves_doc_unchanged`: insert `corrupt.pdf` → error; `page_count` 3; `can_undo` false.
  - `new_edit_clears_redo`: edit, undo, edit lain → `can_redo` false.
  - `history_cap_20`: 25 kali rotate → undo berhasil tepat 20 kali.
  - `mark_saved_clears_dirty`: edit → `mark_saved` → tidak dirty; undo → dirty lagi.
  - `extract_and_split`: extract [2,0] dari 3 halaman → dokumen 2 halaman dengan urutan sesuai urutan halaman asli (0, 2); split `[1]` → 2 bagian, masing-masing 1 dan 2 halaman.
- [ ] **Step 2:** `cargo test -p pdf-core --test edit` → FAIL.
- [ ] **Step 3:** Implementasikan sesuai Interfaces.
- [ ] **Step 4:** `cargo test -p pdf-core` → PASS (test lama tetap hijau).
- [ ] **Step 5:** Commit `feat(pdf-core): edit session with undo, extract, split`.

---

### Task 3: Simpan atomik

**Files:**
- Create: `app/src/save.rs`
- Modify: `app/src/lib.rs`

**Interfaces:**
- Produces: `pub fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()>`. Menulis ke `path` + `.tmp` (nama file + `.tmp`, di folder yang sama), lalu `sync_all`, lalu `rename`. Saat error, `.tmp` dihapus sebelum error dikembalikan. Hanya untuk non-wasm32 (`#[cfg(not(target_arch = "wasm32"))]`).
- [ ] **Step 1: Tulis test** (memakai `std::env::temp_dir()` + subfolder unik):
  - `atomic_write_replaces_and_leaves_no_tmp`: file lama "a" → tulis "bb" → isinya "bb", dan `.tmp` tidak ada.
  - `atomic_write_failure_keeps_original`: (unix) folder di-`chmod 0o555` → `atomic_write` gagal, file asli tetap "a", dan `.tmp` tidak ada. Kembalikan izin di akhir test.
- [ ] **Step 2:** → FAIL. **Step 3:** implementasikan. **Step 4:** → PASS.
- [ ] **Step 5:** Commit `feat(app): atomic file write`.

---

### Task 4: Worker, perintah, dan UI kelola halaman (desktop)

**Files:**
- Modify: `app/src/worker.rs`, `app/src/app.rs`, `app/src/commands.rs`, `app/src/shortcuts.rs`, `app/src/organize.rs` (bila perlu helper), `app/ui/organize.slint`, `app/ui/main.slint`

**Interfaces:**
- Consumes: Task 2 (`EditOp`, `edit`, `undo`, `redo`, `bytes`, `mark_saved`, `extract`, `split`, `is_dirty`), Task 3 (`atomic_write`), plan layout (`commands::Action`, `run_command`, `show-toast`, `TabRow.dirty`, `Selection`, `organize-open`).
- Produces:
  - `Request::Edit(DocId, EditOp)`, `Request::Undo(DocId)`, `Request::Redo(DocId)`, `Request::Save { id: DocId, path: PathBuf, then_close: bool }`, `Request::Export { id: DocId, pages: Vec<u16>, split: bool, dir_or_path: PathBuf }`.
  - `Response::Edited(DocId, Result<Option<DocInfo>, CoreError>)` (untuk edit/undo/redo; `None` = tidak ada yang di-undo), `Response::Saved(DocId, PathBuf, Result<(), String>, bool /*then_close*/)`, `Response::Exported(Result<usize /*jumlah file*/, String>)`, dan `dirty`/`can_undo`/`can_redo` ikut dikirim di `Edited` dan `Saved` sebagai `(bool, bool, bool)`.
  - `commands.rs`: `Action::{RotatePagesCw, RotatePagesCcw, DeletePages, InsertPages, ExtractPages, SplitPages, Save, SaveAs, Undo, Redo}`. Id `page.rotate-cw`, `page.rotate-ccw`, `page.delete`, `page.insert`, `page.extract`, `page.split`, `file.save` menjadi aktif **hanya di non-wasm32** (`action()` memakai `cfg`). Tambah entri `file.save-as` ("Save as…", File, save, `Mod+Shift+S`), `edit.undo` ("Undo", Edit, undo-2, `Mod+Z`), dan `edit.redo` ("Redo", Edit, redo-2, `Mod+Shift+Z`). Perbarui test `only_listed_commands_are_active` di Task 1 plan layout, dengan dua daftar terpisah per `cfg`.
  - `shortcuts.rs`: `Shortcut::{Save, SaveAs, Undo, Redo}` untuk `s`, `S`+shift, `z`, `z`+shift (dan `y` = Redo di non-mac).
- Perilaku:
  - Setelah `Edited` sukses: `TabAction` memperbarui `doc` pada tab (tambahkan `TabAction::Replace(DocInfo)`; halaman aktif di-clamp ke `page_count - 1`), lalu `PageCache::drop_doc`, reset `thumbs_for`, teks, pencarian, dan seleksi untuk dokumen itu, lalu `refresh`. `TabRow.dirty` diambil dari respons; judul tab diberi awalan "• " bila dirty.
  - Organize: rotate/delete memakai `Selection::pages()`. Insert membuka `rfd::FileDialog` (pdf) lalu menyisipkan **setelah** halaman pilihan terakhir (atau di akhir bila tidak ada pilihan); berkas terenkripsi → toast "Encrypted files can't be inserted yet". Extract → dialog Save (nama default `<nama> (pages).pdf`). Split → dialog pilih folder, lalu tulis `<nama> (part N).pdf`; kalau nama sudah ada, tambahkan ` 2`, ` 3`, dan seterusnya. Tidak ada yang ditimpa. Seleksi di-clear setelah delete. Tombol yang butuh pilihan nonaktif saat 0 halaman dipilih.
  - Save: dokumen yang punya path asli → `Request::Save` ke path itu. Dokumen baru dari New (`Untitled.pdf`) atau Save As → dialog Save `rfd`. Setelah sukses: `mark_saved`, perbarui Recent, toast "Saved". Gagal → toast "Couldn't save: <pesan>" dan tetap dirty.
  - Menutup tab yang dirty → `rfd::MessageDialog` dengan pilihan Save / Don't save / Cancel. Save → `Request::Save { then_close: true }`. Keluar app (`window().on_close_requested`) dengan tab dirty → dialog yang sama untuk setiap tab dirty, satu per satu. Cancel menghentikan proses keluar.
  - Undo/Redo bekerja di viewer dan Organize, untuk tab aktif.
- [ ] **Step 1: Test** di `commands.rs`: perbarui `only_listed_commands_are_active` (dua `cfg`). Di `shortcuts.rs`: `resolve("z", true, false) == Undo`, `resolve("z", true, true) == Redo`, `resolve("s", true, true) == SaveAs`. Di `tabs.rs`: `replace_clamps_page` (tab di halaman 5, Replace dengan doc 3 halaman → page 2).
- [ ] **Step 2:** → FAIL. **Step 3:** implementasikan worker, perintah, dan UI. **Step 4:** `cargo test --workspace` → PASS.
- [ ] **Step 5:** Manual desktop: pilih 3 halaman di Organize → rotate kanan → thumbnail ikut berputar; delete → jumlah halaman berkurang; Ctrl/Cmd+Z mengembalikannya; Ctrl/Cmd+S → file tersimpan, tanda • hilang, dan file terbuka benar di Preview/Acrobat; tutup tab dirty → dialog; insert `encrypted.pdf` → toast; split ke folder yang sudah berisi file bernama sama → tidak ada yang tertimpa.
- [ ] **Step 6:** Web: `trunk build` sukses; perintah edit tampil Segera.
- [ ] **Step 7:** Commit `feat(app): page editing, save, undo/redo`.

---

### Task 5: Uji terima engine

- [ ] **Step 1:** `cargo test --workspace --release` → PASS; `cargo clippy --workspace -- -D warnings` → bersih.
- [ ] **Step 2:** Jalankan seluruh Review Focus secara manual dan catat hasilnya di PR.
- [ ] **Step 3:** File hasil Save, Extract, dan Split dibuka di dua viewer lain (Preview/Acrobat/Chrome) tanpa peringatan rusak.
- [ ] **Step 4:** Commit (bila ada perbaikan) `fix(app): engine acceptance`.
