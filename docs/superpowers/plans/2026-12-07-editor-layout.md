# Layout Editor PDF — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Mengganti layar viewer dengan kerangka editor ala referensi: bar atas bertab, bar mode + ⌘K, panel All tools, toolbar melayang, rail kanan, panel kanan, palette, grid Organize, dan mode Read. Hanya fitur viewer yang aktif; sisanya tampil "Segera".

**Architecture:** Satu daftar perintah murni di `app/src/commands.rs` menjadi sumber palette, panel All tools, dan tombol. Slint memanggil satu callback `run-command(id)`, lalu `app.rs` mencocokkan `commands::Action` (match yang exhaustive) ke handler yang sudah ada. UI dipecah menjadi satu file `.slint` per area, dan `main.slint` hanya merakitnya. Plan ini juga mengambil alih multi-tab dan toast dari Task 11b.

**Tech Stack:** Rust, Slint 1.19 (desktop `backend-winit` + skia; web femtovg/wasm32), PDFium lewat `pdfium-render` 0.8.37, ikon SVG Lucide.

**Spec:** `docs/superpowers/specs/2026-12-07-editor-layout-design.md` (screenshot di `docs/superpowers/specs/assets/editor-layout/`). Engine edit ada di plan terpisah, `2026-12-07-editor-engine.md`, yang dijalankan **setelah** plan ini.

## Global Constraints

- Satu kode UI untuk desktop dan wasm32; perbedaan platform hanya di Rust (`cfg(target_arch = "wasm32")`) dan `web/index.html`.
- Semua warna dari `Palette` (light/dark/System tetap jalan). Halaman PDF tetap putih.
- Jendela minimum 800×600 tidak boleh pecah. Di bawah ±1100px, panel kiri dan kanan tidak terbuka bersamaan.
- Item "Segera" tetap bisa di-hover (tooltip "Segera") dan diklik (toast "<judul> — segera hadir"), bukan diam.
- Teks UI memakai `@tr("...")` dalam bahasa Inggris (terjemahan di Task 11b).
- Lisensi: ikon Lucide (ISC) dicatat di atribusi bersama AboutSlint. Nama/logo ArtCraft/PdfCraft tidak dipakai.
- Tidak ada perubahan pada isi PDF di plan ini.

## Review Focus

- Membuka dokumen kedua, lalu menutup tab aktif → tab tetangga aktif, cache dan state pencarian dokumen yang ditutup dibersihkan, dan tidak ada render basi (Task 4, test `tabs` + manual).
- Palette dibuka saat fokus ada di kotak cari teks atau Home → Esc mengembalikan fokus ke dokumen, dan shortcut viewer tidak bocor ke Home (Task 8).
- Masuk Read mode, ganti tab, lalu keluar → mode tampilan dikembalikan per tab, bukan tertukar (Task 5, test `read_mode_restores_per_tab`).
- Grid Organize untuk dokumen 500+ halaman → hanya baris terlihat yang dirender (Task 9, cek manual dengan `MYOFFICE_DEBUG`).
- Jendela 800×600 dengan panel kiri terbuka lalu klik ikon rail → panel kiri tertutup, dokumen tetap terlihat (Task 7).

---

### Task 1: Daftar perintah (`commands.rs`)

**Files:**
- Create: `app/src/commands.rs`
- Modify: `app/src/lib.rs` (`pub mod commands;`)

