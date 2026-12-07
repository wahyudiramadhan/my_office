# PDF Editor — Fase 1 (Fondasi + Viewer) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Aplikasi desktop full Rust (Windows + macOS) yang bisa membuka, merender, menavigasi, mencari, dan menyalin teks PDF dalam banyak tab — fitur PRD F-01 s.d. F-04 — di atas core yang nanti dipakai fase anotasi/form/edit.

**Architecture:** Workspace Cargo dua crate. `pdf-core` membungkus PDFium lewat `pdfium-render` dan tidak tahu apa-apa soal UI. `my-office` adalah aplikasi Slint: satu **render worker thread** memiliki `DocStore` (PDFium tidak thread-safe) dan menerima request lewat channel; hasil dikirim balik ke event loop Slint dengan `slint::invoke_from_event_loop`. Semua logika aplikasi (layout halaman, state tab, seleksi teks, cache, file terakhir) berupa modul Rust murni yang diuji tanpa UI; file `.slint` hanya tampilan dan callback.

**Tech Stack:** Rust stable (≥ 1.80), Slint 1.x (`slint`, `slint-build`, `std-widgets`, backend winit), `pdfium-render` 0.8.x + PDFium binary dari `bblanchon/pdfium-binaries`, `rfd` (dialog file native), `arboard` (clipboard), `sys-locale` (deteksi bahasa), `serde`/`serde_json`, `thiserror`, `cargo-packager` (installer). Dev/test: `lopdf` (generator fixture), `qpdf` CLI (fixture terenkripsi), `tempfile`, `i-slint-backend-testing`.

**Spec:** PRD — Office Suite: Modul PDF Editor (v1), https://claude.ai/artifact/7xN5uxSNKybG4hrokpBEgx (bagian "Kebutuhan fungsional" F-01–F-04, "Kebutuhan non-fungsional", "Roadmap" fase 1). Keputusan 2026-12-07: MVP desktop dulu; stack full Rust dengan UI Slint (menggantikan Tauri + React di PRD).

## Global Constraints

- Platform: Windows 10+ dan macOS 12+ (Apple Silicon dan Intel). Linux dan web di luar cakupan.
- Halaman pertama tampil < 1 detik; scroll 60 fps; file 500 halaman / 200 MB terbuka dengan RAM < 1 GB (render lazy per halaman).
- Offline penuh: tidak ada request jaringan saat runtime; file tidak pernah dikirim ke server. Tidak ada telemetri di fase 1.
- JavaScript di dalam PDF tidak pernah dijalankan.
- Format: PDF 1.4–2.0, PDF/A dibaca; XFA hanya baca.
- UI dua bahasa lewat `@tr()` Slint + bundled translations: string sumber Bahasa Inggris, terjemahan `id`; bahasa Indonesia dipakai bila locale sistem diawali `id`.
- Aksesibilitas: navigasi keyboard penuh; setiap elemen interaktif kustom punya `accessible-role` dan `accessible-label`; kontras WCAG 2.1 AA.
- Lisensi: dependensi MIT/BSD/Apache. Slint dipakai di bawah **Royalty-free License** → wajib menampilkan atribusi Slint (widget `AboutSlint`) di dialog "Tentang". Tidak boleh AGPL/GPL (MuPDF dilarang). Cek ulang syarat lisensi Slint sebelum rilis komersial.
- Shortcut: Ctrl/Cmd+O buka, Ctrl/Cmd+F cari, Ctrl/Cmd+W tutup tab, Ctrl/Cmd+= / - / 0 zoom, Ctrl/Cmd+R putar, Ctrl+Tab ganti tab, Ctrl/Cmd+C salin, PageUp/PageDown/Home/End navigasi.
- Satuan: zoom 100% = 96/72 px logis per pt PDF (`PX_PER_PT = 96.0 / 72.0`). Zoom dibatasi 25%–400%.

## Review Focus

1. **Halaman berukuran ekstrem** (mis. banner 14400 × 200 pt) → render dibatasi sisi terpanjang 8192 px, tidak OOM/crash. Test: Task 4 `render_clamps_longest_side_to_8192`.
2. **File diubah/dihapus di disk saat masih terbuka** → dokumen tetap bisa dirender (dimuat ke memori). Test: Task 3 `document_survives_source_file_deletion`, Task 4 `render_after_source_deleted_still_works`.
3. **Path dengan spasi, em-dash, dan karakter non-ASCII** (`Laporan Keuangan 2026 — final é.pdf`) → terbuka normal. Test: Task 3 `open_handles_unicode_and_spaces_in_path`.
4. **PDF terenkripsi hanya dengan owner password** → terbuka tanpa prompt. Test: Task 3 `open_owner_only_encrypted_needs_no_password`.
5. **Zoom/scroll cepat membanjiri render worker** → request untuk halaman yang sudah tidak terlihat dibuang sebelum dirender, cache tidak melewati batas memori. Test: Task 7 `queue_drops_requests_not_in_latest_wanted_set` dan `page_cache_evicts_lru_within_byte_budget`.

---

## File Structure

```
my_office/
  Cargo.toml                         workspace: crates/pdf-core, app
  scripts/fetch-pdfium.sh            unduh binary PDFium per platform (versi dipin) → vendor/pdfium/<platform>/
  .github/workflows/ci.yml           cargo test (+ perf) di macOS & Windows
  crates/pdf-core/
    src/lib.rs, error.rs, engine.rs, store.rs, render.rs, text.rs
    tests/common/mod.rs              store(), fixture(), generator lopdf
    tests/fixtures/                  PDF fixture yang di-commit
    tests/{engine,open,render,text,perf}.rs
  app/                               crate `my-office`
    Cargo.toml, build.rs             slint-build + bundled translations
    lang/id/LC_MESSAGES/my-office.po terjemahan Indonesia
    ui/main.slint                    MainWindow, TabBar, Home
    ui/viewer.slint                  DocumentView, PageItem, Toolbar, StatusBar
    ui/sidebar.slint                 Thumbnails, Outline
    ui/dialogs.slint                 PasswordDialog, Toast, About
    src/main.rs                      wiring Slint ↔ modul di bawah
    src/layout.rs                    layout halaman & zoom (murni)
    src/geometry.rs                  rotate_rect, seleksi teks (murni)
    src/tabs.rs                      state tab (murni)
    src/search_nav.rs                navigasi hasil cari (murni)
    src/shortcuts.rs                 key → action (murni)
    src/recent.rs                    file terakhir (JSON)
    src/page_cache.rs                cache LRU gambar halaman
    src/worker.rs                    render worker thread + antrean
    src/open_flow.rs                 alur buka + password
    Packager.toml                    konfigurasi cargo-packager
```

