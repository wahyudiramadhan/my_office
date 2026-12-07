# Anotasi + Edit di Web — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Semua edit (halaman, simpan, undo) jalan di web, lalu anotasi hidup: catatan, highlight/underline/strikeout, pen, persegi, kotak teks, stempel, panel Comments, serta pilih & hapus di halaman. Setiap anotasi tersimpan dengan appearance stream dan bisa di-undo.

**Architecture:** Anotasi adalah varian `EditOp` baru yang dijalankan di `DocStore::edit` (snapshot + buka ulang, sama dengan rotate/delete), jadi undo, dirty, dan Save gratis. Pembacaan anotasi (`DocStore::annotations`) mengisi panel Comments dan hit-test di halaman. Di web, Save/Extract/Split mengunduh lewat helper JS di `web/index.html`, Insert memakai `<input type=file>` kedua, dan Recent di IndexedDB diperbarui dengan byte baru.

**Tech Stack:** Rust, `pdfium-render` 0.8.37, Slint 1.19 (desktop + wasm32), `wasm-bindgen`/`web-sys`, `lopdf` (dev-dependency, untuk memeriksa `/AP` di test).

**Spec:** `docs/superpowers/specs/2026-12-07-annotations-design.md`. Pola yang dipakai: `docs/superpowers/plans/2026-12-07-editor-engine.md` (edit/undo/save) dan `2026-12-07-editor-layout.md` (perintah, toolbar melayang, panel kanan).

**Di luar plan ini:** pindah/ubah ukuran anotasi, balasan, ellipse/garis/panah, stempel gambar, FDF, form, tanda tangan, redaksi (lihat "Bukan tujuan" di spec).

## Global Constraints

- Clean-room: **jangan membuka kode sumber PdfCraft**.
- UI tidak memanggil PDFium; semua lewat `pdf-core` → worker. Semua akses PDFium memegang `store::lock()`.
- Satu kode untuk desktop dan wasm32; beda platform hanya lewat `cfg(target_arch = "wasm32")`, `app/src/web.rs`, dan `web/index.html`.
- Dependensi baru hanya `chrono = { version = "0.4", default-features = false }` di `pdf-core` (sudah ada di `Cargo.lock` lewat `pdfium-render` dan `app`), untuk `set_creation_date`. Jam diambil di `app` (`home::now_ms()`), bukan di `pdf-core` (wasm32 tidak punya jam di sana).
- Koordinat di API `pdf-core` = `RectPt`/titik dalam **pt halaman tampil R0** (sudah termasuk `/Rotate` dan origin box, origin kiri atas), sama seperti `text_layer`. Konversi ke user space PDF hanya di `pdf-core`.
- Setiap jenis anotasi yang dibuat **harus punya `/AP /N`** di byte hasil simpan (anti-tujuan spec).
- Warna tetap (urutan ini dipakai di UI): kuning `#FFD60A`, hijau `#34C759`, biru `#2F80ED`, merah muda `#FF6FB5`, merah `#E5484D`. Default: kuning untuk Comment dan markup, merah untuk Pen dan Draw.
- Pen 2 pt; kotak teks Helvetica 12 pt; ikon catatan 20×20 pt; stempel 150×40 pt (titik klik = tengah). Label stempel: Approved, Draft, Confidential, Final, Not approved (warna: Approved/Final hijau, Draft biru, Confidential/Not approved merah).
- Penulis: `Settings.author`; default `$USER`/`$USERNAME` (desktop) atau `"User"` (web, atau bila kosong).
- Teks UI pakai `@tr("...")` dalam bahasa Inggris.
- Pengecekan manual **hanya di web**: `.claude/launch.json` konfigurasi `"web"` (`trunk serve --release`, port 8080). Aksi `type` otomasi browser tidak sampai ke input Slint: ketik dengan penekanan tombol satu per satu (`key`).

## Review Focus

