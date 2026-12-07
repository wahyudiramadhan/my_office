# Dashboard Home (Task 11a) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Layar Home ala WPS (rail modul, New, Open, Recent berkelompok + cari) untuk desktop dan web, menggantikan viewer kosong saat start.

**Architecture:** Logika murni (pengelompokan, filter, format, nama Untitled) di modul baru `app/src/home.rs` yang dites unit. UI di `app/ui/home.slint`, ditukar dengan viewer lewat properti `show-home` di `MainWindow`. PDF kosong dibuat di worker (`Request::NewBlank`). Desktop memakai `recent.rs` + `rfd`; web menyimpan bytes di IndexedDB lewat JS di `web/index.html`. Rust memanggil JS hanya untuk `put`/`open`, dan JS mengirim daftar ke Rust lewat `set_recent_web(json)`.

**Tech Stack:** Rust, Slint 1.x, pdfium-render 0.8, `rfd` (dialog native, MIT), `chrono` (waktu lokal, MIT/Apache, fitur `clock` + `wasmbind`), wasm-bindgen, IndexedDB + `crypto.subtle`.

**Spec:** `docs/superpowers/specs/2026-12-07-home-dashboard-design.md`

## Global Constraints

- Hanya dependensi non-AGPL; tambahan baru: `rfd`, `chrono` saja.
- Satu kode UI untuk desktop dan wasm32; beda platform lewat `#[cfg(target_arch = "wasm32")]` dan `web/index.html`.
- File di web tidak pernah keluar dari browser (tanpa fetch/upload).
- Teks UI ditulis `@tr("...")` dalam Bahasa Inggris (terjemahan menyusul di 11b), kecuali disebut lain.
- Warna dari `Palette` agar tema System/Light/Dark tetap jalan.
- Recent maks 10 entri (desktop `MAX_RECENT`, web sama).
- Satu dokumen terbuka sampai 11b: membuka dokumen lain menutup yang lama.
- Recent rusak/hilang tidak boleh menggagalkan start.

## Review Focus

1. **File di Recent desktop sudah dihapus/dipindah sejak daftar dibuat** → klik baris tidak crash; baris hilang dari daftar setelah gagal buka (`load_recent` sudah membuang path yang hilang dan dites; alur klik dicek manual di Task 4 Step 6).
2. **Nama file Unicode/panjang** (`Laporan Keuangan 2026 — final é.pdf`) → tampil utuh dengan elipsis, filter cari cocok tanpa beda huruf besar/kecil (Task 2 test `filter_is_case_insensitive_unicode`).
3. **IndexedDB tidak tersedia / kuota penuh** (mode privat Firefox, Safari) → file tetap terbuka; Recent web kosong; peringatan di console saja (Task 5 Step 5, manual).
4. **File sama dibuka dua kali** → satu entri, naik ke atas (desktop: test `push_recent` yang ada; web: kunci = SHA-256, Task 5 manual).
5. **Cari tanpa hasil vs Recent kosong** → dua teks kosong berbeda: "No files match" vs "No recent files" (Task 2 test `rows_empty_states`).

---

### Task 1: PDF kosong A4 lewat worker

**Files:**
- Modify: `crates/pdf-core/src/store.rs` (fungsi baru), `crates/pdf-core/src/lib.rs` (re-export)
- Modify: `app/src/worker.rs` (`Request::NewBlank`, `Response::Blank`, `handle`, `panicked`)
- Test: `crates/pdf-core/tests/open.rs`, `app/tests/worker.rs`

**Interfaces:**
- Produces: `pub fn blank_a4_pdf() -> Result<Vec<u8>, CoreError>` di pdf-core (ambil `lock()`, `pdfium().create_new_pdf()`, `pages_mut().create_page_at_end(PdfPagePaperSize::a4())`, `save_to_bytes()`; error → `CoreError::Corrupt`).
- Produces: `Request::NewBlank`, `Response::Blank(Result<Vec<u8>, CoreError>)`.