---

### Task 1: Scaffold workspace, aplikasi Slint kosong, dan CI

**Files:**
- Create: `Cargo.toml`, `.gitignore`, `crates/pdf-core/{Cargo.toml,src/lib.rs}`, `app/{Cargo.toml,build.rs,src/main.rs,ui/main.slint}`, `.github/workflows/ci.yml`
- Test: `app/tests/smoke.rs`

**Interfaces:**
- Produces: workspace (`members = ["crates/pdf-core", "app"]`, `resolver = "2"`) yang `cargo test --workspace` hijau; crate `app` bernama `my-office`; `ui/main.slint` mengekspor `component MainWindow inherits Window { title: "My Office — PDF"; min-width: 800px; min-height: 600px; }`.

- [ ] **Step 1:** `git init`; buat crate sesuai File Structure. `app/Cargo.toml`: `slint = { version = "1", features = ["backend-winit", "renderer-skia", "unstable-winit-030"] }`, build-dep `slint-build = "1"`. `build.rs`: `slint_build::compile_with_config("ui/main.slint", CompilerConfiguration::new().with_bundled_translations("lang"))`.
- [ ] **Step 2: Write the failing test** `app/tests/smoke.rs`:

```rust
#[test]
fn main_window_constructs_headless() {
    i_slint_backend_testing::init_no_event_loop();
    let w = my_office::MainWindow::new().unwrap();
    assert_eq!(w.get_title(), "My Office — PDF");
}
```
(`my-office` diberi `src/lib.rs` yang `slint::include_modules!()` dan me-re-export modul; `main.rs` tipis memanggil `my_office::run()`.)
- [ ] **Step 3:** Run `cargo test --workspace` → FAIL lalu implement sampai PASS. Run `cargo run -p my-office` → jendela kosong muncul.
- [ ] **Step 4:** `.gitignore`: `target/`, `vendor/pdfium/`. `ci.yml`: matrix `macos-14`, `windows-2022`; checkout, Rust stable, `brew install qpdf` / `choco install qpdf` (hanya bila regenerasi fixture), `bash scripts/fetch-pdfium.sh` (ditambahkan Task 2), `cargo test --workspace`.
- [ ] **Step 5:** Commit `chore: scaffold rust workspace, slint app, ci`.

---

### Task 2: Unduh PDFium dan inisialisasi engine

**Files:**
- Create: `scripts/fetch-pdfium.sh`, `crates/pdf-core/src/error.rs`, `crates/pdf-core/src/engine.rs`
- Modify: `crates/pdf-core/Cargo.toml` (`pdfium-render = { version = "0.8", features = ["thread_safe"] }`, `serde`, `thiserror`), `crates/pdf-core/src/lib.rs`
- Test: `crates/pdf-core/tests/engine.rs`, `crates/pdf-core/tests/common/mod.rs`

**Interfaces:**
- Produces:
  - `pub fn init(lib_dir: &Path) -> Result<(), CoreError>` — idempotent; panggilan gagal tidak mengunci state.
  - `pub(crate) fn pdfium() -> &'static Pdfium` (panic bila belum `init`).
  - `#[derive(Debug, Clone, thiserror::Error, serde::Serialize)] pub enum CoreError { LibraryMissing(String), NotFound(String), PasswordRequired, WrongPassword, Corrupt(String), UnknownDoc(u64), PageOutOfRange { page: u16, count: u16 }, Io(String) }`
  - `pub fn platform_dir() -> &'static str` → `"mac-arm64" | "mac-x64" | "win-x64"` dari `std::env::consts`.
  - `tests/common/mod.rs`: `pub fn lib_dir() -> PathBuf` (env `PDFIUM_DIR`, default `<workspace>/vendor/pdfium/<platform_dir()>`), `pub fn fixture(name: &str) -> PathBuf`.

- [ ] **Step 1:** `fetch-pdfium.sh`: `PDFIUM_VERSION` dipin ke rilis `bblanchon/pdfium-binaries` yang cocok dengan versi API default `pdfium-render` (cek README crate); unduh `pdfium-mac-arm64`, `pdfium-mac-x64`, `pdfium-win-x64` ke `vendor/pdfium/<platform>/`; lewati bila sudah ada.
- [ ] **Step 2: Write the failing tests**

```rust
#[test]
fn init_with_empty_dir_is_library_missing() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(pdf_core::init(dir.path()), Err(CoreError::LibraryMissing(_))));
}

#[test]
fn init_is_idempotent_with_real_library() {
    pdf_core::init(&common::lib_dir()).unwrap();
    pdf_core::init(&common::lib_dir()).unwrap();
}
```

- [ ] **Step 3:** Run `cargo test -p pdf-core --test engine` → FAIL.
- [ ] **Step 4:** Implement dengan `static PDFIUM: OnceLock<Pdfium>`; bind via `Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(lib_dir))`; error → `LibraryMissing(path)`. Tidak pernah memanggil API form-fill JavaScript.
- [ ] **Step 5:** Run `bash scripts/fetch-pdfium.sh && cargo test -p pdf-core --test engine` → PASS.
- [ ] **Step 6:** Commit `feat(core): pdfium fetch script and engine init`.

---

### Task 3: Fixture PDF dan DocStore (buka/tutup)