- Save di web dua kali berturut-turut → dua unduhan berisi byte terbaru, dan Recent hanya punya **satu** entri untuk nama itu dengan ukuran baru; buka entri itu dari Home → anotasinya ada (Task 3, cek manual Step 5; `put(.., replace = true)` di `index.html` tidak punya test otomatis).
- Menutup tab atau me-reload halaman web dengan dokumen dirty → ditanya dulu (dialog Slint / `beforeunload`), bukan hilang diam-diam (Task 3, manual).
- Anotasi di halaman ber-`/Rotate 90` atau dengan MediaBox tidak di origin → tampil tepat di tempat klik/drag, dan terbaca balik dengan kotak yang sama (Task 2, test `square_roundtrip_on_offset_box_and_rotated_page`).
- Drag highlight di area tanpa teks → toast "No text there", tidak ada anotasi kosong dan riwayat undo tidak bertambah (Task 2, test `markup_without_text_is_rejected`).
- Hapus anotasi lalu undo → anotasi kembali dengan isi, penulis, dan warna yang sama, dan panel Comments ikut diperbarui (Task 2, test `delete_then_undo_restores`; Task 5 manual).

---

### Task 1: Uji coba appearance stream anotasi (spike sebagai test)

Membuktikan risiko 3 spec engine untuk setiap jenis: apakah anotasi buatan `pdfium-render` punya `/AP` setelah `save_to_bytes`, dan kalau tidak, apakah merender halaman scratch (dengan `FPDF_ANNOT`) sebelum simpan membuat PDFium menulis `/AP`-nya. API publik `pdfium-render` tidak membuka `FPDFAnnot_SetAP` (handle anotasi `pub(crate)`); `objects_mut()` (yang membuat AP dari objek) hanya ada untuk Ink dan Stamp.

**Files:**
- Create: `crates/pdf-core/tests/annot_spike.rs` (pola `edit_spike.rs`: PDFium diikat sendiri + `LOCK`)
- Modify: `docs/superpowers/specs/2026-12-07-annotations-design.md` (bagian baru "Temuan uji coba (Task 1)")

- [ ] **Step 1: Tulis test** pada `hello-3p.pdf` halaman 0. Helper `ap_report(bytes) -> Vec<(String /*Subtype*/, bool /*punya /AP /N*/)>` membaca `/Annots` halaman 0 dengan `lopdf`. Untuk tiap kasus: buat anotasi → `save_to_bytes` → catat laporan; lalu ulangi dengan render halaman 0 (100×100, `render_annotations(true)`) **sebelum** simpan → catat lagi. Kasus:
  - `text_note`: `create_text_annotation("Halo")`, `set_bounds` 20×20 di (100, 700).
  - `highlight`/`underline`/`strikeout`: satu attachment point menutupi teks baris 1 (x 72–300, y 755–785), `set_stroke_color` kuning.
  - `ink`: `create_ink_annotation` + `objects_mut().create_path_object_line(...)` merah 2 pt.
  - `square`: `create_square_annotation`, bounds 100×50, `set_stroke_color` merah.
  - `free_text`: `create_free_text_annotation("Kotak teks")`, bounds 150×40.
  - `stamp`: `create_stamp_annotation` + `objects_mut()` berisi `create_path_object_rect` + `create_text_object` ("APPROVED", Helvetica Bold 18 lewat `doc.fonts_mut().helvetica_bold()`).
  - Untuk setiap kasus juga assert hasil buka ulang: render 200 dpi, ada piksel non-putih di dalam kotak anotasi.
- [ ] **Step 2:** `cargo test -p pdf-core --test annot_spike -- --nocapture` → catat tabel jenis × (AP tanpa render, AP dengan render, terender).
- [ ] **Step 3:** Ubah test menjadi assert yang mengunci perilaku yang terbukti (test tetap hijau di CI), lalu tulis temuan di spec (3–8 baris) beserta **strategi per jenis** yang dipakai Task 2:
  - AP sudah ada → tidak perlu apa-apa.
  - AP muncul hanya setelah render → Task 2 merender halaman scratch sekali sebelum `save_to_bytes` (`ensure_ap`).
  - AP tidak pernah muncul (kemungkinan besar FreeText, karena `/DA` tidak bisa di-set lewat API publik) → **fallback**: kotak teks dibuat sebagai anotasi Stamp yang AP-nya dari objek (bingkai + teks Helvetica 12 yang dibungkus per baris), `Contents` = teks. Task 2 membacanya kembali sebagai `AnnotKind::FreeText` bila `Contents` bukan salah satu dari 5 label stempel.
- [ ] **Step 4:** Commit `test(pdf-core): annotation appearance spike`.

---

### Task 2: Anotasi di `pdf-core`

