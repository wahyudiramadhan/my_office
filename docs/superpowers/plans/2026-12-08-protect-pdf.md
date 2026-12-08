# Protect a PDF — Rencana Implementasi

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Alat Protect a PDF menyimpan salinan tab aktif yang terkunci password (AES-256), lewat Save As (desktop) atau unduhan (web).

**Architecture:** `DocStore::protect` di `pdf-core` memuat byte tab dengan lopdf, mengenkripsi (V5), dan mengembalikan byte baru. Worker meneruskan `Request::Protect` → `Response::Protected` dan menulis/mengunduh hasilnya. Dialog Slint baru (`protect.slint`) mengumpulkan password dan izin; logika aplikasinya di `app/src/protect_tool.rs`.

**Tech Stack:** Rust, lopdf 0.48 (MIT), getrandom 0.4, Slint 1.19, rfd (desktop), wasm-bindgen + trunk (web).

**Spec:** `docs/superpowers/specs/2026-12-08-protect-pdf-design.md`

## Global Constraints

- Clean-room: jangan membuka kode sumber PdfCraft. Tanpa dependensi AGPL.
- UI tidak memanggil PDFium/lopdf; semua lewat `pdf-core` → worker.
- Perubahan di `app/src/app.rs`, `app/ui/main.slint`, `app/src/commands.rs` sekecil mungkin (sesi Fill & Sign mengubah file yang sama). Logika baru di `app/src/protect_tool.rs` dan `app/ui/protect.slint`.
- Password tidak boleh masuk log (`eprintln!`), settings, Recent, atau `Debug` turunan.
- Teks UI `@tr("...")` bahasa Inggris; dokumen bahasa Indonesia.
- Cargo: `CARGO_TARGET_DIR=/Users/wahyudi.ramadhan/my_office/target`, `PDFIUM_DIR=/Users/wahyudi.ramadhan/my_office/vendor/pdfium/mac-arm64` (worktree tidak punya `vendor/pdfium`). Disk sempit: jangan `cargo clean`; bila sisa < 3 GB hapus `target/*/incremental`.
- Subagen tidak menjalankan trunk dan tidak membuka GUI; pengecekan manual hanya di build web oleh controller.

## Review Focus

1. Memilih file yang sedang terbuka (termasuk file sumber) di Save As desktop → ditolak, file tidak berubah (Task 2 worker: `is_path_open`).
2. Password tidak pernah tercetak: cari `eprintln!`/`{:?}` yang menyentuh `Request::Protect` atau argumen dialog (Task 2).
3. Tab asli tidak jadi dirty dan undo tidak bertambah setelah Protect (Task 1 test `protected_needs_the_password_and_keeps_pages`).
4. Tombol Protect hanya aktif bila password tidak kosong dan sama dengan konfirmasi; Enter di field konfirmasi tidak lolos bila tidak cocok (Task 2 `protect.slint`).
5. Protect saat Home tampil / tanpa tab → toast, bukan panik (Task 2 `protect_tool.rs`).

---

### Task 1: `DocStore::protect` di pdf-core (uji coba risiko) — SELESAI

**Files:**
- Create: `crates/pdf-core/src/protect.rs`, `crates/pdf-core/tests/protect.rs`
- Modify: `crates/pdf-core/src/lib.rs` (`mod protect;`), `crates/pdf-core/Cargo.toml` (lopdf seperti branch `fill-sign` + `getrandom = "0.4"`)

**Interfaces:**
- Produces: `impl DocStore { pub fn protect(&self, id: DocId, password: Option<&str>, allow_print: bool, allow_copy: bool) -> Result<Vec<u8>, CoreError> }`

- [x] Test: terkunci + tertolak tanpa/salah password + teks utuh; edit belum tersimpan + password Unicode; izin tertulis; enkripsi ulang + hapus password file terenkripsi; owner-only; password kosong ditolak.
- [x] Implementasi V5 (AES-256), owner password acak, `/ID` acak bila tidak ada.
- [x] `cargo test -p pdf-core --test protect` lolos (6/6); `cargo clippy -p pdf-core --target wasm32-unknown-unknown` bersih.
- [x] Commit `feat(pdf-core): password-protect a document with lopdf (AES-256)`

### Task 2: Worker, perintah, dialog, desktop + web

**Files:**
- Create: `app/ui/protect.slint` (komponen `ProtectBody`), `app/src/protect_tool.rs`
- Modify: `app/src/worker.rs`, `app/src/commands.rs`, `app/src/app.rs`, `app/src/lib.rs`, `app/ui/main.slint`, `app/src/save.rs` (nama default)