**Files:**
- Create: `crates/pdf-core/src/store.rs`, `crates/pdf-core/tests/open.rs`, `crates/pdf-core/tests/fixtures/*`
- Modify: `crates/pdf-core/tests/common/mod.rs` (generator), `crates/pdf-core/Cargo.toml` (dev-deps `lopdf`, `tempfile`)

**Interfaces:**
- Consumes: `init`, `CoreError` (Task 2).
- Produces:
  - `#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)] pub struct DocId(pub u64);`
  - `#[derive(Clone, Copy, Debug, PartialEq)] pub struct PageSize { pub width_pt: f32, pub height_pt: f32 }`
  - `#[derive(Clone, Debug)] pub struct DocInfo { pub id: DocId, pub path: PathBuf /* canonical */, pub title: Option<String>, pub page_count: u16, pub pages: Vec<PageSize> }`
  - `pub struct DocStore` dengan `new() -> Self`, `open(&mut self, path: &Path, password: Option<&str>) -> Result<DocInfo, CoreError>`, `close(&mut self, id: DocId) -> Result<(), CoreError>`, `info(&self, id: DocId) -> Result<&DocInfo, CoreError>`.
  - `common::store() -> DocStore`; `common::write_text_pdf(path, pages: &[(f32, f32, &str)])` (ukuran pt + teks di y = tinggi − 82 pt, x = 72 pt, Helvetica 24); `#[test] #[ignore] fn regenerate_fixtures()`.

Fixture (di-commit, dibuat oleh `regenerate_fixtures` + `qpdf`):
| File | Isi |
| --- | --- |
| `hello-3p.pdf` | 3 halaman: 595×842 "Halo Dunia halaman 1", 842×595 "Halo Dunia halaman 2", 595×842 "Halo Dunia halaman 3"; Info Title "Contoh Tiga Halaman" |
| `outline.pdf` | sama dengan hello-3p + outline: "Bab 1"→hal 0, "Bab 2"→hal 1 dengan anak "Bab 2.1"→hal 2 |
| `scan-1p.pdf` | 1 halaman 595×842 berisi gambar abu-abu 200×200, tanpa teks |
| `encrypted.pdf` | `qpdf --encrypt rahasia rahasia 256 -- hello-3p.pdf encrypted.pdf` |
| `owner-only.pdf` | `qpdf --encrypt "" pemilik 256 -- hello-3p.pdf owner-only.pdf` |
| `corrupt.pdf` | 200 byte pertama `hello-3p.pdf` |
| `not-pdf.txt` | teks "bukan pdf" |

- [ ] **Step 1:** Tulis generator dan `regenerate_fixtures`; jalankan `cargo test -p pdf-core --test open regenerate_fixtures -- --ignored` lalu perintah `qpdf` di tabel; commit fixture.
- [ ] **Step 2: Write the failing tests** (`tests/open.rs`)

```rust
#[test] fn open_reports_title_page_count_and_mixed_sizes() {
    let info = common::store().open(&fixture("hello-3p.pdf"), None).unwrap();
    assert_eq!(info.page_count, 3);
    assert_eq!(info.title.as_deref(), Some("Contoh Tiga Halaman"));
    assert!((info.pages[0].width_pt - 595.0).abs() < 1.0 && (info.pages[1].width_pt - 842.0).abs() < 1.0);
}
#[test] fn open_missing_file_is_not_found()                   // → Err(NotFound(_))
#[test] fn open_encrypted_without_password_requires_password() // None → Err(PasswordRequired)
#[test] fn open_encrypted_with_wrong_password()               // Some("salah") → Err(WrongPassword)
#[test] fn open_encrypted_with_right_password()               // Some("rahasia") → page_count 3
#[test] fn open_owner_only_encrypted_needs_no_password()      // None → page_count 3
#[test] fn open_corrupt_and_non_pdf_are_corrupt()             // corrupt.pdf, not-pdf.txt → Err(Corrupt(_)), tanpa panic
#[test] fn open_handles_unicode_and_spaces_in_path()          // salin ke tempdir/"Laporan Keuangan 2026 — final é.pdf" → Ok
#[test] fn opening_same_file_twice_returns_same_id()          // via path relatif & absolut → id sama
#[test] fn distinct_files_get_distinct_ids()
#[test] fn close_then_info_is_unknown_doc()                   // → Err(UnknownDoc(id.0))
#[test] fn document_survives_source_file_deletion()           // salin ke tempdir, open, hapus file, info(id) Ok
```

- [ ] **Step 3:** Run `cargo test -p pdf-core --test open` → FAIL.
- [ ] **Step 4:** Implement: `std::fs::read` → `pdfium().load_pdf_from_byte_vec(bytes, password)` (file di memori — Review Focus 2); `fs::canonicalize` + `HashMap<PathBuf, DocId>` untuk dedupe; id dari counter `u64` mulai 1. Error: `io::ErrorKind::NotFound` → `NotFound`; error password PDFium → `PasswordRequired` bila `password.is_none()`, selain itu `WrongPassword`; error PDFium lain → `Corrupt(msg)`.
- [ ] **Step 5:** Run `cargo test -p pdf-core --test open` → PASS.
- [ ] **Step 6:** Commit `feat(core): doc store with open/close, fixtures`.

---

### Task 4: Render halaman ke RGBA

**Files:**
- Create: `crates/pdf-core/src/render.rs`, `crates/pdf-core/tests/render.rs`