**Files:**
- Create: `crates/pdf-core/src/annot.rs`, `crates/pdf-core/tests/annot.rs`
- Modify: `crates/pdf-core/src/edit.rs` (varian `EditOp`, `apply` memanggil `annot::apply`), `crates/pdf-core/src/text.rs` (`rect_pt` jadi `pub(crate)`, tambah kebalikannya `pt_rect(p: &PdfPage, r: RectPt) -> Result<PdfRect, CoreError>` lewat `pixels_to_points` dengan konfigurasi `K` yang sama), `crates/pdf-core/src/store.rs` (`rename`), `crates/pdf-core/src/lib.rs`, `crates/pdf-core/Cargo.toml` (`chrono`)

**Interfaces:**
- Consumes: strategi per jenis dari Task 1.
- Produces (diekspor dari `lib.rs`):
  - `pub type Rgb = [u8; 3];`
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum MarkupStyle { Highlight, Underline, StrikeOut }`
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum AnnotKind { Note, Highlight, Underline, StrikeOut, Squiggly, Ink, Square, FreeText, Stamp, Other }`
  - `pub enum NewAnnot { Note { at: (f32, f32), text: String, color: Rgb }, Markup { style: MarkupStyle, from: (f32, f32), to: (f32, f32), color: Rgb }, Ink { points: Vec<(f32, f32)>, color: Rgb }, Square { rect: RectPt, color: Rgb }, FreeText { rect: RectPt, text: String, color: Rgb }, Stamp { at: (f32, f32), label: String, color: Rgb } }`
  - Varian baru `EditOp`: `AddAnnot { page: u16, annot: NewAnnot, author: String, when_ms: i64 }`, `SetAnnotText { page: u16, index: u32, text: String }`, `DeleteAnnot { page: u16, index: u32 }`.
  - `#[derive(Clone, Debug, PartialEq)] pub struct AnnotInfo { pub page: u16, pub index: u32 /*indeks di /Annots halaman*/, pub kind: AnnotKind, pub rect: RectPt, pub contents: String, pub author: String, pub date: String /*mentah "D:…", creation lalu modification, bisa kosong*/, pub color: Option<Rgb> }`
  - `DocStore::annotations(&self, id: DocId) -> Result<Vec<AnnotInfo>, CoreError>`: semua halaman, urut halaman lalu indeks; Link, Widget, dan Popup dilewati.
  - `DocStore::markup_rects(&self, id: DocId, page: u16, from: (f32, f32), to: (f32, f32)) -> Result<Vec<RectPt>, CoreError>`: karakter (`text().chars()`, `loose_bounds`) dari karakter terdekat `from` sampai terdekat `to` (urutan teks, jarak maks 12 pt; tidak ada → vektor kosong), digabung menjadi satu kotak per baris (karakter berurutan yang tumpang-tindih vertikal).
  - `DocStore::rename(&mut self, id: DocId, name: &str) -> Result<(), CoreError>`: hanya mengganti `info.path` ke `PathBuf::from(name)` tanpa menyentuh filesystem (Save As di web).
- Perilaku `apply`:
  - Semua anotasi baru: `set_creator(author)`, `set_creation_date` dan `set_modification_date` dari `when_ms` (`DateTime::from_timestamp_millis`), `set_stroke_color(color)`; Note dan FreeText `set_contents`. Stamp `set_contents(label)`.
  - Markup: `markup_rects` → kosong = `InvalidEdit("no text there")`; satu attachment point per kotak, bounds = gabungan kotak. Note: kotak 20×20 pt, kiri atas di `at`. Ink: titik < 2 = `InvalidEdit("stroke too short")`; bounds = bbox titik + 2 pt. Square/FreeText: kotak < 4×4 pt = `InvalidEdit("too small")`. Stamp 150×40 pt berpusat di `at`. Kotak di-clamp ke halaman.
  - `SetAnnotText`: hanya Note dan FreeText (lainnya `InvalidEdit("not editable")`). FreeText (atau fallback Stamp) dihapus lalu dibuat ulang dengan kotak, warna, penulis, dan tanggal yang sama supaya AP ikut teks baru.
  - `DeleteAnnot`: `annotations_mut().delete_annotation`. Indeks/halaman di luar rentang → `InvalidEdit("no such annotation")`.
  - Sebelum `save_to_bytes`, terapkan strategi AP dari Task 1 pada halaman yang diubah.
