# Desain: Layout layar editor/viewer PDF

Tanggal: 2026-12-07 · Status: disetujui user (2026-12-07)

## Maksud

Layar viewer sekarang masih sederhana: satu toolbar berisi ComboBox (zoom, mode, tema), sidebar thumbnail/outline 152px, dan status bar di bawah. User ingin tampilannya **semirip mungkin dengan screenshot referensi** (editor PDF modern: bar tab di atas, bar mode dengan ⌘K, panel All tools, toolbar alat melayang, panel Comments, rail ikon kanan, mode Organize, mode Read).

Screenshot referensi disimpan di `docs/superpowers/specs/assets/editor-layout/`: `01-all-tools-comments` (layout utama), `02-organize-pages`, `03-command-palette`, dan `04-read-dark`. Semua yang di desain ini disebut "referensi" mengacu ke keempat file itu.

Fase ini membangun **kerangka penuhnya**. Yang berfungsi hanya fitur viewer fase 1. Semua fitur fase 2 (anotasi, form, tanda tangan, kelola halaman, simpan, cetak) sudah punya tempat di layar, tetapi tampil abu-abu dengan label **"Segera"**. Dengan begitu, fase 2 cukup mengisi tempat yang sudah ada tanpa merombak layout lagi.

Desain ini harus selaras dengan plan Home (`docs/superpowers/plans/2026-12-07-home-dashboard.md`) dan Task 11b (multi-tab). Tombol Home dan tab dokumen pindah ke bar atas, menggantikan tombol Home di toolbar viewer.

## Tujuan

1. **Bar atas** (tinggi ±40px, juga tampil di layar Home):
   - Kiri: tombol Home, lalu tab dokumen (ikon, nama, tombol ✕), lalu tombol **"+ Open"**.
   - Kanan: tombol Help ("Segera") dan tombol tema (matahari/bulan).
2. **Bar mode** (tampil hanya di layar dokumen):
   - Kiri: tombol **Menu**, lalu tab mode **All tools / Read / Edit / Convert / E-Sign**.
   - Kanan: kotak **"Find tools and commands"** dengan hint ⌘K (Ctrl+K di Windows/web non-Mac), lalu tombol **Info**, **Save** ("Segera"), dan **Print** ("Segera").
3. **Panel kiri "All tools"** (±280px, bisa ditutup ✕): daftar alat dengan ikon berwarna, sesuai urutan referensi: Export a PDF, Fill & Sign, Edit a PDF, Create a PDF, Combine files, Organize pages, Add comments, Scan & OCR, Protect a PDF, Redact a PDF, Compress a PDF, Prepare a form, Add a stamp, Use a certificate, lalu tautan **View more** (membuka palette ⌘K tanpa kata kunci).
4. **Toolbar alat melayang**: kartu vertikal di kiri atas area dokumen, berisi Select, Hand, Comment, Highlight, Pen, dan Draw.
5. **Rail ikon kanan** (±48px):
   - Atas: Comments, Bookmarks, Pages, Form, Layers, Attachments. Tiap ikon membuka atau menutup panel kanan.
   - Bawah: kotak nomor halaman / total, tombol naik/turun, zoom %, tombol mode tampilan, Fit, Rotate, Zoom in, dan Zoom out.
6. **Panel kanan** (±320px, bisa ditutup ✕), isinya bergantung pada ikon rail yang aktif.
7. **Palette perintah ⌘K**: pop-up melayang di tengah atas area dokumen. Isinya kotak ketik dan daftar hasil (ikon, nama, kategori di kanan). Perintah yang belum ada tampil abu-abu.
8. **Mode Organize pages**: area dokumen diganti grid thumbnail yang bisa dipilih lebih dari satu halaman. Header grid berisi "N pages selected", aksi rotate kiri/kanan, delete, insert, extract, split, dan tombol **Close**.
9. **Mode Read**: panel kiri, toolbar melayang, dan panel kanan disembunyikan. Mode tampilan berpindah ke dua halaman berdampingan. Tema gelap tetap bekerja seperti sekarang (halaman PDF tetap putih).
10. Semua warna mengikuti `Palette`, jadi light, dark, dan System tetap berfungsi seperti sekarang.

## Yang aktif dan yang "Segera" di fase ini