**Interfaces:**
- Consumes: `DocStore`, `DocId` (Task 3).
- Produces:
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)] pub enum Rotation { R0, R90, R180, R270 }` dengan `fn next(self) -> Rotation` dan `fn degrees(self) -> u16`.
  - `pub const MAX_RENDER_SIDE_PX: u32 = 8192; pub const MIN_SCALE: f32 = 0.05; pub const MAX_SCALE: f32 = 8.0;`
  - `pub struct RenderedPage { pub width: u32, pub height: u32, pub rgba: Vec<u8> /* premultiplied tidak perlu; latar putih opak */ }`
  - `impl DocStore { pub fn render_page(&self, id: DocId, page: u16, scale: f32, rotation: Rotation) -> Result<RenderedPage, CoreError> }` — `scale` = piksel fisik per pt.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn render_size_follows_points_times_scale()     // hal 0: scale 1 → 595×842 (±1); scale 2 → 1190×1684 (±2); rgba.len() == w*h*4
#[test] fn render_rotation_90_swaps_dimensions()        // hal 0, R90 → ±842×595
#[test] fn render_mixed_page_uses_its_own_size()         // hal 1 → ±842×595
#[test] fn render_out_of_range_page_errors()             // page 3 → Err(PageOutOfRange{page:3,count:3})
#[test] fn render_clamps_longest_side_to_8192()          // banner 14400×200 pt, scale 8 → max(w,h) == 8192, aspek ±1px
#[test] fn render_clamps_tiny_scale()                    // scale 0.0 → sama dengan MIN_SCALE, w,h ≥ 1
#[test] fn render_text_page_is_not_blank()               // ada piksel dengan R < 128
#[test] fn render_after_source_deleted_still_works()
```

- [ ] **Step 2:** Run `cargo test -p pdf-core --test render` → FAIL.
- [ ] **Step 3:** Implement: clamp scale ke `[MIN_SCALE, MAX_SCALE]`, turunkan lagi bila sisi terpanjang > 8192; `PdfRenderConfig::new().set_target_width(..).set_maximum_height(..).rotate(..).render_form_data(true)`; latar putih; ambil `bitmap.as_rgba_bytes()`.
- [ ] **Step 4:** Run → PASS.
- [ ] **Step 5:** Commit `feat(core): render page to rgba with scale, rotation, clamping`.

---

### Task 5: Outline, text layer, dan pencarian

**Files:**
- Create: `crates/pdf-core/src/text.rs`, `crates/pdf-core/tests/text.rs`, `crates/pdf-core/tests/perf.rs`

**Interfaces:**
- Consumes: `DocStore` (Task 3).
- Produces:
  - `#[derive(Clone, Copy, Debug, PartialEq)] pub struct RectPt { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }` — pt, **origin kiri-atas halaman tanpa rotasi**.
  - `pub struct OutlineItem { pub title: String, pub page: Option<u16>, pub children: Vec<OutlineItem> }`
  - `#[derive(Clone)] pub struct TextRun { pub text: String, pub rect: RectPt }`
  - `pub struct SearchHit { pub page: u16, pub rects: Vec<RectPt> }`; `pub struct SearchResult { pub hits: Vec<SearchHit>, pub truncated: bool }`; `pub const MAX_SEARCH_HITS: usize = 1000;`
  - `impl DocStore { pub fn outline(&self, id) -> Result<Vec<OutlineItem>, CoreError>; pub fn text_layer(&self, id, page: u16) -> Result<Vec<TextRun>, CoreError>; pub fn search(&self, id, query: &str) -> Result<SearchResult, CoreError> }` — tidak peka huruf besar/kecil, urut halaman lalu posisi; `TextRun` urut sesuai urutan baca PDFium.

- [ ] **Step 1: Write the failing tests** (`tests/text.rs`)

```rust
#[test] fn outline_returns_nested_items_with_targets()
    // outline.pdf → [Bab 1→Some(0), Bab 2→Some(1) [Bab 2.1→Some(2)]]; hello-3p.pdf → []
#[test] fn text_layer_joins_to_page_text_in_top_left_coords()
    // hal 0: gabungan run mengandung "Halo Dunia halaman 1"; run pertama rect.y ∈ [50, 90], rect.x ≈ 72 ±2
#[test] fn search_is_case_insensitive_and_hits_every_page()
    // "HALAMAN" → 3 hit, page 0,1,2, truncated=false, tiap hit ≥1 rect
#[test] fn search_without_match_or_blank_query_is_empty()   // "tidakada", "", "   " → kosong
#[test] fn image_only_page_has_empty_text_layer_and_no_hits() // scan-1p.pdf
```

`tests/perf.rs` (`#[ignore]`, CI: `cargo test --release -p pdf-core --test perf -- --ignored`):

```rust
#[test] #[ignore] fn big_document_meets_budgets() {
    // generate 600 halaman, tiap halaman "halaman N halaman"
    // open < 1000 ms; render hal 0 scale 2.0 < 500 ms;
    // search("halaman") → hits.len() == 1000 && truncated
}
```

- [ ] **Step 2:** Run `cargo test -p pdf-core --test text` → FAIL.
- [ ] **Step 3:** Implement: outline lewat `document.bookmarks()` (rekursif; tanpa tujuan → `page: None`); text layer dari `page.text()?.segments()` (y = `height_pt - top`); search `page.text()?.search(query, &PdfSearchOptions::new())`, query kosong setelah `trim()` → kosong, berhenti di `MAX_SEARCH_HITS`.
- [ ] **Step 4:** Run text + perf → PASS. Tambah langkah perf ke `ci.yml`.
- [ ] **Step 5:** Commit `feat(core): outline, text layer, search`.

---

### Task 6: Geometri viewer — layout, zoom, rotasi rect, seleksi teks

**Files:**
- Create: `app/src/layout.rs`, `app/src/geometry.rs` (unit test di modul yang sama)