- [ ] **Step 1: Tulis test** di `tests/annot.rs` (fixture `hello-3p.pdf`, `offset-box.pdf`; helper `has_ap(bytes, page) -> bool` dengan `lopdf`: semua `/Annots` halaman punya `/AP /N`; helper `inked(store, id, page, rect) -> bool`: render skala 1, ada piksel non-putih di dalam `rect`):
  - `each_kind_roundtrips_with_ap`: untuk Note, Markup (3 gaya), Ink, Square, FreeText, Stamp di halaman 0: `edit` → `annotations` memuat satu entri dengan `kind`, `page`, `rect` (selisih ≤ 1 pt dari yang diminta; Markup: di dalam kotak teks run pertama `text_layer(0)`), `contents`, `author == "Uji"`, `date` diawali `"D:2026"` (`when_ms` = 2026-12-07); `has_ap(bytes(id), 0)`; `inked(...)`.
  - `markup_rects_follow_text`: `from` = (72, 70), `to` = (200, 70) di halaman 0 → 1 kotak, `x` ≈ 72, `w` antara 100 dan 140, tingginya di dalam run halaman 0; `from`/`to` di (300, 500) → kosong.
  - `markup_without_text_is_rejected`: Markup di (300, 500)–(310, 510) → `InvalidEdit`; `can_undo` false.
  - `square_roundtrip_on_offset_box_and_rotated_page`: Square (50, 60, 100, 40) di `offset-box.pdf` → `annotations()[0].rect` sama (±1 pt); `hello-3p.pdf` setelah `RotatePages { pages: [0], quarter_turns: 1 }` → hal yang sama.
  - `set_text_updates_note_and_free_text`: ubah isi Note dan FreeText → `contents` baru, `has_ap` tetap benar; Highlight → `InvalidEdit`.
  - `delete_then_undo_restores`: tambah Note, hapus → 0 anotasi; undo → entri sama persis (`AnnotInfo` ==) dengan sebelum dihapus.
  - `existing_annotations_are_listed_and_links_skipped`: fixture baru `annotated.pdf` ditulis `lopdf` (helper `write_annotated_pdf` di `tests/common/mod.rs`, ikut `regenerate_fixtures`) berisi satu `/Text` (`/Contents (Lama)`, `/T (Andi)`, `/M (D:20250101120000)`) dan satu `/Link` di halaman 0 → `annotations` hanya memuat Note dengan isi, penulis, dan `date` itu.
  - `rename_keeps_doc_and_changes_path`: `rename(id, "baru.pdf")` → `info.path == "baru.pdf"`, `page_count` sama.
- [ ] **Step 2:** `cargo test -p pdf-core --test annot` → FAIL.
- [ ] **Step 3:** Implementasikan sesuai Interfaces.
- [ ] **Step 4:** `cargo test -p pdf-core` → PASS (test lama tetap hijau).
- [ ] **Step 5:** Commit `feat(pdf-core): annotations as edit ops`.

---

### Task 3: Edit, simpan, dan Recent di web

**Files:**
- Create: `app/src/web.rs` (`#![cfg(target_arch = "wasm32")]`: semua `extern` JS)
- Modify: `app/src/commands.rs`, `app/src/worker.rs`, `app/src/app.rs`, `app/src/save.rs`, `app/src/lib.rs`, `app/ui/main.slint` (dialog teks + dialog konfirmasi), `web/index.html`, `web/src/lib.rs`