- [ ] **Step 1: Tes gagal di `crates/pdf-core/tests/open.rs`**

```rust
#[test]
fn blank_a4_pdf_opens_with_one_a4_page() {
    common::init();
    let bytes = pdf_core::blank_a4_pdf().unwrap();
    let mut s = pdf_core::DocStore::new();
    let d = s.open_bytes("Untitled.pdf", bytes, None).unwrap();
    assert_eq!(d.page_count, 1);
    assert!((d.pages[0].width_pt - 595.0).abs() < 1.0 && (d.pages[0].height_pt - 842.0).abs() < 1.0);
}
```
(Pakai helper init yang dipakai tes lain di `tests/common/mod.rs`.)

- [ ] **Step 2:** `cargo test -p pdf-core --test open blank` → FAIL (fungsi belum ada).
- [ ] **Step 3:** Implementasi `blank_a4_pdf` di `store.rs`, re-export di `lib.rs`.
- [ ] **Step 4: Tes worker di `app/tests/worker.rs`**: kirim `Request::NewBlank`, terima `Response::Blank(Ok(b))` dengan `b.starts_with(b"%PDF")`. Ikuti pola tes worker yang ada.
- [ ] **Step 5:** Tambah varian di `worker.rs` (`handle`: `Request::NewBlank => Response::Blank(pdf_core::blank_a4_pdf())`; `panicked`: `Response::Blank(Err(e()))`). Lengkapi `match` di `app.rs` `handle_response` dengan `Response::Blank(_) => {}` sementara (diisi Task 4/5).
- [ ] **Step 6:** `cargo test -p pdf-core -p my-office` → PASS.
- [ ] **Step 7:** Commit `feat(core): blank A4 PDF via worker`.

---

### Task 2: Logika Home murni (`home.rs`)

**Files:**
- Create: `app/src/home.rs`; Modify: `app/src/lib.rs` (`pub mod home;`), `app/Cargo.toml` (`chrono = { version = "0.4", default-features = false, features = ["std", "clock", "wasmbind"] }`, untuk kedua target)

**Interfaces:**
- Produces:
```rust
pub struct Entry { pub key: String, pub name: String, pub location: String, pub opened_at_ms: i64, pub size: Option<u64> }
#[derive(Debug, PartialEq)] pub enum Group { Today, Week, Month, Older }
pub fn group_of(opened_at_ms: i64, now_ms: i64, tz_offset_s: i32) -> Group   // Today = sejak 00:00 lokal; Week < 7 hari; Month < 30 hari
pub fn when_text(opened_at_ms: i64, now_ms: i64, tz_offset_s: i32) -> String  // Today → "HH:MM", lainnya "YYYY-MM-DD"
pub fn size_text(bytes: Option<u64>) -> String                              // None → "", <1024 → "N B", <1 MiB → "N KB", else "N.N MB"
pub fn filter<'a>(entries: &'a [Entry], query: &str) -> Vec<&'a Entry>        // substring, case-insensitive (to_lowercase), query kosong = semua
pub fn untitled_name(existing: &[&str]) -> String                            // "Untitled.pdf", lalu "Untitled 2.pdf", "Untitled 3.pdf", …
pub fn rows(entries: &[Entry], query: &str, now_ms: i64, tz_offset_s: i32) -> Vec<crate::RecentRow>
pub fn local_offset_s() -> i32                                               // chrono::Local::now().offset().local_minus_utc()
pub fn now_ms() -> i64                                                       // chrono::Utc::now().timestamp_millis()
```
- `RecentRow` didefinisikan di Task 3 (`home.slint`): `{ kind: int /* 0 header, 1 file, 2 empty */, key: string, name: string, location: string, when: string, size: string }`. `rows` menyisipkan header per grup yang punya isi ("Today", "Within 7 days", "Within 30 days", "Older"), urut terbaru dulu; bila hasil kosong satu baris `kind 2` dengan `name` = "No recent files" (daftar kosong) atau "No files match" (ada query).
- Karena `RecentRow` dari Slint baru ada setelah Task 3, Task 2 boleh membuat `home.slint` minimal yang hanya mengekspor struct itu (dan `main.slint` mengekspor ulang), Task 3 mengisi komponennya.