**Interfaces:**
- Consumes: `PageSize`, `Rotation`, `RectPt`, `TextRun` (pdf-core).
- Produces:
  - `layout.rs`: `pub const PX_PER_PT: f32 = 96.0 / 72.0; pub const PAGE_GAP: f32 = 16.0; pub const MIN_ZOOM: f32 = 0.25; pub const MAX_ZOOM: f32 = 4.0; pub const ZOOM_STEPS: [f32; 9] = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0];`
  - `#[derive(Clone, Copy, Debug, PartialEq)] pub enum ViewMode { Single, Continuous, TwoPage }`; `pub enum Fit { None, Width, Page }`
  - `#[derive(Clone, Copy, Debug, PartialEq)] pub struct Placed { pub index: u16, pub x: f32, pub y: f32, pub w: f32, pub h: f32 }` (px logis)
  - `pub struct Layout { pub placed: Vec<Placed>, pub content_w: f32, pub content_h: f32 }`
  - `pub fn compute_layout(pages: &[PageSize], mode: ViewMode, zoom: f32, rot: Rotation, current: u16) -> Layout`
  - `pub fn visible_pages(l: &Layout, scroll_y: f32, viewport_h: f32, overscan: usize) -> Vec<u16>`
  - `pub fn dominant_page(l: &Layout, scroll_y: f32, viewport_h: f32) -> u16` (area terlihat terbesar)
  - `pub fn fit_zoom(pages: &[PageSize], mode: ViewMode, rot: Rotation, fit: Fit, viewport_w: f32, viewport_h: f32) -> f32`
  - `pub fn render_scale(zoom: f32, scale_factor: f32) -> f32` (= `zoom * PX_PER_PT * scale_factor` dibulatkan ke atas ke kelipatan 0.25)
  - `pub fn next_zoom(zoom: f32, dir: i8) -> f32`
  - `geometry.rs`: `pub fn rotate_rect(r: RectPt, page: PageSize, rot: Rotation) -> RectPt`; `pub fn run_at(runs: &[TextRun], p: (f32, f32)) -> Option<usize>` (run terdekat dalam 4 pt); `pub fn selected_text(runs: &[TextRun], a: usize, b: usize) -> String` (run `min..=max`, digabung; spasi di antara run bila jarak horizontal > 1 pt, `\n` bila baris berganti).

- [ ] **Step 1: Write the failing tests**

```rust
// layout — a4 = PageSize{595,842}, zoom 1, R0
#[test] fn continuous_stacks_pages_with_gap()     // placed[0].y == 16, h == 842*PX_PER_PT; placed[1].y == 16 + h + 16
#[test] fn rotation_90_swaps_w_and_h()
#[test] fn two_page_places_pairs_side_by_side_centred() // 0|1 baris 1, 2|3 baris 2, jumlah lebar + gap terpusat di content_w
#[test] fn single_places_only_current_page()
#[test] fn mixed_widths_centre_on_widest_page()
#[test] fn visible_pages_includes_overscan_and_clamps()
#[test] fn dominant_page_is_largest_visible_area()
#[test] fn fit_width_is_viewport_minus_gaps_over_widest_px() // (vw - 32) / (842*PX_PER_PT) bila ada halaman landscape
#[test] fn render_scale_rounds_up_to_quarter()   // render_scale(1.0, 2.0) == 2.75
#[test] fn next_zoom_steps_and_clamps()          // next_zoom(1.0, 1) == 1.25; next_zoom(4.0, 1) == 4.0; next_zoom(1.1, -1) == 1.0
// geometry
#[test] fn rotate_rect_90_on_a4()               // (x,y,w,h) → (842 - y - h, x, h, w); 4×90 kembali ke asal; R0 identitas
#[test] fn selected_text_spans_runs_in_order_with_spaces_and_newlines()
#[test] fn run_at_returns_none_far_from_text()
```

- [ ] **Step 2:** Run `cargo test -p my-office --lib` → FAIL. **Step 3:** Implement. **Step 4:** Run → PASS.
- [ ] **Step 5:** Commit `feat(app): viewer layout and text geometry`.

---

### Task 7: State aplikasi — tab, navigasi cari, shortcut, file terakhir, cache, antrean render

**Files:**
- Create: `app/src/tabs.rs`, `app/src/search_nav.rs`, `app/src/shortcuts.rs`, `app/src/recent.rs`, `app/src/page_cache.rs`, `app/src/worker.rs`, `app/src/open_flow.rs`; test integrasi `app/tests/worker.rs`

**Interfaces:**
- Consumes: Task 2–6.
- Produces:
  - `tabs.rs`: `pub struct Tab { pub doc: DocInfo, pub zoom: f32, pub fit: Fit, pub rotation: Rotation, pub mode: ViewMode, pub page: u16 }` (default baru: zoom 1, `Fit::Width`, R0, `Continuous`, page 0); `pub struct Tabs { pub tabs: Vec<Tab>, pub active: Option<DocId> }`; `pub enum TabAction { Open(DocInfo), Close(DocId), Activate(DocId), SetZoom(f32), SetFit(Fit), Rotate, SetMode(ViewMode), SetPage(u16), NextTab }`; `impl Tabs { pub fn apply(&mut self, a: TabAction) -> Option<DocId> /* id yang harus ditutup di worker, bila ada */; pub fn active_tab(&self) -> Option<&Tab> }`.
  - `search_nav.rs`: `pub struct SearchNav { pub query: String, pub result: Option<SearchResult>, pub current: usize }` dengan `set_result`, `next`, `prev` (wrap), `current_hit(&self) -> Option<(u16, RectPt)>` (indeks rata atas semua rect).
  - `shortcuts.rs`: `pub enum Shortcut { Open, Find, CloseTab, NextTab, ZoomIn, ZoomOut, ZoomReset, PageNext, PagePrev, PageFirst, PageLast, Rotate, Copy }`; `pub fn resolve(key: &str, ctrl_or_meta: bool, shift: bool) -> Option<Shortcut>` (`key` = teks dari `KeyEvent.text` Slint; konstanta `Key.PageUp` dll. dipetakan di `.slint` ke string yang sama).
  - `recent.rs`: `#[derive(Serialize, Deserialize, Clone)] pub struct RecentFile { pub path: PathBuf, pub name: String, pub opened_at_ms: i64 }`; `pub const MAX_RECENT: usize = 10; pub fn load_recent(file: &Path) -> Vec<RecentFile>; pub fn push_recent(file: &Path, path: &Path, now_ms: i64) -> io::Result<()>` (tulis `<file>.tmp` lalu rename). Lokasi: `dirs::data_dir()/my-office/recent.json` (`dirs` MIT/Apache).
  - `page_cache.rs`: `#[derive(Hash, Eq, PartialEq, Clone, Copy)] pub struct PageKey { pub doc: DocId, pub page: u16, pub scale_q: u16 /* scale*4 */, pub rot: Rotation }`; `pub struct PageCache` dengan `new(budget_bytes: usize)`, `get(&mut self, k: &PageKey) -> Option<Arc<RenderedPage>>`, `put(&mut self, k: PageKey, p: Arc<RenderedPage>)`, `drop_doc(&mut self, doc: DocId)`. Budget default 256 MiB.
  - `worker.rs`: `pub enum Request { Open { path: PathBuf, password: Option<String> }, Close(DocId), Render(PageKey), Outline(DocId), TextLayer(DocId, u16), Search(DocId, String) }`; `pub enum Response { Opened(Result<DocInfo, CoreError>, PathBuf), Rendered(PageKey, Result<Arc<RenderedPage>, CoreError>), Outline(DocId, Result<Vec<OutlineItem>, CoreError>), TextLayer(DocId, u16, Result<Arc<Vec<TextRun>>, CoreError>), Searched(DocId, String, Result<SearchResult, CoreError>) }`; `pub struct Worker` dengan `spawn(lib_dir: PathBuf, sink: impl Fn(Response) + Send + 'static) -> Result<Worker, CoreError>`, `send(&self, r: Request)`, `set_wanted(&self, keys: HashSet<PageKey>)` — request `Render` yang kuncinya tidak ada di set `wanted` terbaru dibuang saat diambil dari antrean (Review Focus 5). Fungsi murni antrean: `pub fn take_next(queue: &mut VecDeque<Request>, wanted: &HashSet<PageKey>) -> Option<Request>`.
  - `open_flow.rs`: `pub enum OpenOutcome { Opened(DocInfo), Failed(CoreError), Cancelled }`; `pub fn next_step(result: Result<DocInfo, CoreError>, had_password: bool) -> OpenStep` dengan `pub enum OpenStep { Done(DocInfo), AskPassword { wrong: bool }, Fail(CoreError) }`.