**Interfaces:**
- Consumes: Task 2 `DocStore::rename`.
- Produces:
  - `web/index.html`: `window.myOfficeDownload(name, view)` (salin view, `Blob` → `<a download>` → klik → `URL.revokeObjectURL` setelah klik); `myOfficeRecent.put(name, view, replace = false)` — bila `replace`, rekaman lain dengan `name` yang sama dihapus di transaksi yang sama sebelum `put`; `<input type="file" id="insert" accept="application/pdf,.pdf" hidden>` yang memanggil `app.insert_pdf(name, bytes)`; `beforeunload` yang mencegah keluar bila `window.myOfficeUnsaved` true.
  - `app/src/web.rs`: `recent_put(name: &str, bytes: &[u8], replace: bool)`, `recent_open(key: &str)` (pindahan dari `app.rs`), `download(name: &str, bytes: &[u8])`, `pick_file(input_id: &str) -> bool` (menggantikan `pick_file_web`), `set_unsaved(any: bool)` (menulis `window.myOfficeUnsaved`).
  - `web/src/lib.rs`: `#[wasm_bindgen] pub fn insert_pdf(name: String, bytes: Vec<u8>)` → `invoke_from_event_loop` → `my_office::app::insert_bytes(name, bytes)`.
  - `save.rs`: `pub fn pdf_file_name(input: &str) -> Option<String>`: trim; kosong → `None`; `/` dan `\` diganti `_`; tambah `.pdf` bila belum berakhiran `.pdf` (tanpa beda huruf besar/kecil). `atomic_write`/`write_new` tetap desktop saja.
  - `worker.rs` (wasm32): `save` = `download(nama file, bytes)` + `recent_put(nama, bytes, true)` + `mark_saved`; bila nama ≠ `info.path` → `store.rename`. `export` = unduh `<stem> (pages).pdf` atau `<stem> (part N).pdf` untuk tiap bagian (argumen path diabaikan). `then_close` berlaku sama.
  - `commands.rs`: semua `#[cfg(not(target_arch = "wasm32"))]` di `action()` dihapus; test `only_listed_commands_are_active` jadi satu daftar.
  - `app.rs`: `edit_command`, `send_edit`, `save_doc`, `close_tab`/`continue_exit` tidak lagi desktop saja. Cabang web: Insert → simpan `AppState.pending_insert: Option<(DocId, u16 /*at*/)>` lalu `pick_file("insert")`; `pub fn insert_bytes(name: String, bytes: Vec<u8>)` mengirim `InsertFromBytes` untuk `pending_insert` (dokumen sudah ditutup → abaikan). Extract/Split → `Request::Export` langsung (tanpa dialog folder). Save As → dialog teks (judul "Save as", isi awal nama tab) → `pdf_file_name` → `Request::Save { path: PathBuf::from(nama) }`. Tutup tab dirty → dialog konfirmasi Slint "Save changes?" (Save / Don't save / Cancel) dengan alur yang sama dengan `confirm_close` desktop. Setelah setiap perubahan dirty → `set_unsaved(ada tab dirty)`.
  - `main.slint`: `TextPrompt` (PopupWindow: judul, `LineEdit`, OK/Cancel; Enter = OK, Esc = Cancel) dengan `public function open-prompt(kind: string, title: string, text: string)` dan `callback prompt-done(string /*kind*/, string /*text*/)`; `ConfirmSave` dengan `public function open-confirm(int /*DocId.0*/, string /*nama*/)` dan `callback confirm-done(int, string /*"save"|"discard"|"cancel"*/)`. Task 4 memakai `open-prompt` untuk nama penulis.
- [ ] **Step 1: Test:** `only_listed_commands_are_active` (satu daftar, semua perintah halaman/simpan/undo aktif) dan di `save.rs` `pdf_file_name_cases`: `"Report"` → `"Report.pdf"`, `" a.PDF "` → `"a.PDF"`, `"x/y"` → `"x_y.pdf"`, `"  "` → `None`.
- [ ] **Step 2:** `cargo test -p my-office` → FAIL.
- [ ] **Step 3:** Implementasikan.
- [ ] **Step 4:** `cargo test --workspace` → PASS; `cargo clippy -p my-office -p my-office-web --target wasm32-unknown-unknown -- -D warnings` → bersih.
- [ ] **Step 5: Manual web** (`preview_start` "web"): buka `hello-3p.pdf` → Organize → pilih halaman 1 → rotate kanan → thumbnail berputar, tab "• "; Ctrl/Cmd+Z → kembali; rotate lagi → Ctrl/Cmd+S → file `hello-3p.pdf` terunduh dan tanda • hilang; Home → Recent hanya punya satu `hello-3p.pdf` dengan ukuran baru, dan membukanya menampilkan halaman berputar; Save As → ketik nama per tombol → unduhan dengan nama itu dan judul tab berubah; Insert → pilih file → halaman bertambah; Extract dan Split → file terunduh; tutup tab dirty → dialog; reload halaman dengan dokumen dirty → browser bertanya.
- [ ] **Step 6:** Commit `feat(web): page editing, save as download, recent update`.

---

### Task 4: Alat anotasi (Comment, Highlight, Pen, Draw, Stempel) dan penulis

**Files:**
- Create: `app/src/annot_tool.rs`, `app/ui/annotpop.slint` (popover alat + editor teks anotasi), `app/ui/icons/{user,square,type}.svg` (Lucide)
- Modify: `app/src/worker.rs`, `app/src/app.rs`, `app/src/commands.rs`, `app/src/icons.rs`, `app/src/settings.rs`, `app/src/lib.rs`, `app/ui/viewer.slint`, `app/ui/toolstrip.slint`, `app/ui/modebar.slint` (Menu: "Author name…"), `app/ui/main.slint`

**Interfaces:**
- Consumes: Task 2 (`NewAnnot`, `MarkupStyle`, `EditOp::AddAnnot`, `AnnotInfo`, `annotations`), Task 3 (`open-prompt`/`prompt-done`, `send_edit` di kedua platform), `page_point` di `app.rs`, `home::now_ms()`.
- Produces:
  - `settings.rs`: `Settings.author: String`; `parse` mengisi `default_author()` bila kosong; `pub fn default_author() -> String` (desktop: `USER` lalu `USERNAME`, web atau kosong: `"User"`). `on_theme_changed` dan penyimpan penulis memuat Settings, mengubah satu field, lalu menyimpan (tema tidak menimpa penulis dan sebaliknya).
  - `annot_tool.rs`: `pub const COLORS: [Rgb; 5]` (urutan Global Constraints); `pub const STAMPS: [(&str, Rgb); 5]`; `pub fn drag_rect(a: (f32, f32), b: (f32, f32)) -> RectPt` (dinormalisasi); `pub fn thin_points(points: &[(f32, f32)], min_step: f32) -> Vec<(f32, f32)>` (titik pertama dan terakhir selalu dipakai, titik yang lebih dekat dari `min_step` ke titik terakhir yang dipakai dibuang); `pub fn annot_at(annots: &[AnnotInfo], page: u16, p: (f32, f32)) -> Option<usize>` (kotak + toleransi 3 pt, yang terakhir/teratas menang); `pub fn pdf_date_label(raw: &str) -> String` (`"D:20261207140300+07'00'"` → `"2026-12-07 14:03"`, format tak dikenal → `""`).
  - `worker.rs`: `Request::Annots(DocId)` → `Response::Annots(DocId, Result<Vec<AnnotInfo>, CoreError>)`. `app.rs` mengirimnya setelah `Opened` dan di `doc_edited`, dan menyimpan hasilnya di `AppState.annots: HashMap<DocId, Vec<AnnotInfo>>` (dibuang di `forget_doc`).
  - `commands.rs`: `annot.comment`, `annot.highlight`, `annot.pen`, `annot.draw`, `tool.comments`, dan `tool.stamp` aktif → `Action::{AnnotComment, AnnotHighlight, AnnotPen, AnnotDraw, AddComments, AddStamp}`; entri baru `app.author` ("Author name…", "Comments", icon `user`) → `Action::Author`. Perbarui `only_listed_commands_are_active`.
  - Slint `MainWindow`: `tool` menerima `"select" | "hand" | "comment" | "highlight" | "pen" | "draw" | "stamp"`; `in-out property <string> markup-style: "highlight"` (`"highlight" | "underline" | "strikeout"`), `in-out property <string> draw-shape: "square"` (`"square" | "textbox"`), `in-out property <int> markup-color: 0`, `in-out property <int> ink-color: 4`, `in-out property <int> stamp-index: 0`; `public function open-annot-editor(x: length, y: length, text: string)` dan `callback annot-editor-done(bool /*ok*/, string)`.
  - `DocumentView`: `in property <bool> drawing` (kursor `crosshair`), `in property <string> preview-path` (perintah path SVG dalam px konten; viewbox = ukuran konten) dan `in property <color> preview-color`. Pointer tetap dikirim ke Rust untuk semua alat kecuali Hand.
- Perilaku (`app.rs`, berdasarkan `ui.get_tool()` di `on_pointer_down/move/up`):
  - **comment**: klik → simpan titik → `open-annot-editor` di dekat klik → OK dengan teks tidak kosong → `AddAnnot Note` (warna kuning); Cancel/kosong → tidak ada apa-apa.
  - **highlight**: drag memakai seleksi teks yang sudah ada (pratinjau biru); lepas → `AddAnnot Markup { style, from, to, color: COLORS[markup-color] }`, lalu seleksi dibersihkan. Error `no text there` → toast "No text there".
  - **pen**: titik dikumpulkan selama drag (pratinjau `preview-path`); lepas → `thin_points(.., 1.0)` → `AddAnnot Ink`. Satu goresan = satu anotasi.
  - **draw**: drag → pratinjau kotak; lepas → `square`: `AddAnnot Square`; `textbox`: buka editor teks → OK → `AddAnnot FreeText` dengan kotak itu.
  - **stamp**: klik → `AddAnnot Stamp { label, color }` dari `STAMPS[stamp-index]`.
  - Semua `AddAnnot` memakai `author` dari Settings dan `when_ms = home::now_ms()`, lewat `send_edit` (edit yang masih tertunda → toast "Please wait…"). Esc di viewer mengembalikan `tool` ke `"select"`.
  - Toolbar melayang: tombol Comment/Highlight/Pen/Draw tidak lagi `soon`; klik → memilih alat dan membuka popover-nya di kanan toolbar (Highlight: 3 gaya + 5 warna; Pen: 5 warna; Draw: Persegi/Kotak teks + 5 warna). `tool.stamp` → `tool = "stamp"` + popover 5 label. `tool.comments` → `tool = "comment"` dan `right-panel = "comments"`. Menu "Author name…" → `open-prompt("author", "Author name", author)` → simpan ke Settings.
- [ ] **Step 1: Tulis test** di `annot_tool.rs`: `drag_rect_normalizes` ((10,20),(5,8) → (5,8,5,12)); `thin_points_keeps_ends_and_drops_close` ([(0,0),(0.2,0),(2,0),(2.1,0)] dengan 1.0 → [(0,0),(2,0),(2.1,0)]); `annot_at_prefers_topmost_and_tolerance` (dua kotak tumpang-tindih → indeks terakhir; titik 2 pt di luar kotak → kena; 5 pt → `None`; halaman lain → `None`); `pdf_date_label_formats` (contoh di atas; `"D:2026"` → `""`; `""` → `""`). Di `settings.rs`: `author_defaults_and_round_trips` (file tanpa `author` → `default_author()`, tidak kosong; simpan "Budi" → terbaca "Budi"; tema tetap). Di `commands.rs`: daftar aktif diperbarui.
- [ ] **Step 2:** `cargo test -p my-office` → FAIL.
- [ ] **Step 3:** Implementasikan.
- [ ] **Step 4:** `cargo test --workspace` → PASS; clippy desktop dan wasm32 → bersih.
- [ ] **Step 5: Manual web:** buka `hello-3p.pdf`; Comment → klik → ketik "Halo" (per tombol) → OK → ikon catatan muncul; Highlight (kuning) → drag di atas "Halo Dunia" → sorotan hanya di atas huruf; ganti ke Underline dan Strikeout → keduanya tampil; Pen merah → coret → garis muncul; Draw → Persegi → drag → kotak; Kotak teks → drag → ketik → teks muncul; Add a stamp → Approved → klik → stempel hijau; Ctrl/Cmd+Z berkali-kali menghapusnya satu per satu; Menu → Author name → ganti → catatan baru memakai nama itu; Save → buka file unduhan di Chrome (tab baru, viewer PDF bawaan) → semua anotasi tampil sama.
- [ ] **Step 6:** Commit `feat(app): annotation tools`.

---

### Task 5: Panel Comments, pilih, dan hapus di halaman

**Files:**
- Create: `app/ui/comments.slint`
- Modify: `app/ui/rightpanel.slint` (kind `"comments"` memakai `CommentsList`), `app/ui/viewer.slint` (`HighlightRect.kind` 3 = garis seleksi anotasi, tanpa isi), `app/ui/main.slint`, `app/src/app.rs`, `app/src/annot_tool.rs`, `app/src/shortcuts.rs`

**Interfaces:**
- Consumes: Task 4 (`AppState.annots`, `annot_at`, `pdf_date_label`, `open-annot-editor`), Task 2 (`SetAnnotText`, `DeleteAnnot`).
- Produces:
  - Slint `export struct AnnotRow { header: bool /*baris "Page N"*/, page: int, index: int, icon: image, title: string /*jenis: "Note", "Highlight", …*/, text: string, author: string, when: string, selected: bool, editable: bool }`.
  - `MainWindow`: `in property <[AnnotRow]> annot-rows; callback annot-activate(int /*page*/, int /*index*/); callback annot-delete(int, int); callback annot-edit(int, int);`.
  - `annot_tool.rs`: `pub fn rows(annots: &[AnnotInfo], selected: Option<(u16, u32)>) -> Vec<Row>` dengan `pub struct Row { pub header: bool, pub page: u16, pub index: u32, pub kind: AnnotKind, pub text: String, pub author: String, pub when: String, pub selected: bool, pub editable: bool }` (header per halaman yang punya anotasi; `editable` = Note atau FreeText; `when` = `pdf_date_label`). `app.rs` mengubah `Row` → `AnnotRow` (ikon: Note `message-square`, markup `highlighter`, Ink `pen`, Square `square`, FreeText `type`, Stamp `stamp`, Other `file-text`).
  - `AppState.annot_sel: Option<(DocId, u16, u32)>`, dibersihkan saat dokumennya diedit, ditutup, atau tab berganti.
  - `shortcuts.rs`: `Shortcut::Delete` untuk `"\u{7f}"` (Delete) dan `"\u{8}"` (Backspace) tanpa Ctrl/Cmd. Di `app.rs` hanya ditangani bila `annot_sel` ada (kalau tidak, `false` supaya input lain tetap menerima tombol).
- Perilaku:
  - Panel Comments: daftar dikelompokkan per halaman, setiap baris berisi ikon, jenis, teks (maks 3 baris, elide), penulis · waktu, tombol hapus (`trash`), dan tombol edit untuk yang `editable`. Kosong → "No comments yet". Klik baris → `goto_page` + `annot_sel` + garis seleksi di halaman. Edit → `open-annot-editor` berisi teks sekarang → OK → `SetAnnotText`. Hapus → `DeleteAnnot`.
  - Alat Select: klik di halaman → `annot_at` kena → `annot_sel` (seleksi teks dibersihkan) dan baris panel tersorot; tidak kena → perilaku seleksi teks lama dan `annot_sel = None`. Delete/Backspace → `DeleteAnnot` untuk `annot_sel`.
  - `highlights()` menambahkan kind 3 untuk `annot_sel` (diputar dengan `rotate_rect` seperti hasil pencarian).
- [ ] **Step 1: Tulis test**: di `annot_tool.rs` `rows_group_by_page_and_mark_selection` (anotasi di halaman 0, 0, 2 → [header 0, a, b, header 2, c]; `selected` hanya pada (2, idx c); Highlight tidak `editable`, Note `editable`; `when` terformat). Di `shortcuts.rs`: `resolve("\u{7f}", false, false) == Some(Delete)` dan `resolve("\u{8}", false, false) == Some(Delete)`.
- [ ] **Step 2:** → FAIL. **Step 3:** Implementasikan. **Step 4:** `cargo test --workspace` → PASS.
- [ ] **Step 5: Manual web:** buka file yang sudah berisi anotasi (hasil Save Task 4) → panel Comments menampilkan semuanya per halaman dengan penulis dan waktu; klik baris di halaman 2 → pindah halaman dan anotasi bergaris seleksi; edit isi catatan → isi baru tampil di halaman dan panel; hapus dari panel → hilang; undo → kembali; Select → klik anotasi di halaman → Delete → hilang; Backspace di kotak cari teks tetap menghapus huruf; seleksi teks dan salin tetap jalan saat tidak mengenai anotasi.
- [ ] **Step 6:** Commit `feat(app): comments panel, select and delete annotations`.

---

### Task 6: Uji terima

**Files:**
- Modify: `docs/superpowers/specs/2026-12-07-annotations-design.md` (catatan hasil uji terima, bila ada temuan)

- [ ] **Step 1:** `cargo test --workspace` → PASS; `cargo clippy --workspace -- -D warnings` → bersih; `cargo clippy -p my-office -p my-office-web --target wasm32-unknown-unknown -- -D warnings` → bersih; `trunk build --release` di `web/` → sukses.
- [ ] **Step 2: Manual web** (tema light dan dark), mencakup seluruh Review Focus: simpan dua kali dan Recent tetap satu entri; tutup/reload tab dirty bertanya; anotasi di halaman yang sudah di-rotate tepat di tempat klik; drag highlight di area kosong memberi toast; hapus + undo memulihkan anotasi dan panel.
- [ ] **Step 3:** File hasil Save (berisi ketujuh jenis anotasi) dibuka di viewer PDF Chrome dan Safari (dan Acrobat bila ada): semua anotasi tampil dengan warna dan posisi yang sama.
- [ ] **Step 4:** Regresi fase 1/layout di web: seleksi dan salin teks, Hand, pencarian, shortcut (⌘K, zoom, halaman), Organize, Read mode.
- [ ] **Step 5:** Commit (bila ada perbaikan) `fix(app): annotations acceptance`.