**Interfaces:**
- Produces:
  - `pub enum Mode { AllTools, Read, Edit, Convert, ESign }`, dengan `Mode::from_str(&str) -> Mode` untuk `"all" | "read" | "edit" | "convert" | "esign"` (default `AllTools`).
  - `pub enum Action { Open, CloseTab, Home, NextTab, ZoomIn, ZoomOut, ZoomReset, FitWidth, FitPage, Rotate, ViewSingle, ViewContinuous, ViewTwoPage, PageFirst, PagePrev, PageNext, PageLast, SearchText, Palette, Organize, Info, ThemeLight, ThemeDark, ThemeSystem, ThemeToggle }`
  - `pub struct Command { pub id: &'static str, pub title: &'static str, pub category: &'static str, pub icon: &'static str, pub shortcut: Option<&'static str>, pub tool: Option<(u8 /*urutan*/, &'static str /*warna hex*/)>, pub modes: &'static [Mode] }`
  - `pub fn all() -> &'static [Command]`
  - `pub fn action(id: &str) -> Option<Action>`: `None` berarti "Segera".
  - `pub fn find(id: &str) -> Option<&'static Command>`
  - `pub fn filter(query: &str) -> Vec<&'static Command>`: substring tanpa beda huruf besar/kecil pada `title` atau `category`, urutan mengikuti `all()`; query kosong (setelah trim) = semua.
  - `pub fn tools(mode: Mode) -> Vec<&'static Command>`: entri dengan `tool.is_some()`, diurutkan menurut urutan tool; `AllTools` = semua, mode lain = yang `modes` memuatnya; `Read` = kosong.
  - `pub fn shortcut_label(s: &str, mac: bool) -> String`: `"Mod+K"` → `"⌘K"` (mac) / `"Ctrl+K"`; `"Mod+Shift+Z"` → `"⇧⌘Z"` / `"Ctrl+Shift+Z"`.

Isi `all()`. Kolom kategori ditulis persis; ikon memakai nama file Lucide.

| id | title | category | icon | shortcut | aktif (`action`) |
|---|---|---|---|---|---|
| `file.open` | Open… | File | folder-open | Mod+O | Open |
| `tab.close` | Close tab | File | x | Mod+W | CloseTab |
| `app.home` | Home | File | house | — | Home |
| `tab.next` | Next tab | File | arrow-right-left | Ctrl+Tab | NextTab |
| `doc.info` | Document properties | File | info | — | Info |
| `file.save` | Save | File | save | Mod+S | — |
| `file.print` | Print… | File | printer | Mod+P | — |
| `view.zoom-in` | Zoom in | View | zoom-in | Mod++ | ZoomIn |
| `view.zoom-out` | Zoom out | View | zoom-out | Mod+- | ZoomOut |
| `view.zoom-reset` | Actual size | View | scan | Mod+0 | ZoomReset |
| `view.fit-width` | Fit width | View | move-horizontal | — | FitWidth |
| `view.fit-page` | Fit page | View | maximize | — | FitPage |
| `view.rotate` | Rotate view | View | rotate-cw | Mod+R | Rotate |
| `view.single` / `view.continuous` / `view.two-page` | Single page / Continuous / Two pages | View | file / scroll-text / book-open | — | ViewSingle / ViewContinuous / ViewTwoPage |
| `page.first` / `page.prev` / `page.next` / `page.last` | First page / Previous page / Next page / Last page | Navigate | chevrons-up / chevron-up / chevron-down / chevrons-down | Home / PageUp / PageDown / End | PageFirst / PagePrev / PageNext / PageLast |
| `search.text` | Search text | Navigate | search | Mod+F | SearchText |
| `app.palette` | Find tools and commands | Navigate | command | Mod+K | Palette |
| `theme.light` / `theme.dark` / `theme.system` | Light theme / Dark theme / System theme | Appearance | sun / moon / monitor | — | ThemeLight / ThemeDark / ThemeSystem |
| `theme.toggle` | Toggle theme | Appearance | sun-moon | — | ThemeToggle |
| `tool.organize` | Organize pages | Organize pages | layout-grid | — | Organize (tool 6, `#22a35a`, Edit) |
| `tool.export` | Export a PDF | Convert | file-output | — | — (tool 1, `#2b6fd6`, Convert) |
| `tool.fill-sign` | Fill & Sign | E-Sign | pen-line | — | — (tool 2, `#8b5cf6`, E-Sign) |
| `tool.edit` | Edit a PDF | Edit | file-pen | — | — (tool 3, `#e5484d`, Edit) |
| `tool.create` | Create a PDF | Convert | file-plus | — | — (tool 4, `#e5484d`, Convert) |
| `tool.combine` | Combine files | Convert | files | — | — (tool 5, `#2b6fd6`, Convert) |
| `tool.comments` | Add comments | Comments | message-square | — | — (tool 7, `#e8a317`, Edit) |
| `tool.ocr` | Scan & OCR | Convert | scan-text | — | — (tool 8, `#22a35a`, Edit + Convert) |
| `tool.protect` | Protect a PDF | E-Sign | shield | — | — (tool 9, `#2b6fd6`, E-Sign) |
| `tool.redact` | Redact a PDF | Edit | rectangle-horizontal | — | — (tool 10, `#e5484d`, Edit) |
| `tool.compress` | Compress a PDF | Convert | file-down | — | — (tool 11, `#e5484d`, Edit + Convert) |
| `tool.form` | Prepare a form | E-Sign | text-cursor-input | — | — (tool 12, `#8b5cf6`, E-Sign) |
| `tool.stamp` | Add a stamp | Edit | stamp | — | — (tool 13, `#8b5cf6`, Edit) |
| `tool.certificate` | Use a certificate | E-Sign | badge-check | — | — (tool 14, `#22a35a`, E-Sign) |
| `page.rotate-cw` / `page.rotate-ccw` | Rotate pages clockwise / counterclockwise | Pages | rotate-cw / rotate-ccw | — | — |
| `page.delete` / `page.insert` / `page.extract` / `page.split` | Delete pages / Insert pages from file… / Extract pages… / Split document… | Pages | trash-2 / file-input / file-output / scissors | — | — |
| `page.labels` / `page.number` | Page labels / Number pages… | Organize pages | tag / hash | — | — |
| `annot.comment` / `annot.highlight` / `annot.pen` / `annot.draw` | Comment / Highlight / Pen / Draw | Comments | message-square / highlighter / pen / pencil | — | — |
| `app.help` | Help | Help | circle-help | — | — |