**Interfaces:**
- Consumes: `DocStore::protect` (Task 1).
- Produces:
  - `Request::Protect { id: DocId, password: String, allow_print: bool, allow_copy: bool, out: PathBuf }` → `Response::Protected(Result<String /* file name */, String>)`; `panicked` → `Protected(Err(..))`.
  - `Action::Protect`; `action("tool.protect") == Some(Protect)`; tambahkan `"tool.protect"` ke daftar `only_listed_commands_are_active`.
  - `save::protected_name(doc: &Path) -> String` = `"<stem> (protected).pdf"` (stem kosong → `Document`), dengan test seperti `extract_name_uses_stem`.
  - Slint `MainWindow`: `callback protect-run(string /* password */, bool /* print */, bool /* copy */)`, `public function open-protect()`, `public function close-protect()`.

- [x] **Step 1: Test gagal dulu**: `"tool.protect"` ke `active` di `only_listed_commands_are_active`; test `protected_name` di `save.rs`. `cargo test -p my-office` → FAIL.
- [x] **Step 2: `commands.rs`** varian `Protect` + mapping; **`save.rs`** `protected_name`. Test lolos.
- [x] **Step 3: `worker.rs`**: varian di atas. Desktop: tolak bila `store.is_path_open(out)` ("That file is open in a tab — close it first"), lalu `save::atomic_write(out, &store.protect(id, Some(&password), ..))`, `Ok(nama file out)`. Web: `web::download(nama dari out, bytes)`. Tidak ada `push_recent`/`recent_put`. Tidak mencetak password.
- [x] **Step 4: `protect.slint` + `main.slint`**: `ProtectBody` kartu seperti `CombineBody` (Escape = cancel): judul `@tr("Protect a PDF")`, teks bantu `@tr("Anyone opening the copy will need this password.")`, `LineEdit` `input-type: password` placeholder `@tr("Password")` (fokus awal) dan `@tr("Confirm password")` (Enter = Protect bila valid), `CheckBox` `@tr("Allow printing")` dan `@tr("Allow copying text")` (checked), teks merah `@tr("Passwords don't match")` bila konfirmasi tidak kosong dan beda, tombol `@tr("Cancel")` dan primary `@tr("Protect")` (enabled bila valid). Di `main.slint`: import, callback + fungsi di atas, `PopupWindow` 360px terpusat seperti `combine` (`close-policy: no-auto-close`), `close-protect()` = tutup + `root.refocus()`. Isi popup dibuat ulang tiap `show()`, jadi field mulai kosong.
- [x] **Step 5: `protect_tool.rs` + `app.rs`**:
  - `pub fn open(ui, st)`: Home tampil atau tanpa tab aktif → toast `"Open a PDF first"`; else `open-protect()`.
  - `pub fn wire(ui, st)`: `on_protect_run(pw, print, copy)` → `close-protect()`; ambil `(id, path)` tab aktif; desktop: `rfd::AsyncFileDialog` save, `set_file_name(protected_name(path))`, folder dokumen bila absolut, lalu `send(Request::Protect{..})`; web: `out = PathBuf::from(protected_name(path))` langsung kirim.
  - `pub fn done(ui, res)`: toast `"Saved a password-protected copy: {name}"` / `"Couldn't protect: {e}"`.
  - `app.rs`: hanya `Protect if ui.get_engine_ready() => protect_tool::open(ui, st), Protect => {}`, `Response::Protected(r) => return protect_tool::done(ui, r)`, `protect_tool::wire(ui, &st)` di setup. `send` dibuat `pub(crate)` bila perlu.
- [x] **Step 6: Verifikasi**: `cargo test --workspace`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo clippy -p my-office -p my-office-web --target wasm32-unknown-unknown -- -D warnings`.
- [x] **Step 7: Commit** `feat(app): protect a PDF with a password on desktop and web`

### Task 3 (controller): pengecekan manual di web

- [x] `trunk serve --release` (konfigurasi "web"; port lain bila 8080 dipakai). Buka hello-3p → Protect a PDF → password beda → tombol mati + pesan; sama → Protect → unduhan `hello-3p (protected).pdf`. Buka unduhan itu di aplikasi web → gagal terbuka tanpa password. Cek byte unduhan dengan lopdf/test: password benar membuka 3 halaman.
- [x] Catat hasil di spec (bagian "Hasil penerimaan") dan commit.