- [ ] **Step 1: Write the failing tests**

```rust
// tabs
#[test] fn open_adds_and_activates_and_reopen_only_activates()
#[test] fn close_active_selects_right_then_left_then_none_and_returns_closed_id()
#[test] fn set_zoom_clamps_and_sets_fit_none()
#[test] fn rotate_cycles_four_steps()
#[test] fn set_page_clamps_to_page_count()
#[test] fn next_tab_wraps()
// search_nav
#[test] fn next_prev_wrap_over_flattened_rects_and_new_result_resets()
// shortcuts
#[test] fn ctrl_combos_map_and_unknown_is_none()
// recent
#[test] fn push_recent_moves_existing_to_front_and_caps_at_10()
#[test] fn load_recent_from_missing_or_corrupt_file_is_empty()
#[test] fn load_recent_drops_files_that_no_longer_exist()
#[test] fn push_recent_leaves_no_tmp_file()
// page_cache
#[test] fn page_cache_evicts_lru_within_byte_budget()   // budget 3 halaman; put 4 → yang paling lama tidak dipakai hilang; total ≤ budget
#[test] fn drop_doc_removes_only_that_doc()
// worker queue
#[test] fn queue_drops_requests_not_in_latest_wanted_set() // Render(k1),Render(k2),Search → wanted={k2} → urutan keluar: Render(k2), Search
// open_flow
#[test] fn password_required_then_wrong_then_done()       // (Err(PasswordRequired),false)→AskPassword{wrong:false}; (Err(WrongPassword),true)→AskPassword{wrong:true}; Ok→Done
#[test] fn corrupt_and_not_found_fail_without_password()
```

`app/tests/worker.rs`:
```rust
#[test] fn worker_opens_renders_and_reports_errors_via_sink() {
    // spawn dengan channel sebagai sink; Open hello-3p → Opened(Ok, page_count 3);
    // set_wanted({k hal 0}) + Render(k) → Rendered(k, Ok(w>0)); Open corrupt.pdf → Opened(Err(Corrupt))
}
```

- [ ] **Step 2:** Run `cargo test -p my-office` → FAIL. **Step 3:** Implement. Worker: satu `std::thread`, `Mutex<VecDeque<Request>>` + `Condvar`, `wanted` di `Mutex<HashSet<PageKey>>`; panic di dalam handler ditangkap (`catch_unwind`) dan dilaporkan sebagai `CoreError::Corrupt`. **Step 4:** Run → PASS.
- [ ] **Step 5:** Commit `feat(app): app state, page cache, render worker`.

---

### Task 8: Viewer UI — kanvas, render lazy, toolbar, status bar

**Files:**
- Create: `app/ui/viewer.slint`
- Modify: `app/ui/main.slint`, `app/src/lib.rs` (wiring), `app/tests/smoke.rs`

**Interfaces:**
- Consumes: Task 6–7.
- Produces (Slint ↔ Rust):
  - `export struct PageItem { index: int, x: length, y: length, w: length, h: length, image: image, loaded: bool }`
  - `DocumentView`: properti `in property <[PageItem]> pages; in property <length> content-width; in property <length> content-height; in-out property <length> scroll-y;` callback `viewport-changed(length /*scroll-y*/, length /*w*/, length /*h*/)`.
  - `Toolbar`: callback `zoom-in()`, `zoom-out()`, `zoom-set(string /* "1.25" | "width" | "page" */)`, `rotate()`, `mode-set(string /* "single"|"continuous"|"two-page" */)`.
  - `StatusBar`: `in property <int> page; in property <int> page-count; in property <int> zoom-percent;` callback `goto-page(int)`.
  - Rust: `fn refresh_view(ui: &MainWindow, state: &AppState)` — hitung `compute_layout` + `visible_pages(.., overscan 2)`, bangun model `PageItem` hanya untuk halaman terlihat (gambar dari `PageCache` bila ada, selain itu `loaded: false` dan kirim `Render`), panggil `worker.set_wanted`.