| Bagian | Aktif | "Segera" |
|---|---|---|
| Bar atas | Home, tab (satu dokumen; ✕ menutup lalu kembali ke Home), + Open, tema | Help |
| Bar mode | Menu, semua tab mode, ⌘K, Info | Save, Print |
| All tools | Organize pages (membuka grid), View more | Semua alat lain |
| Toolbar melayang | Select (seleksi teks seperti sekarang), Hand (geser dengan drag) | Comment, Highlight, Pen, Draw |
| Rail atas | Bookmarks (outline), Pages (thumbnail) | Comments, Form, Layers, Attachments |
| Rail bawah | Semuanya (memakai logika zoom/rotate/mode/goto yang sudah ada) | — |
| Organize | Memilih halaman, Close, klik dua kali membuka halaman di viewer | Rotate, delete, insert, extract, split |
| Palette ⌘K | Perintah viewer (zoom, rotate, mode, cari teks, buka, tutup, tema, halaman pertama/terakhir, Organize) | Perintah fase 2, tetap ditampilkan agar user tahu fiturnya akan datang |

**Perilaku "Segera":** item abu-abu tetap bisa di-hover dan diklik. Hover menampilkan tooltip "Segera". Klik menampilkan toast singkat, misalnya "Fill & Sign — segera hadir". Item tidak boleh diam saja saat diklik (anti-tujuan dari spec Home).

## Bukan tujuan (fase ini)

- Membaca komentar atau form field yang sudah ada di file. Karena itu panel Comments berisi keadaan kosong "Komentar — segera hadir", dan **banner form ("Highlight fields") belum dibuat**, karena belum ada data untuk memunculkannya. Banner dibangun di fase 2 bersamaan dengan pendeteksian form.
- Label halaman PDF (Cover, i, ii). Grid Organize memakai nomor halaman 1..N.
- Multi-tab sungguhan dan drag tab. Itu bagian Task 11b; bar tab di fase ini menampilkan satu tab.
- Mengubah atau menyimpan isi PDF dalam bentuk apa pun.
- Menyesuaikan urutan atau isi panel All tools oleh user.

## Anti-tujuan

- Layout yang pecah di jendela minimum (800×600). Lihat aturan lebar di bawah.
- Fitur fase 1 yang sekarang jalan menjadi tidak bisa diakses, misalnya mode tampilan, pilihan tema System, pencarian teks, atau shortcut keyboard.
- Daftar perintah yang terduplikasi. Palette, All tools, dan tombol harus membaca satu sumber yang sama.

## Kendala

- Stack tetap: Rust + Slint + PDFium. Satu kode UI untuk desktop dan wasm32.
- `pdf-core` belum punya jalur tulis. Semua yang mengubah dokumen ditunda ke fase 2.
- **Bentrok file:** sesi dashboard Home sedang mengubah `main.slint`, `app.rs`, dan file lain. Implementasi desain ini **baru boleh dimulai setelah plan Home selesai (Task 6)**, dan dibangun di atas hasilnya.
- Slint tidak punya set ikon bawaan.

## Pendekatan yang dipertimbangkan

| | Pendekatan | Trade-off |
|---|---|---|
| **1 (dipilih)** | Satu daftar perintah di Rust (`app/src/commands.rs`) menjadi sumber palette, All tools, dan tombol. UI dipecah menjadi komponen Slint per area. | Ada sedikit kerja di awal. Mengaktifkan fitur fase 2 cukup mengubah status satu entri, dan filter palette bisa diuji dengan unit test. |
| 2 | Daftar statis ditulis di `.slint`, Rust hanya menerima nama perintah. | Lebih cepat di awal. Daftar terduplikasi di palette dan panel, status "Segera" tersebar, dan pencarian sulit diuji. |

Soal cakupan, user memilih **kerangka penuh, hanya viewer yang aktif** (opsi A). Opsi C (ditambah membaca komentar dan form yang sudah ada) dan opsi B (minimal tanpa panel) ditolak. Soal cara membangun, user memilih **pendekatan 1**.

## Keputusan cara

### Daftar perintah (`app/src/commands.rs`)

- Setiap entri berisi: `id` (string stabil, misalnya `"zoom.in"`), judul, kategori (teks kanan di palette, misalnya "Pages", "Organize pages", "View"), nama ikon, shortcut (teks tampilan, opsional), `enabled: bool`, dan flag `in_all_tools` beserta urutannya.
- Setiap entri juga punya field `modes`, yaitu daftar tab mode tempat alat itu muncul di panel kiri *(keputusan Claude, mengikuti pengelompokan editor PDF umumnya)*. Satu alat boleh ada di beberapa mode, dan *All tools* menampilkan semuanya.
  - **Edit:** Edit a PDF, Organize pages, Add comments, Redact a PDF, Add a stamp, Compress a PDF, Scan & OCR.
  - **Convert:** Export a PDF, Create a PDF, Combine files, Scan & OCR, Compress a PDF.
  - **E-Sign:** Fill & Sign, Prepare a form, Use a certificate, Protect a PDF.