(Toolbar melayang Select dan Hand **bukan** perintah. Keduanya alat UI, Task 6.)

- [ ] **Step 1: Tulis test yang gagal** di modul `tests` dalam `commands.rs`:
  - `ids_unique`: semua `id` unik.
  - `filter_is_case_insensitive_and_matches_category`: `filter("PAGE")` memuat `page.delete` dan `tool.organize` (kategori "Organize pages"); `filter("  ")` == `all().len()`; `filter("zzz")` kosong.
  - `tools_follow_mode`: `tools(AllTools)` berisi 14 entri dengan urutan id pertama `tool.export`, terakhir `tool.certificate`; `tools(ESign)` == `[tool.fill-sign, tool.protect, tool.form, tool.certificate]`; `tools(Read)` kosong.
  - `only_listed_commands_are_active`: untuk setiap `c` di `all()`, `action(c.id).is_some()` sama dengan kolom "aktif" di tabel. Tulis daftar id aktif sebagai array di test, jangan diturunkan dari kode.
  - `shortcut_labels`: `shortcut_label("Mod+K", true) == "⌘K"`, `("Mod+K", false) == "Ctrl+K"`, `("Mod+Shift+Z", true) == "⇧⌘Z"`, `("PageDown", true) == "PageDown"`.
- [ ] **Step 2:** `cargo test -p my-office commands` → FAIL (modul belum ada).
- [ ] **Step 3:** Implementasikan sesuai Interfaces. `all()` berupa `static` array.
- [ ] **Step 4:** `cargo test -p my-office commands` → PASS.
- [ ] **Step 5:** Commit `feat(app): command registry`.

---

### Task 2: Ikon dan model perintah untuk Slint

**Files:**
- Create: `app/ui/icons/*.svg` (semua nama di kolom icon Task 1, ditambah `mouse-pointer-2`, `hand`, `bookmark`, `copy`, `layers`, `paperclip`, `menu`, `plus`, `chevron-left`, `chevron-right`, `columns-2`, `file-text`), `app/ui/icons/LICENSE` (teks ISC Lucide), `app/src/icons.rs`
- Modify: `app/Cargo.toml` (fitur `svg` pada slint desktop), `app/src/lib.rs`, `ATTRIBUTION.md` (buat bila belum ada: Slint + Lucide ISC)