- [ ] **Step 1: Write the failing test** (tambahkan di `smoke.rs`): set `pages` berisi 2 `PageItem` dan `content-height` 2000px pada MainWindow headless; panggil `invoke_viewport_changed`; assert callback Rust menerima nilai dan tidak panic.
- [ ] **Step 2:** Run → FAIL. **Step 3:** Implement:
  - `Flickable` dengan `viewport-height: content-height`; halaman diposisikan absolut; `loaded: false` → kotak putih + border abu-abu berukuran sama (tanpa layout shift).
  - `Rendered` → `SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice` → `Image::from_rgba8`, simpan di cache, `refresh_view` lewat `invoke_from_event_loop`.
  - Perubahan zoom di-debounce 150 ms (`slint::Timer`) sebelum render ulang; selama itu gambar lama di-stretch (`image-fit: fill`).
  - Zoom mempertahankan titik tengah viewport; `Fit::Width/Page` dihitung ulang saat ukuran jendela berubah.
  - Toolbar memakai `std-widgets` (`Button`, `ComboBox`); semua tombol ikon punya `accessible-label: @tr("Zoom in")` dll.
  - StatusBar: `LineEdit` nomor halaman (Enter → lompat, di-clamp), `@tr("of {}", page-count)`, zoom %.
  - Halaman aktif = `dominant_page` saat scroll.
- [ ] **Step 4:** `cargo test -p my-office` → PASS. Manual (`cargo run -p my-office -- crates/pdf-core/tests/fixtures/hello-3p.pdf`, argumen CLI membuka file): halaman 2 landscape benar; zoom 25%–400% tajam di layar Retina; putar 4×; tiga mode; PageDown/Home/End.
- [ ] **Step 5:** Commit `feat(app): document viewer with lazy rendering`.

---

### Task 9: Sidebar — thumbnail dan outline

**Files:**
- Create: `app/ui/sidebar.slint`
- Modify: `app/ui/main.slint`, `app/src/lib.rs`

**Interfaces:**
- Consumes: `PageCache`, `Worker` (`Render`, `Outline`), `PageKey`, `render_scale` (Task 6–8).
- Produces: `export struct ThumbItem { index: int, image: image, loaded: bool, active: bool }`; `export struct OutlineRow { title: string, page: int /* -1 = tanpa tujuan */, depth: int, has-children: bool, expanded: bool }`; `Sidebar` dengan `in property <[ThumbItem]> thumbs; in property <[OutlineRow]> outline;` callback `navigate(int)`, `toggle-outline(int /*row*/)`; Rust `fn flatten_outline(items: &[OutlineItem], expanded: &HashSet<Vec<usize>>) -> Vec<OutlineRow>` (unit test: anak tersembunyi saat induk tertutup).

- [ ] **Step 1:** Write test `flatten_outline_hides_children_of_collapsed_nodes`; run → FAIL; implement → PASS.
- [ ] **Step 2:** Thumbnail: `ListView` (virtual), lebar 120 px, scale tetap per dokumen (`render_scale(120 / (widest_pt * PX_PER_PT), scale_factor)`) supaya cache kena; hanya baris terlihat yang meminta render; halaman aktif diberi border aksen dan di-scroll ke tampilan; klik/Enter → `navigate`.
- [ ] **Step 3:** Outline: baris dengan indentasi `depth`, `accessible-role: list-item`, panah kiri/kanan buka-tutup, Enter navigasi; panel disembunyikan bila outline kosong.
- [ ] **Step 4:** Manual: `outline.pdf` → "Bab 2.1" lompat ke halaman 3; file 600 halaman dari perf test → thumbnail halus, RAM < 1 GB (Activity Monitor / Task Manager).
- [ ] **Step 5:** Commit `feat(app): thumbnail and outline sidebar`.

---

### Task 10: Seleksi & salin teks, pencarian dengan highlight

**Files:**
- Modify: `app/ui/viewer.slint`, `app/src/lib.rs`, `app/Cargo.toml` (`arboard`)

**Interfaces:**
- Consumes: `rotate_rect`, `run_at`, `selected_text` (Task 6), `SearchNav` (Task 7), `Worker` `TextLayer`/`Search`.
- Produces: `export struct HighlightRect { page: int, x: length, y: length, w: length, h: length, kind: int /* 0 hit, 1 hit aktif, 2 seleksi */ }`; `DocumentView` tambahan `in property <[HighlightRect]> highlights;` callback `pointer-down(int /*page*/, length, length)`, `pointer-move(int, length, length)`, `pointer-up()`; `SearchBar` dengan `in-out property <string> query; in property <string> status;` callback `query-changed(string)`, `next()`, `prev()`, `close()`.

- [ ] **Step 1:** Text layer diambil per halaman saat masuk `visible_pages`, disimpan `HashMap<(DocId,u16), Arc<Vec<TextRun>>>`. Koordinat pointer → pt halaman tanpa rotasi (kebalikan `rotate_rect`; tambah test `unrotate_point_inverts_rotate_rect` di `geometry.rs`, run FAIL → implement → PASS).
- [ ] **Step 2:** Seleksi: drag di satu halaman → `run_at` awal/akhir → highlight `kind 2` per run terpilih; Ctrl/Cmd+C → `selected_text` → `arboard::Clipboard::set_text`; kursor `text` di atas run. Seleksi lintas halaman di luar cakupan fase 1.
- [ ] **Step 3:** SearchBar (Ctrl/Cmd+F): debounce 250 ms → `Search`; status `@tr("{} results")`, `truncated` → "1000+"; Enter / Shift+Enter → next/prev → scroll ke `current_hit`; semua hit di halaman terlihat `kind 0` (kuning 35%), aktif `kind 1` (oranye). Dokumen tanpa teks di halaman mana pun + 0 hasil → status `@tr("This document has no searchable text")`.
- [ ] **Step 4:** Manual: seleksi "Dunia halaman" di halaman landscape lalu tempel → teks sama; cari "halaman" → 3 hasil, navigasi berputar; rotasi 90° → highlight tetap pas; `scan-1p.pdf` → pesan tanpa teks.
- [ ] **Step 5:** Commit `feat(app): text selection, copy, search highlighting`.