- [ ] **Step 1: Tes gagal di `home.rs`** (`#[cfg(test)]`), tz offset +7 jam (`25200`):

```rust
const H: i64 = 3_600_000; const D: i64 = 24 * H; const TZ: i32 = 25_200;
// now = 2026-12-07 10:00 WIB = 03:00 UTC
const NOW: i64 = 1_796_612_400_000;
#[test] fn groups_by_local_midnight() {
    assert_eq!(group_of(NOW - 9 * H, NOW, TZ), Group::Today);      // 01:00 WIB hari ini
    assert_eq!(group_of(NOW - 11 * H, NOW, TZ), Group::Week);      // 23:00 WIB kemarin
    assert_eq!(group_of(NOW - 8 * D, NOW, TZ), Group::Month);
    assert_eq!(group_of(NOW - 31 * D, NOW, TZ), Group::Older);
}
#[test] fn when_text_today_is_time_else_date() {
    assert_eq!(when_text(NOW - H, NOW, TZ), "09:00");
    assert_eq!(when_text(NOW - 3 * D, NOW, TZ), "2026-12-04");
}
#[test] fn size_text_units() {
    assert_eq!(size_text(None), ""); assert_eq!(size_text(Some(900)), "900 B");
    assert_eq!(size_text(Some(43_008)), "42 KB"); assert_eq!(size_text(Some(1_363_149)), "1.3 MB");
}
#[test] fn filter_is_case_insensitive_unicode() {
    let e = [entry("Laporan Keuangan 2026 — final é.pdf"), entry("kontrak.pdf")];
    assert_eq!(filter(&e, "FINAL É").len(), 1); assert_eq!(filter(&e, "").len(), 2);
}
#[test] fn untitled_name_skips_taken() {
    assert_eq!(untitled_name(&[]), "Untitled.pdf");
    assert_eq!(untitled_name(&["Untitled.pdf", "Untitled 2.pdf"]), "Untitled 3.pdf");
}
#[test] fn rows_insert_headers_in_order() { /* entri Today + Month → kinds [0,1,0,1], header names "Today","Within 30 days" */ }
#[test] fn rows_empty_states() {
    assert_eq!(rows(&[], "", NOW, TZ)[0].name, "No recent files");
    assert_eq!(rows(&[entry("a.pdf")], "zzz", NOW, TZ)[0].name, "No files match");
}
```
(`NOW` sudah dicek: 1_796_612_400_000 = 2026-12-07 03:00 UTC.)

- [ ] **Step 2:** `cargo test -p my-office home::` → FAIL.
- [ ] **Step 3:** Implementasi sesuai signature di atas.
- [ ] **Step 4:** `cargo test -p my-office home::` → PASS; `cd web && trunk build` → sukses (chrono di wasm).
- [ ] **Step 5:** Commit `feat(app): home list logic (groups, filter, untitled)`.

---

### Task 3: UI Home dan pergantian layar

**Files:**
- Create/isi: `app/ui/home.slint`; Modify: `app/ui/main.slint`, `app/ui/viewer.slint` (tombol Home di `Toolbar`)
- Test: `app/tests/smoke.rs`

**Interfaces:**
- Produces di `MainWindow`:
  - `in-out property <bool> show-home: true;`
  - `in property <[RecentRow]> recent;` `in-out property <string> recent-query;` `in property <bool> engine-ready;` `in property <string> engine-status;` (mis. "Loading PDF engine…")
  - `callback new-pdf(); callback open-clicked(); callback open-recent(string /* key */); callback recent-query-changed(string);`
  - `has-doc` = `root.page-count > 0` (properti turunan di slint).
