# Desain: Dashboard Home (Task 11a)

Tanggal: 2026-12-07 · Status: disetujui user, diimplementasikan (11a)

## Maksud

Aplikasi sekarang langsung membuka viewer kosong ("0 of 0"). User ingin layar awal ala WPS Office: tempat **membuat file baru** dan **melihat daftar file yang pernah dibuat/dibuka**, lalu membukanya dengan satu klik. Berlaku untuk **desktop dan web**. Ini memecah Task 11 di plan fase 1 (`docs/superpowers/plans/2026-12-07-pdf-editor-phase1-viewer.md`): 11a = dashboard (dokumen ini), 11b = multi-tab, dialog password, drag-and-drop, i18n.

## Tujuan

- Layar Home tampil saat start bila tidak ada file dari argumen CLI.
- Rail modul kiri: Home, PDF aktif; Docs, Sheets, Slides abu-abu dengan label "Segera".
- Tombol **New**: menu PDF / Docs / Sheets / Slides; hanya **PDF kosong** yang aktif.
- Tombol **Open**: desktop `rfd::FileDialog` (filter pdf); web `<input id="file">` yang sudah ada.
- Daftar **Recent** dikelompokkan **Today / Within 7 days / Within 30 days / Older**, kolom: ikon tipe, nama, lokasi, waktu terakhir dibuka, ukuran.
- Kotak **cari** menyaring daftar Recent berdasarkan nama (tanpa beda huruf besar/kecil).
- Klik baris Recent → buka di viewer. Tombol **Home** di toolbar viewer → kembali ke dashboard (dokumen tetap terbuka di memori).
- Setiap file yang berhasil dibuka/dibuat masuk Recent.

## Bukan tujuan (fase ini)

Cloud/WPS Drive, Starred, Shared, Label, Recycle Bin, AI, panel File Information, kuota/upgrade, menu klik-kanan pada baris, multi-tab, dialog password, drag-and-drop, terjemahan, unduh PDF baru di web.

## Anti-tujuan

- File user di web **tidak pernah keluar dari browser** (tanpa server).
- Daftar Recent rusak/hilang tidak boleh membuat app gagal start (perilaku `load_recent` sekarang dipertahankan).
- Tombol nonaktif harus jelas nonaktif ("Segera"), bukan diam saat diklik.

## Kendala

- Stack tetap: Rust + Slint + PDFium (lihat memori proyek / plan fase 1). Tidak ada React/Tauri.
- Satu kode UI untuk desktop dan wasm32; perbedaan platform di Rust (`cfg(target_arch)`) dan `web/index.html`.
- Lisensi dependensi baru harus non-AGPL (`rfd` MIT — sudah tercantum di plan fase 1).

## Pendekatan yang dipertimbangkan

| | Pendekatan | Trade-off |
|---|---|---|
| **A (dipilih)** | Pecah Task 11; dashboard dulu, tab/password/DnD/i18n di 11b | Cepat bisa dicoba, potongan kecil; tombol Home disesuaikan sedikit saat tab masuk |
| B | Task 11 utuh dengan desain dashboard | Semua alur Open final sekaligus; lebih lama dan review lebih berat |

User memilih **A**. Untuk "New" user memilih: menu 4 tipe, hanya PDF aktif (bukan menunda New, bukan langsung bangun editor).

## Keputusan cara (dari percakapan)

- **PDF kosong:** fungsi baru di `pdf-core` membuat 1 halaman A4 kosong lewat PDFium dan mengembalikan bytes.
  - Desktop: dialog Save `rfd` (nama default `Untitled.pdf`), tulis file, buka, masuk Recent. Batal → tidak terjadi apa-apa.
  - Web: bytes langsung dibuka sebagai `Untitled.pdf` dan disimpan ke Recent browser.
- **Recent desktop:** `app/src/recent.rs` yang ada (`dirs::data_dir()/my-office/recent.json`, maks 10). Lokasi = folder induk (disingkat `~`), ukuran dibaca dari metadata file saat tampil.
- **Recent web:** file disimpan utuh (bytes) di **IndexedDB** (localStorage ~5 MB terlalu kecil), maks 10 file terbaru; lokasi tampil "Browser". Klik → bytes dibaca dari IndexedDB lalu `open_pdf(name, bytes)`. Kode IndexedDB ada di `web/index.html` (JS), Rust hanya meminta daftar/pembukaan lewat fungsi yang diekspor.
- **Siapa menulis ke IndexedDB** *(keputusan Claude)*: Rust, lewat fungsi JS yang dipanggil setelah `Response::Opened` sukses (bytes disimpan sementara sampai hasil open datang). File rusak/terenkripsi yang gagal dibuka tidak masuk Recent. PDF kosong lewat jalur yang sama.
- **Kunci entri web** *(keputusan Claude)*: hash isi file (sama seperti `DocStore::open_bytes`). Nama boleh kembar; file yang sama dibuka ulang naik ke atas, bukan duplikat. PDF kosong baru diberi nama `Untitled.pdf`, `Untitled 2.pdf`, dst. bila nama sudah ada di daftar.
- **Satu dokumen saja sampai 11b** *(keputusan Claude)*: membuka file lain dari Home menutup dokumen sebelumnya (`Request::Close` + bersihkan cache), supaya tidak ada tab tersembunyi yang menahan memori. 11b mengganti ini dengan multi-tab.
- **Item "PDF" di rail** *(keputusan Claude)*: bila ada dokumen terbuka → kembali ke viewer; bila tidak → nonaktif. Viewer kosong "0 of 0" tidak bisa dicapai lagi.
- **Web sebelum PDFium siap** *(keputusan Claude)*: New, Open, dan baris Recent nonaktif dengan teks "Memuat mesin PDF…" sampai `pdfium_ready`.
- **Pengelompokan waktu** dihitung dari `opened_at_ms` terhadap jam lokal: Today = sejak tengah malam hari ini.

## Diserahkan ke builder

- Bentuk struct baris Slint (`RecentRow`) dan cara mengganti layar (properti `show-home` di `MainWindow` sudah cukup).
- Nama fungsi ekspor wasm untuk daftar recent web.
- Format teks waktu ("13:57" untuk hari ini, `yyyy-mm-dd` selain itu) dan ukuran (KB/MB).
- Tampilan persis (warna ikuti `Palette` agar light/dark tetap jalan); referensi visual: screenshot WPS dari user.
- Test: pengelompokan waktu, filter cari, dan pembuatan PDF kosong (1 halaman, ukuran A4) mendapat unit test; UI dicek manual di desktop dan web.