- Rust mengirim model `[CommandItem]` ke Slint. Slint memanggil satu callback, `run-command(id)`. Rust menjalankan `match id`, lalu memanggil handler yang sudah ada (`on_zoom_in`, `act(...)`, `goto_page`, dan seterusnya, tanpa logika baru). Id yang `enabled: false` menghasilkan toast "Segera".
- **Filter palette** dijalankan di Rust: cocokkan substring tanpa beda huruf besar/kecil pada judul dan kategori, dengan urutan mengikuti daftar. Kata kunci kosong menampilkan semua perintah.
- `shortcuts.rs` tetap memegang pemetaan tombol keyboard. Ditambah `Ctrl/Cmd+K` → buka palette. Teks shortcut di palette diambil dari daftar perintah.
- Test: (a) filter, (b) setiap id yang `enabled` punya cabang di dispatch (tidak jatuh ke default), (c) setiap entri All tools ada di daftar.

### Komponen Slint (di `app/ui/`)

`topbar.slint` (bar atas + tab), `modebar.slint` (Menu, tab mode, kotak cari, Info/Save/Print), `toolspanel.slint`, `toolstrip.slint` (toolbar melayang), `rail.slint` (ikon + kontrol halaman), `rightpanel.slint`, `palette.slint`, `organize.slint`. `main.slint` hanya merakit dan menyimpan state UI: mode aktif, panel kiri terbuka atau tidak, panel kanan aktif, palette terbuka atau tidak.

`Toolbar` dan `StatusBar` lama dihapus karena fungsinya pindah ke rail dan menu. `Sidebar` dipecah: daftar thumbnail menjadi isi panel "Pages", outline menjadi isi panel "Bookmarks". Logika virtual list thumbnail dan `thumbs-viewport-changed` tetap dipakai apa adanya.

### Ikon

SVG dari **Lucide** (lisensi ISC, cocok dengan gaya referensi), disimpan di `app/ui/icons/` dan diwarnai dengan `colorize: Palette.foreground`. Ikon All tools diberi warna aksen per alat seperti di referensi. Lisensi ISC dicatat di file atribusi bersama AboutSlint.

### Perilaku per bagian (keputusan Claude, bisa dikoreksi)

- **Tab mode:**
  - *All tools*: panel kiri berisi semua alat.
  - *Edit / Convert / E-Sign*: panel kiri yang sama, difilter ke kategori itu. Isinya hampir semua "Segera".
  - *Read*: lihat Tujuan 9. Keluar dari Read mengembalikan panel dan mode tampilan sebelumnya.
- **Menu** (drop-down): Open…, Close, Home, Theme ▸ System / Light / Dark, dan About. Pilihan **System** dipertahankan di sini karena tombol tema di bar atas hanya berganti antara Light dan Dark (dari System, klik pertama memilih kebalikan dari tema yang sedang tampil).
- **Info:** pop-up ringkas berisi nama file, jumlah halaman, dan ukuran halaman pertama (mm dan inci). Datanya dari `DocInfo` yang sudah ada.
- **Kotak "Find tools and commands"** membuka palette. Pencarian **teks dokumen** tetap memakai `SearchBar` yang sekarang (Ctrl/Cmd+F), dan muncul di atas area dokumen seperti sekarang. Di palette tersedia perintah "Search text".
- **Tombol mode tampilan di rail** membuka menu kecil Single / Continuous / Two pages, menggantikan ComboBox lama. **Fit** berganti antara Fit width dan Fit page.
- **Hand tool:** drag menggeser `scroll-y` (dan scroll horizontal bila halaman lebih lebar dari layar). Select adalah perilaku yang sekarang. Pilihan alat tidak disimpan ke settings.
- **Organize:**
  - Klik memilih satu halaman, Ctrl/Cmd+klik menambah atau melepas pilihan, Shift+klik memilih rentang.
  - Ukuran thumbnail lebih besar dari sidebar (±160×210), memakai cache render thumbnail yang sama.
  - Klik dua kali membuka halaman itu di viewer lalu menutup grid. Esc atau Close menutup grid.
  - Logika seleksi dibuat sebagai fungsi Rust murni dan diberi unit test.