**Interfaces:**
- Consumes: `commands::{all, Command, shortcut_label}`.
- Produces:
  - Slint struct (di `app/ui/commands.slint`, diekspor lewat `main.slint`): `export struct CommandItem { id: string, title: string, category: string, icon: image, shortcut: string, enabled: bool, tint: color }`.
  - `pub fn icons::get(name: &str) -> slint::Image`: SVG dari `include_bytes!` (lewat `match` nama → bytes) dan `Image::load_from_svg_data`; nama tak dikenal → `Image::default()`.
  - `pub fn icons::command_item(c: &Command) -> CommandItem` (`enabled = action(c.id).is_some()`; `shortcut` = `shortcut_label(.., cfg!(target_os = "macos"))`; `tint` dari `tool`, atau transparan `#00000000` bila bukan tool). Task 5 dan 8 memakai fungsi ini.
- Ikon di file `.slint` (rail, toolbar, dan sebagainya) memakai `@image-url("icons/<nama>.svg")` langsung. `icons::get` hanya untuk model dari Rust.

- [ ] **Step 1: Test** `every_command_icon_loads` (di `icons.rs`): untuk setiap `c` di `commands::all()`, `icons::get(c.icon).size()` lebih besar dari 0×0.
- [ ] **Step 2:** `cargo test -p my-office icons` → FAIL.
- [ ] **Step 3:** Unduh SVG Lucide (repo lucide-icons/lucide, folder `icons/`) ke `app/ui/icons/` dengan nama asli. Aktifkan fitur `svg` di dependensi slint desktop. Pada web, wasm32 tanpa `image-decoders` sudah mendukung SVG.
- [ ] **Step 4:** `cargo test -p my-office icons` → PASS. Build web (`trunk build` di `web/`) → sukses.
- [ ] **Step 5:** Commit `feat(app): lucide icons and command items`.

---

### Task 3: Toast dan dispatch `run-command`

**Files:**
- Create: `app/ui/toast.slint`
- Modify: `app/ui/main.slint`, `app/src/app.rs`

**Interfaces:**
- Consumes: `commands::{action, find, Action}`.
- Produces:
  - `Toast` (`in property <string> message;`). Tampil di tengah bawah dan hilang setelah 4 detik (Timer di Slint). Pesan baru me-reset timer. Task 11b dan plan engine memakai `MainWindow.show-toast(string)`.
  - `MainWindow`: `callback run-command(string)`, `public function show-toast(string)`.
  - `app.rs`: `fn run_command(ui: &MainWindow, st: &Rc<RefCell<AppState>>, id: &str)`. `action(id) == None` → `ui.invoke_show_toast(format!("{title} — coming soon"))`. Terjemahan string dari Rust mengikuti Task 11b.
  - Setiap `Action` memanggil handler yang sudah ada: ZoomIn → isi `on_zoom_in`, dan seterusnya. Isi closure `on!` yang ada dipindah ke fungsi bernama supaya bisa dipanggil dari dua tempat. Action yang UI-nya baru dibuat di task berikutnya (Palette, Organize, Info, ThemeToggle) sementara menampilkan toast "coming soon". Task yang membuat UI-nya mengganti cabang itu. Jangan pakai `todo!()`.
- [ ] **Step 1:** Pindahkan isi closure zoom/rotate/mode/goto/search menjadi fungsi bernama, lalu tambahkan `run_command`. Tidak ada perilaku yang berubah.
- [ ] **Step 2:** `cargo test -p my-office` → PASS (test lama tetap hijau).
- [ ] **Step 3:** Manual: panggil `run-command("tool.export")` dari tombol sementara → toast "Export a PDF — coming soon" lalu hilang ±4 detik. Hapus tombol sementara.
- [ ] **Step 4:** Commit `feat(app): toast and command dispatch`.

---