- Layout `Home` (lihat screenshot WPS di spec): rail kiri 64px (Home aktif; PDF: aktif bila `has-doc`, klik → `show-home = false`; Docs/Sheets/Slides nonaktif bertooltip "Coming soon"), kolom kedua 240px (tombol **New** biru membuka `PopupWindow` berisi PDF / Docs / Sheets / Slides — hanya PDF aktif, tiga lainnya abu-abu dengan label "Coming soon"; tombol **Open**; label "Recent" terpilih), area utama: `LineEdit` cari di atas, judul "Recent", header kolom Name / Location / Last opened / Size, lalu `ListView` baris `RecentRow` (header tebal, baris file bisa diklik → `open-recent(key)`, empty-state teks abu-abu di tengah).
- New/Open/baris nonaktif saat `!engine-ready`, dengan `engine-status` tampil di bawah tombol.
- Toolbar viewer mendapat tombol "Home" (paling kiri, `accessible-label: "Home"`) yang menyetel `show-home = true` (diteruskan lewat callback `go-home` di `Toolbar` → `main.slint`).
- `main.slint`: `if root.show-home : Home {...}` dan viewer (`keys := FocusScope …`) `visible: !root.show-home`. Viewer tetap dibuat supaya `visible-width/height` dan state Rust tidak reset.

- [ ] **Step 1: Tes gagal di `smoke.rs`**

```rust
#[test]
fn starts_on_home_and_home_button_returns_there() {
    i_slint_backend_testing::init_no_event_loop();
    let w = my_office::MainWindow::new().unwrap();
    assert!(w.get_show_home());
    w.set_show_home(false);
    w.invoke_go_home();
    assert!(w.get_show_home());
}
#[test]
fn open_recent_reports_key() { /* set recent = 1 baris kind 1 key "k1"; on_open_recent simpan key; invoke_open_recent("k1".into()); assert key == "k1" */ }
```
(`go-home` diekspos di `MainWindow` sebagai `callback go-home <=> toolbar.go-home;` dan handler di main.slint menyetel `show-home`.) Bila `invoke_` callback forwarding tidak menjalankan handler slint, sediakan `public function go-home()` dan panggil `w.invoke_go_home()`.

- [ ] **Step 2:** `cargo test -p my-office --test smoke` → FAIL.
- [ ] **Step 3:** Implementasi `home.slint`, ubah `main.slint` dan `Toolbar`.
- [ ] **Step 4:** `cargo test -p my-office --test smoke` → PASS.
- [ ] **Step 5:** `cargo run -p my-office` → Home tampil dengan empty state "No recent files"; menu New muncul; tema light/dark terbaca. Screenshot untuk review.
- [ ] **Step 6:** Commit `feat(app): home screen UI`.

---

### Task 4: Alur desktop — Open, New, Recent, satu dokumen

**Files:**
- Modify: `app/src/app.rs`, `app/src/recent.rs`, `app/Cargo.toml` (`rfd = "0.15"` hanya target non-wasm), `app/src/lib.rs` (`run` tetap)

**Interfaces:**
- Consumes: `Request::NewBlank`/`Response::Blank` (Task 1), `home::*` (Task 2), properti/callback `MainWindow` (Task 3), `recent::{load_recent, push_recent, RecentFile}`.
- Produces di `recent.rs`: `pub fn recent_file() -> Option<PathBuf>` = `dirs::data_dir()/my-office/recent.json` (non-wasm); `pub fn to_entries(v: &[RecentFile]) -> Vec<home::Entry>` (key = path string, location = folder induk dengan `$HOME` disingkat `~`, size dari `std::fs::metadata`).
- Produces di `app.rs`: `fn refresh_recent(ui: &MainWindow, st: &AppState)` (bangun `home::rows` dari sumber platform + `ui.get_recent_query()`), `fn close_other_docs(st: &mut AppState, keep: DocId)` (untuk tiap tab lain: `tabs.apply(Close)`, `worker.send(Request::Close)`, `cache.drop_doc`, `forget_doc`).