- **Aturan lebar:** di bawah ±1100px, membuka panel kanan menutup panel kiri dan sebaliknya. Toolbar melayang selalu tampil kecuali di mode Read dan Organize.
- **Default saat dokumen dibuka:** mode All tools, panel kiri terbuka, panel kanan tertutup. Mode dan panel tidak disimpan antar sesi.
- **Layar Home:** bar atas tetap tampil dengan tombol Home aktif. Tab dokumen juga tampil bila ada dokumen terbuka. Tombol Home di toolbar viewer dari plan Home dihapus. Rail modul di layar Home (PDF, Docs, Sheets, Slides) tetap ada, tetapi **item Home-nya dihapus** karena sudah diwakili tombol Home di bar atas *(keputusan Claude)*. Item PDF tetap berfungsi sebagai jalan kembali ke dokumen. Penyesuaian ini dicatat untuk Task 11b.
- **Ctrl/Cmd+K di web:** sebagian browser memakai kombinasi ini untuk fungsinya sendiri. Ini perlu dicek saat membangun. Kalau browser mengambilnya, palette tetap bisa dibuka dengan mengklik kotak "Find tools and commands", dan itu cukup untuk fase ini. *Catatan build (2026-12-07, Task 8):* di Chrome lewat alat browser otomatis, event keydown Ctrl+K/Cmd+K sampai ke kanvas (tidak di-`preventDefault` browser), tetapi tidak ada shortcut Ctrl apa pun (termasuk Ctrl+R) yang jalan di web, sedangkan End jalan. Kemungkinan besar ini artefak tombol sintetis dari alat itu. Perlu dicek dengan keyboard sungguhan di Chrome, Firefox, dan Safari. Kotak cari sudah terbukti membuka palette.

## Hubungan dengan plan lain

- **Plan Home:** harus selesai lebih dulu. Desain ini mengambil alih tombol Home dan menaruhnya di bar atas. Plan implementasi desain ini baru ditulis setelah plan Home selesai, supaya nama file dan callback mengacu ke kode yang sudah jadi, bukan ke rencana di atas kertas.
- **Task 11b:** tinggal mengisi bar tab dengan banyak tab (model `tabs.rs` sudah ada), menambahkan Ctrl+Tab, dan mengubah ✕ agar menutup satu tab saja. Layout tidak perlu diubah.
- **Fase 2:** mengubah `enabled` entri perintah, mengisi panel Comments, Form, Layers, dan Attachments, menambahkan banner form, dan menyambungkan aksi Organize serta toolbar anotasi.

## Diserahkan ke builder

- Ukuran, padding, radius, dan bayangan yang persis. Acuannya screenshot referensi user, dengan warna dari `Palette`.
- Cara memuat SVG dari Rust ke model, misalnya `include_bytes!` + `Image::load_from_svg_data` (berjalan juga di wasm), atau pemetaan nama ke `@image-url` di Slint.
- Nama properti dan callback Slint, dan bentuk struct `CommandItem`.
- Animasi (boleh tidak ada).
- Cara toast ditampilkan (cukup satu `Text` melayang yang hilang sendiri).
- Test: unit test untuk daftar perintah (filter, dispatch, All tools) dan seleksi Organize. UI dicek manual di desktop (macOS dan Windows bila ada) dan web, dalam tema light dan dark, serta di jendela 800×600.

## Hasil uji terima (2026-12-07, web saja)

Dicek di web (trunk serve, Chrome di panel browser), 800×600, tema light dan dark. Desktop GUI tidak dicek, sesuai arahan user (cek manual hanya di web).

- Lulus: Home dengan bar atas; 2 tab; All tools/Edit memfilter panel; Read = dua halaman tanpa panel; Organize (grid, pilih, klik dua kali → halaman yang benar); palette (filter, Enter menjalankan perintah); item Segera memberi tooltip dan toast; tema dark di semua panel; jendela 800×600.
- Belum terbukti: shortcut Ctrl/Cmd (lihat catatan Ctrl+K di atas) dan shift/ctrl-klik di grid Organize. Keduanya perlu dicoba dengan keyboard dan mouse sungguhan.
- Catatan kecil untuk nanti: kotak nomor halaman di rail hanya menampilkan tombol hapus "✕" saat difokus; sebagian besar kontrol tidak punya cincin fokus yang terlihat; toast di tema dark kurang kontras; grid Organize membuat sel untuk semua halaman (gambar saja yang divirtualisasi), cukup sampai ±1–2 ribu halaman.