### Task 4: Bar atas dan multi-tab (mengambil Task 11b Step 2)

**Files:**
- Create: `app/ui/topbar.slint`
- Modify: `app/ui/main.slint`, `app/ui/home.slint` (hapus `RailItem` Home), `app/ui/viewer.slint` (hapus tombol Home toolbar), `app/src/app.rs` (hapus `close_other_docs` dan pemanggilnya), `app/src/tabs.rs`

**Interfaces:**
- Consumes: `Tabs`, `TabAction::{Activate, Close, NextTab}`, `forget_doc`.
- Produces:
  - `export struct TabRow { id: int /*DocId.0*/, name: string, dirty: bool }`.
  - `MainWindow`: `in property <[TabRow]> tabs; in property <int> active-tab /*DocId.0, -1 = tidak ada*/; callback activate-tab(int); callback close-tab(int);`. Tombol "+ Open" → `open-clicked()`; Home → `go-home()`; tema → `run-command("theme.toggle")`; Help → `run-command("app.help")`.
  - `app.rs`: `fn refresh_tabs(ui, st)`, dipanggil setelah setiap `TabAction` Open/Close/Activate/NextTab. `dirty` selalu `false` (diisi oleh plan engine).
- Perilaku:
  - Bar atas tampil di Home dan viewer. Tab aktif disorot hanya bila `!show-home`.
  - Klik tab → `Activate` lalu `show-home = false`.
  - ✕ → `Close` + `Request::Close` + `PageCache::drop_doc` + `forget_doc`. Tab terakhir ditutup → Home.
  - Ctrl/Cmd+W dan Ctrl+Tab lewat `run_command`.
  - Membuka file yang sudah terbuka → tab itu aktif, bukan tab baru (perilaku `Tabs` sekarang).
  - Nama tab dipotong (elide) dengan lebar maks 200px, dan tooltip berisi path lengkap.
  - `ThemeToggle`: dari `system`, pilih kebalikan dari skema yang sedang tampil (`Palette.color-scheme == dark` → `light`).
- [ ] **Step 1: Test** di `tabs.rs`: `close_active_activates_neighbour_and_last_close_empties`. Buka 3 tab, aktifkan tab 2, tutup → tab 3 aktif; tutup semua → `active == None`. Kalau test serupa sudah ada (lihat test di baris ±110), cukup tambahkan assert yang belum ada.
- [ ] **Step 2:** `cargo test -p my-office tabs` → PASS/FAIL sesuai assert baru, lalu perbaiki.
- [ ] **Step 3:** Bangun `topbar.slint` dan sambungkan. Hapus aturan satu dokumen.
- [ ] **Step 4:** Manual desktop + web: buka 3 file → 3 tab; tutup tengah; Ctrl+Tab berputar; Home lalu klik tab kembali; tema berganti.
- [ ] **Step 5:** Commit `feat(app): top bar with document tabs`.

---

### Task 5: Bar mode, Menu, Info, dan Read mode

**Files:**
- Create: `app/ui/modebar.slint`
- Modify: `app/ui/main.slint`, `app/src/tabs.rs`, `app/src/app.rs`

**Interfaces:**
- Consumes: `commands::{tools, Mode}`, `TabAction::SetMode`.
- Produces:
  - `MainWindow`: `in-out property <string> mode: "all"; callback mode-changed(string); in property <[CommandItem]> tools; in property <string> info-text; public function open-info();`.
  - `tabs.rs`: field `Tab.read_prev: Option<ViewMode>`; `TabAction::EnterRead` (simpan mode sekarang ke `read_prev` bila `None`, lalu set `TwoPage`); `TabAction::LeaveRead` (kembalikan `read_prev`, lalu `None`).
  - `app.rs`: `on_mode_changed` → set model `tools` dari `commands::tools(Mode::from_str(m))`, lalu kirim EnterRead/LeaveRead untuk tab aktif. Ganti tab saat `mode == "read"` → EnterRead untuk tab baru (tab lama tetap menyimpan `read_prev` sampai keluar Read).