- [ ] **Step 1: Tes gagal** di `recent.rs`: `to_entries_shortens_home_and_reads_size` — file 5 byte di folder scratch → `size == Some(5)`, `name` benar; path di bawah `$HOME` (set `HOME` ke folder scratch dalam tes) → `location` diawali `~`.
- [ ] **Step 2:** `cargo test -p my-office recent::` → FAIL; implementasi; → PASS.
- [ ] **Step 3: Sambungkan di `setup`** (desktop):
  - `ui.set_engine_ready(worker.is_some())`; bila tidak, `engine_status` = "PDF engine not found".
  - `on_open_clicked`: `slint::spawn_local` + `rfd::AsyncFileDialog::new().add_filter("PDF", &["pdf"]).pick_file()` → `Request::Open { path, password: None }`.
  - `on_new_pdf`: kirim `Request::NewBlank`; simpan di `AppState` bahwa blank diminta (`pending_blank: bool`).
  - `Response::Blank(Ok(bytes))` → `AsyncFileDialog::new().set_file_name(&home::untitled_name(&nama recent)).add_filter("PDF", &["pdf"]).save_file()`; batal → selesai; ok → `std::fs::write` lalu `Request::Open`. Gagal tulis/`Blank(Err)` → `eprintln!` (toast menyusul di 11b).
  - `on_open_recent(key)` → `Request::Open { path: key.into(), .. }`.
  - `on_recent_query_changed` → `refresh_recent`.
  - `Response::Opened(Ok(info), _)`: `close_other_docs(.., info.id)` sebelum `tabs.apply(Open)`, `push_recent(&recent_file, &info.path, home::now_ms())` (error → `eprintln!`), `ui.set_show_home(false)`, `refresh_recent`.
  - `Response::Opened(Err(..))`: `refresh_recent` (file yang hilang otomatis jatuh dari `load_recent`).
  - Shortcut `Open` (Ctrl/Cmd+O) memanggil `ui.invoke_open_clicked()` di kedua target; hapus cabang `#[cfg(wasm32)]` `pick_file_web` dari handler shortcut (web tetap memanggil `pick_file_web` lewat `on_open_clicked`, Task 5).
  - Di akhir `setup`: `refresh_recent`; bila ada `file` dari CLI, buka seperti sekarang (Home tertutup otomatis saat `Opened`).
- [ ] **Step 4:** `cargo test -p my-office` → PASS (semua tes lama tetap lulus).
- [ ] **Step 5:** Manual `cargo run -p my-office`: Open `crates/pdf-core/tests/fixtures/hello-3p.pdf` → viewer; Home → baris muncul di "Today" dengan lokasi `~/…` dan ukuran; cari "HELLO" → tersaring; New → dialog Save `Untitled.pdf` → viewer 1 halaman putih → Recent; buka file lain → dokumen lama tertutup (sidebar hanya menampilkan dokumen baru).
- [ ] **Step 6:** Manual Review Focus #1: buka file salinan, hapus file di Finder, klik barisnya di Home → tidak crash, baris hilang.
- [ ] **Step 7:** Commit `feat(app): desktop open, new PDF and recent on home`.

---

### Task 5: Alur web — IndexedDB

**Files:**
- Modify: `web/index.html` (JS IndexedDB), `web/src/lib.rs` (ekspor), `app/src/app.rs` (cabang wasm32)