---

### Task 11: Home screen, buka file, drag-and-drop, multi-tab, password, error, i18n

> **Dipecah.** **11a (Home dashboard) selesai**: lihat `docs/superpowers/plans/2026-12-07-home-dashboard.md` (spec: `docs/superpowers/specs/2026-12-07-home-dashboard-design.md`). **11b** (di bawah) mengerjakan sisanya: multi-tab (menggantikan aturan "satu dokumen saja" dari 11a), dialog password, drag-and-drop, i18n (termasuk menerjemahkan string `@tr` baru di Home), dan toast untuk error. Step Home yang lama sudah dihapus dari 11b.

**Files:**
- Create: `app/ui/dialogs.slint`, `app/lang/id/LC_MESSAGES/my-office.po`
- Modify: `app/ui/main.slint`, `app/src/lib.rs`, `app/Cargo.toml` (`rfd`, `sys-locale`, `dirs`)

**Interfaces:**
- Consumes: semua sebelumnya.
- Produces (`open-clicked()`, `open-recent(int)`, `recent` sudah ada dari 11a): `MainWindow` dengan `in property <[TabRow]> tabs; in property <int> active-tab;` callback `activate-tab(int)`, `close-tab(int)`, `password-submitted(string)`, `password-cancelled()`; `PasswordDialog` (`in property <string> file-name; in property <bool> wrong;`); `Toast` (`in property <string> message;` hilang setelah 4 dtk).

- [ ] **Step 1:** Drag-and-drop: `slint::winit_030::WinitWindowAccessor::on_winit_window_event` menangkap `WindowEvent::DroppedFile(path)`; non-`.pdf` → toast; beberapa file → tab masing-masing. Argumen CLI dan file yang dibuka OS lewat "Open with" juga lewat jalur yang sama.
- [x] **Step 2:** ~~TabBar~~ — dipindah ke `docs/superpowers/plans/2026-12-07-editor-layout.md` Task 4 (bar atas + multi-tab). Toast juga dibuat di plan itu (Task 3, `MainWindow.show-toast(string)`); 11b memakainya untuk error.
- [ ] **Step 3:** Password: `open_flow::next_step` mengatur dialog; `LineEdit { input-type: password; }` fokus otomatis; Esc = batal; password tidak disimpan. Error lain → toast per varian `CoreError`.
- [ ] **Step 4:** i18n: semua teks UI `@tr("...")` dalam Bahasa Inggris; isi `my-office.po` (bahasa Indonesia) untuk semuanya; saat start `slint::select_bundled_translation("id")` bila `sys_locale::get_locale()` diawali `id`. Dialog "Tentang" berisi versi + `AboutSlint`.
- [ ] **Step 5:** `cargo test -p my-office` → PASS. Manual: buka lewat dialog; drop 3 file sekaligus termasuk `not-pdf.txt`; `encrypted.pdf` (salah lalu benar); `owner-only.pdf` (tanpa prompt); `corrupt.pdf` (toast); file `Laporan Keuangan 2026 — final é.pdf`; buka file sama 2× → 1 tab; seluruh app bisa dipakai hanya dengan keyboard; locale `id` dan `en` keduanya lengkap.
- [ ] **Step 6:** Commit `feat(app): open flows, tabs, password, i18n`.

---

### Task 12: Installer dan uji terima fase 1

**Files:**
- Create: `app/Packager.toml`, `docs/phase1-acceptance.md`
- Modify: `.github/workflows/ci.yml` (job `bundle` manual-trigger, unggah installer sebagai artifact)

- [ ] **Step 1:** `cargo-packager`: macOS `.dmg` (universal: build `aarch64` + `x86_64` lalu `lipo`), Windows `.msi`; `resources` menyertakan `vendor/pdfium/<platform>/*`; app mencari PDFium di folder resource saat start (macOS `Contents/Resources`, Windows di samping `.exe`); gagal → dialog error lalu keluar. Asosiasi file `.pdf` didaftarkan di installer.
- [ ] **Step 2:** Pasang installer di mesin tanpa toolchain Rust → app jalan dan membuka PDF.
- [ ] **Step 3:** Isi `docs/phase1-acceptance.md` (build rilis):
  | Cek | Target | Hasil |
  | --- | --- | --- |
  | Halaman pertama `hello-3p.pdf` tampil | < 1 dtk | |
  | Buka file 600 halaman, halaman pertama tampil | < 1,5 dtk | |
  | RAM setelah scroll penuh file 600 halaman | < 1 GB | |
  | Scroll kontinu | 60 fps (`SLINT_DEBUG_PERFORMANCE=refresh_full_speed,overlay`) | |
  | Lalu lintas jaringan saat dipakai | 0 koneksi keluar (Little Snitch / Resource Monitor) | |
  | PDF dengan JavaScript (`app.alert`) | tidak ada dialog / eksekusi | |
  | 20 PDF nyata kantor (kontrak, invoice, scan) dibanding Chrome | render sama secara visual | |
  | Screen reader (VoiceOver / Narrator) membaca toolbar dan tab | semua tombol berlabel | |
- [ ] **Step 4:** Perbaiki temuan gagal, ulangi pengukuran.
- [ ] **Step 5:** Commit `chore: phase 1 installer and acceptance results`.

---

## Di luar plan ini (plan terpisah per fase)

- Fase 2: anotasi (F-05/06), isi form (F-08), tanda tangan visual (F-10), kelola halaman (F-12), password/proteksi (F-16), kompres (F-21), cetak + undo/redo + autosave (F-22). Membutuhkan jalur **tulis** PDF (qpdf/lopdf) di `pdf-core` — rancang di awal plan fase 2.
- Seleksi teks lintas halaman dan auto-update aplikasi.
- Code signing (Apple notarization, sertifikat Windows) sebelum distribusi ke pengguna beta.