- Isi Menu (PopupWindow): Open… (`file.open`), Close (`tab.close`), Home (`app.home`), Theme ▸ System/Light/Dark, About (dialog AboutSlint + versi; boleh sederhana).
- Info: PopupWindow berisi nama file, `N pages`, ukuran halaman 1 dalam `mm` (pt × 25.4/72, dibulatkan) dan `in` (2 desimal). Teks dibentuk di Rust oleh `fn info_text(d: &DocInfo) -> String`.
- Kotak "Find tools and commands" adalah tombol yang memanggil `run-command("app.palette")` dan menampilkan label shortcut.
- [ ] **Step 1: Test** di `tabs.rs`: `read_mode_restores_per_tab`. Tab A Continuous, tab B Single; EnterRead A → TwoPage; aktifkan B + EnterRead → TwoPage; LeaveRead B → Single; aktifkan A + LeaveRead → Continuous. Test di `app.rs` (atau modul uji yang ada): `info_text_a4` → memuat `"210 × 297 mm"` dan `"8.27 × 11.69 in"`.
- [ ] **Step 2:** Jalankan → FAIL.
- [ ] **Step 3:** Implementasikan.
- [ ] **Step 4:** Test → PASS. Manual: Read menyembunyikan panel (Task 6/7 mengikuti `mode`); keluar Read mengembalikan mode.
- [ ] **Step 5:** Commit `feat(app): mode bar, menu, info, read mode`.

---

### Task 6: Panel kiri All tools dan toolbar melayang (Select/Hand)

**Files:**
- Create: `app/ui/toolspanel.slint`, `app/ui/toolstrip.slint`
- Modify: `app/ui/viewer.slint` (`DocumentView`: `in property <bool> hand;`), `app/ui/main.slint`

**Interfaces:**
- Consumes: `tools` model (Task 5), `run-command`.
- Produces:
  - `MainWindow`: `in-out property <bool> left-open: true; in-out property <string> tool: "select";`.
  - Panel kiri ±280px: judul "All tools" + ✕ (`left-open = false`), baris ikon berwarna (`tint`) + judul. Item "Segera" ber-opacity 0.45, dengan tooltip dan klik sesuai Global Constraints. Ada tautan "View more" → `run-command("app.palette")`. Disembunyikan saat `mode == "read"`, saat Organize terbuka, atau saat `left-open` false. Klik tab mode (bukan Read) saat panel tertutup membuka panel lagi.
  - Toolbar melayang: kartu vertikal (radius 8px, bayangan ringan) di kiri atas `DocumentView`, berisi Select, Hand, lalu 4 ikon anotasi yang memanggil `run-command("annot.*")` (Segera). Disembunyikan di Read dan Organize.
  - Hand: saat `hand`, kursor `grab`/`grabbing`; drag mengubah `scroll-y` dan `content-x` ScrollView; `pointer-down/move/up` ke Rust tidak dikirim (tidak ada seleksi teks).
- [ ] **Step 1:** Bangun panel + toolbar dan sambungkan.
- [ ] **Step 2:** Manual: drag dengan Hand menggulir vertikal; pada zoom 300% juga menggulir horizontal; Select tetap bisa menyeleksi dan menyalin teks.
- [ ] **Step 3:** Commit `feat(app): tools panel and floating tool strip`.

---

### Task 7: Rail kanan, panel kanan, dan kontrol halaman

**Files:**
- Create: `app/ui/rail.slint`, `app/ui/rightpanel.slint`
- Modify: `app/ui/sidebar.slint` (pecah `Sidebar` menjadi `ThumbList` dan `OutlineList`; isi dan logika virtual list tetap), `app/ui/viewer.slint` (hapus `Toolbar` dan `StatusBar`), `app/ui/main.slint`