**Interfaces:**
- JS di `index.html`, objek global `window.myOfficeRecent`:
  - DB `my-office`, store `recent` (`keyPath: "key"`), record `{ key, name, size, opened_at_ms, bytes }`; `key` = hex SHA-256 bytes (`crypto.subtle.digest`).
  - `put(name, bytes)`: simpan/perbarui `opened_at_ms = Date.now()`, hapus yang lebih lama dari 10 terbaru, lalu `publish()`.
  - `open(key)`: baca record, perbarui `opened_at_ms`, panggil `app.open_pdf(name, bytes)`.
  - `publish()`: kirim `JSON.stringify([{key,name,size,opened_at_ms}])` ke `app.set_recent_web(json)`.
  - Semua kegagalan IndexedDB → `console.warn` saja; `publish` dengan daftar kosong.
  - `publish()` dipanggil setelah `app.pdfium_ready()`.
- Rust (wasm32) di `app.rs`: `#[wasm_bindgen(js_namespace = myOfficeRecent)] extern "C" { #[wasm_bindgen(js_name = put)] fn recent_put(name: &str, bytes: &[u8]); #[wasm_bindgen(js_name = open)] fn recent_open(key: &str); }`.
  - `pub fn set_recent_web(json: String)`: parse ke `Vec<home::Entry>` (location "Browser"; JSON rusak → kosong), simpan di `AppState.web_recent`, `refresh_recent`.
  - `open_bytes(name, bytes)` menyimpan salinan di `AppState.pending_bytes: Option<(String, Vec<u8>)>` sebelum `Request::OpenBytes`; `Opened(Ok, path)` dengan nama sama → `recent_put(name, &bytes)`; `Opened(Err)` → buang.
  - `on_new_pdf` → `Request::NewBlank`; `Blank(Ok(bytes))` → `open_bytes(home::untitled_name(nama web_recent), bytes)`.
  - `on_open_clicked` → `pick_file_web()`; `on_open_recent(key)` → `recent_open(&key)`.
  - `engine-ready` false sampai `setup` berjalan (default properti false; `setup` menyetel true bila worker ada). Teks `engine-status` default di slint: "Loading PDF engine…".
- `web/src/lib.rs`: `#[wasm_bindgen] pub fn set_recent_web(json: String) { my_office::app::set_recent_web(json) }`.

- [ ] **Step 1: Tes gagal** di `app.rs` atau `home.rs` (berjalan di desktop): `parse_web_recent` — `pub fn parse_web_recent(json: &str) -> Vec<home::Entry>` taruh di `home.rs`; tes: JSON valid 2 item → 2 entri dengan location "Browser" dan `size` terisi; `"rusak"` → kosong.
- [ ] **Step 2:** `cargo test -p my-office home::` → FAIL; implementasi; → PASS.
- [ ] **Step 3:** Implementasi bagian Rust wasm32 dan JS.
- [ ] **Step 4:** `cd web && trunk build --release` → sukses; jalankan konfigurasi launch `web` (port 8080).
- [ ] **Step 5:** Manual di browser: sebelum PDFium siap tombol nonaktif + "Loading PDF engine…"; Open fixture → viewer; Home → baris "Today" lokasi "Browser"; reload halaman → baris masih ada, klik → terbuka; New dua kali → `Untitled.pdf`, `Untitled 2.pdf`; buka `corrupt.pdf` → tidak masuk Recent; jendela privat Firefox/Safari → app tetap jalan (Review Focus #3); console tanpa error.
- [ ] **Step 6:** Commit `feat(web): recent files in IndexedDB, new PDF on web`.

---

### Task 6: Catat pemecahan Task 11 dan uji terima

**Files:**
- Modify: `docs/superpowers/plans/2026-12-07-pdf-editor-phase1-viewer.md` (Task 11 → "11a selesai: lihat plan home-dashboard; 11b: multi-tab, password, DnD, i18n, toast", hapus Step 1 Home yang lama dari 11b), `docs/phase1-acceptance.md` (tambah cek Home desktop + web)

- [ ] **Step 1:** Edit dua dokumen di atas (Bahasa Indonesia).
- [ ] **Step 2:** `cargo test --workspace` → PASS; `cd web && trunk build --release` → sukses.
- [ ] **Step 3:** Commit `docs: split task 11, home dashboard acceptance`.