**Interfaces:**
- Consumes: properti `thumbs`, `outline`, `active-page`, `thumb-row-height`, `thumbs-scroll-y`, `thumbs-view-height`, callback `navigate`, `toggle-outline`, `thumbs-viewport-changed`, `goto-page`, `page`, `page-count`, `zoom-percent`. Nama tidak berubah, jadi Rust tidak perlu diubah kecuali penghapusan `on_zoom_set`/`on_mode_set` bila tidak lagi dipakai Slint (pindah ke `run_command`).
- Produces:
  - `MainWindow`: `in-out property <string> right-panel: "" /* "" | "comments" | "bookmarks" | "pages" | "form" | "layers" | "attachments" */;`.
  - Rail ±48px. Ikon atas: Comments, Bookmarks, Pages, Form, Layers, Attachments. Klik ikon yang aktif menutup panel. Panel Comments/Form/Layers/Attachments menampilkan keadaan kosong "<Judul> — coming soon"; ikon tetap aktif agar panel bisa dibuka. Bawah: `LineEdit` halaman (lebar 40px) di atas teks total, ▲/▼ (`page.prev/next`), teks `zoom-percent%`, tombol mode tampilan (PopupWindow Single/Continuous/Two pages → `run-command`), Fit (bergantian `view.fit-width`/`view.fit-page`; ingat pilihan terakhir di properti Slint), Rotate, Zoom in, Zoom out.
  - Panel kanan ±320px dengan judul + ✕. Pages = `ThumbList`; Bookmarks = `OutlineList` (keadaan kosong "No bookmarks" bila outline kosong).
  - Aturan lebar: bila `root.width < 1100px`, membuka panel kanan → `left-open = false`, dan membuka panel kiri → `right-panel = ""`.
  - Default saat dokumen dibuka: `mode = "all"`, `left-open = true`, `right-panel = ""`.
- [ ] **Step 1:** Bangun dan sambungkan. Hapus `Toolbar`/`StatusBar` beserta referensinya.
- [ ] **Step 2:** `cargo test -p my-office` → PASS (termasuk test UI `i-slint-backend-testing` yang ada; sesuaikan selector yang mengacu ke toolbar lama).
- [ ] **Step 3:** Manual: thumbnail tetap dirender saat digulir (virtual); outline bisa dibuka-tutup dengan keyboard; ketik nomor halaman + Enter berpindah halaman; jendela 800×600 tidak pecah.
- [ ] **Step 4:** Commit `feat(app): right rail, side panels, page controls`.

---

### Task 8: Palette perintah ⌘K

**Files:**
- Create: `app/ui/palette.slint`
- Modify: `app/src/shortcuts.rs`, `app/ui/main.slint`, `app/src/app.rs`

**Interfaces:**
- Consumes: `commands::filter`, `icons` item builder, `run-command`.
- Produces:
  - `Shortcut::Palette` untuk `resolve("k", true, _)`.
  - `MainWindow`: `in property <[CommandItem]> palette-items; callback palette-query-changed(string); public function open-palette();`.
  - Pop-up lebar 640px di tengah atas area dokumen. Isinya `LineEdit` (fokus otomatis, query dikosongkan saat dibuka) dan daftar maks 12 baris terlihat (gulir). Setiap baris berisi ikon, judul, dan kategori rata kanan; baris yang tidak aktif abu-abu (opacity 0.45). ↑/↓ memindah sorotan, Enter → `run-command(id)` lalu tutup (yang Segera → toast, palette tetap ditutup), Esc/klik di luar → tutup dan fokus kembali ke `keys`. Hanya bisa dibuka saat `!show-home`.
- [ ] **Step 1: Test** di `shortcuts.rs`: `resolve("k", true, false) == Some(Palette)` dan `resolve("K", true, true) == Some(Palette)`.
- [ ] **Step 2:** → FAIL, implementasikan, → PASS.
- [ ] **Step 3:** Bangun palette dan sambungkan `Action::Palette`.
- [ ] **Step 4:** Manual: ketik "page" → hasil seperti screenshot `03-command-palette` (urutan mengikuti daftar, item Segera abu-abu); Enter pada "Rotate view" memutar tampilan; di web, catat apakah Ctrl/Cmd+K sampai ke kanvas (Chrome, Firefox, Safari). Bila browser mengambilnya, tulis catatan di spec dan biarkan; kotak cari tetap membuka palette.
- [ ] **Step 5:** Commit `feat(app): command palette`.

---

### Task 9: Grid Organize pages

**Files:**
- Create: `app/src/organize.rs`, `app/ui/organize.slint`
- Modify: `app/src/lib.rs`, `app/src/app.rs`, `app/ui/main.slint`

**Interfaces:**
- Produces:
  - `pub struct Selection { pages: BTreeSet<u16>, anchor: Option<u16> }` dengan:
    - `fn click(&mut self, page: u16, toggle: bool /*Ctrl/Cmd*/, range: bool /*Shift*/)`. Klik biasa = hanya `page` (anchor = page). Toggle = tambah/lepas (anchor = page). Range = semua dari anchor sampai page (anchor tetap; tanpa anchor = klik biasa).
    - `fn pages(&self) -> Vec<u16>` (urut), `fn clear(&mut self)`.
  - Slint: `export struct GridItem { index: int, image: image, loaded: bool, selected: bool }`. `MainWindow`: `in-out property <bool> organize-open; in property <[GridItem]> grid; in property <int> selected-count; callback grid-click(int, bool, bool); callback grid-open(int); callback grid-viewport-changed(length /*scroll-y*/, length /*w*/, length /*h*/);`.
  - Grid: sel 180×240 (thumbnail ±160×210 + label nomor halaman 1..N), jumlah kolom = `floor(lebar / 196px)`. Rust merender hanya baris yang terlihat ± 1 baris. Untuk render dipakai `PageKey` dengan skala dari lebar 160px dan cache `PageCache` yang sama, mengikuti pola `refresh_thumbs`.
  - Header: "N pages selected" (atau "Organize pages" bila 0), ikon rotate kiri/kanan, delete, insert, extract, split (`run-command("page.*")` → Segera), panah ‹ › (halaman pilihan sebelumnya/berikutnya; boleh nonaktif), dan "Close". Esc = Close.
  - Klik dua kali → `goto_page` + tutup grid.
  - Terbuka lewat `Action::Organize`. Organize menyembunyikan toolbar melayang dan panel kiri, sedangkan rail tetap tampil.
- [ ] **Step 1: Test** di `organize.rs`: `plain_click_selects_one`, `toggle_adds_and_removes`, `shift_selects_range_from_anchor` (klik 2, shift-klik 5 → [2,3,4,5]; shift-klik 0 → [0,1,2]), `shift_without_anchor_is_plain`.
- [ ] **Step 2:** → FAIL, implementasikan `Selection`, → PASS.
- [ ] **Step 3:** Bangun grid dan sambungkan.
- [ ] **Step 4:** Manual: tampilan seperti screenshot `02-organize-pages`; dokumen besar tetap lancar digulir (`MYOFFICE_DEBUG=1`: hanya baris terlihat yang dirender).
- [ ] **Step 5:** Commit `feat(app): organize pages grid`.

---

### Task 10: Uji terima layout

**Files:**
- Modify: `docs/superpowers/specs/2026-12-07-editor-layout-design.md` (catatan hasil cek Ctrl+K web, bila ada)

- [ ] **Step 1:** `cargo test --workspace` → PASS; `cargo clippy --workspace -- -D warnings` → bersih; `trunk build` di `web/` → sukses.
- [ ] **Step 2:** Manual desktop (macOS; Windows bila ada) dan web, masing-masing dalam tema light dan dark, membandingkan dengan keempat screenshot: Home dengan bar atas; 2+ tab; All tools/Edit/Convert/E-Sign memfilter panel; Read = dua halaman tanpa panel; Organize; palette; seluruh item Segera memberi tooltip dan toast; jendela 800×600.
- [ ] **Step 3:** Seluruh app bisa dipakai dengan keyboard untuk alur viewer: Tab ke bar, Ctrl/Cmd+K, panah, Enter, Esc.
- [ ] **Step 4:** Commit `docs: editor layout acceptance notes` (bila ada perubahan).
