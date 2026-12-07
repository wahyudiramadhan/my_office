# Desain: Engine editor PDF (dibangun sendiri, meniru perilaku PdfCraft)

Tanggal: 2026-12-07 · Status: disetujui user (2026-12-07)

## Maksud

User ingin engine editor yang **perilakunya seperti PdfCraft** (github.com/storytold/pdfcraft), yaitu aplikasi yang tampil di screenshot referensi layout editor. Engine-nya harus kita bangun **sendiri** di stack yang sudah ada (Rust + Slint + PDFium lewat `pdfium-render`). Kita **tidak** memasang `pdfcraft-engine` sebagai dependensi dan **tidak** menyalin atau menerjemahkan kodenya. Keputusan user, 2026-12-07: "saya hanya mau niru engine nya, jangan benar-benar ambil".

Desain ini melengkapi `2026-12-07-editor-layout-design.md` (layout, sudah disetujui) dan menggantikan rencana fase 1 yang lama untuk memakai jalur tulis "qpdf/lopdf" (plan fase 1, bagian "Di luar plan ini").

## Aturan clean-room

- Sumber yang boleh dibaca dari PdfCraft hanya README, dokumen publik, dan perilaku aplikasinya. **File sumbernya (`crates/*/src`) tidak dibaca** oleh siapa pun yang menulis engine ini.
- Semua desain diturunkan dari spesifikasi PDF (ISO 32000), dokumentasi PDFium dan `pdfium-render`, dan dokumen ini.
- Nama modul, tipe, dan teks UI kita tulis sendiri. Nama dan logo ArtCraft/PdfCraft tidak dipakai.

## Perilaku yang ditiru (dari README PdfCraft)

1. **Satu pintu (façade):** UI hanya berbicara ke satu API dokumen. UI tidak pernah memanggil PDFium langsung.
2. **Edit tidak merusak file asli:** setiap perubahan ditulis sebagai *revisi tambahan* (incremental update) di belakang byte asli. Simpan biasa juga hanya menambah revisi.
3. **Yang tampil = yang tersimpan:** setelah setiap edit, tampilan dirender ulang dari file hasil tulis itu sendiri, bukan dari keadaan di memori yang mungkin berbeda.
4. **Undo dalam:** setiap edit bisa dibatalkan berurutan, dan bisa di-redo.
5. **Tulis atomik:** simpan ke file sementara, lalu ganti nama. File tidak pernah setengah tertulis.
6. **Katalog alat:** daftar alat dan perintah ada di satu tempat. Di sisi kita, ini sudah dirancang sebagai `app/src/commands.rs` di spec layout.

## Tujuan

- `pdf-core` mendapat API sesi dokumen: `edit(op)`, `undo()`, `redo()`, `can_undo/redo`, `is_dirty`, `save()`, dan `save_as(path)`, ditambah operasi per fitur.
- Fondasi ini dipakai semua fitur fase 2: anotasi (catatan, highlight/underline/strikeout, ink, text box, stamp), mengisi form, kelola halaman (rotate, delete, insert dari file, extract, split, combine), dan simpan.
- Desktop dan web memakai kode yang sama. Di web, simpan berarti unduh dan memperbarui Recent di IndexedDB.

## Bukan tujuan

- Menulis parser, renderer, atau penulis PDF sendiri. PDFium sudah mengerjakan semuanya.
- Edit teks asli di halaman (reflow), OCR, redaksi sungguhan, dan tanda tangan digital bersertifikat. Itu fitur P1 dengan plan masing-masing.
- Menyamai cakupan PdfCraft (export Word, XFA, MCP, dan lain-lain).

## Anti-tujuan

- File asli user rusak atau terpotong karena simpan gagal atau app crash.
- Undo yang diam-diam tidak mengembalikan keadaan persis.
- Kode atau struktur yang bisa dibuktikan sebagai terjemahan dari kode PdfCraft.

## Pendekatan yang dipertimbangkan

| | Pendekatan | Trade-off |
|---|---|---|
| **A (saran)** | Edit lewat API tulis PDFium (`pdfium-render` untuk anotasi, form, dan halaman, ditambah binding mentah `FPDF_SaveAsCopy` dengan flag `FPDF_INCREMENTAL`), lalu riwayat revisi disimpan di satu buffer byte. | Satu model objek (PDFium) untuk render dan tulis, tanpa dependensi baru. Ada batasan: hanya bisa mengedit apa yang didukung API PDFium, dan dokumen harus dibuka ulang setelah setiap edit. |
| B | PDFium hanya untuk render, sedangkan penulisan memakai `lopdf` (MIT) di atas byte PDF. | Kontrol penuh atas objek PDF. Tapi ada dua model objek yang harus selalu sinkron, appearance stream anotasi harus dibuat sendiri, dan pekerjaannya jauh lebih banyak. |
| C | Menulis engine COS sendiri dari nol seperti PdfCraft. | Paling mirip PdfCraft, tetapi butuh waktu berbulan-bulan dan bertentangan dengan alasan memakai PDFium. |

## Rancangan (pendekatan A)

### Model edit: tumpukan revisi dalam satu buffer

- Setiap dokumen terbuka punya `bytes: Vec<u8>` (file kerja) dan `revisions: Vec<usize>` (panjang buffer setelah setiap revisi; elemen pertama = panjang file asli).
- `edit(op)`:
  1. Jalankan operasi pada dokumen PDFium yang sedang terbuka.
  2. `FPDF_SaveAsCopy(..., FPDF_INCREMENTAL)` menghasilkan byte lama ditambah satu revisi di belakangnya.
  3. Ganti `bytes`, lalu dorong panjang barunya ke `revisions`.
  4. Tutup dan buka ulang dokumen dari `bytes`, dan kosongkan cache render halaman yang berubah (perilaku 3).
- `undo()`: potong `bytes` ke panjang revisi sebelumnya, lalu buka ulang. Bagian yang dipotong disimpan di tumpukan redo.
- `redo()`: sambungkan kembali bagian itu, lalu buka ulang.
- Edit baru setelah undo mengosongkan tumpukan redo.
- Biaya memori kira-kira satu salinan file ditambah revisi yang kecil-kecil. Tidak perlu salinan file per langkah.

### Simpan

- `save()`: tulis `bytes` ke `<nama>.tmp` di folder yang sama, `fsync`, lalu `rename` ke file asli. Setelah itu `revisions` di-reset (file asli = `bytes`), jadi simpan berikutnya hanya menambah edit baru.
- `save_as(path)` sama, dengan tujuan baru.
- Web: `bytes` diunduh lewat `<a download>` dan disimpan ke IndexedDB, memakai jalur Recent dari plan Home.
- Kalau dokumen dibuka dengan password: simpan tetap incremental, sehingga enkripsi asli tetap berlaku. Ini perlu dibuktikan di uji coba.

### Operasi (lapisan `pdf-core`)

Satu `enum EditOp` dengan varian yang ditulis sendiri:
- **Halaman:** `RotatePages(set, ±90)`, `DeletePages(set)`, `InsertFromFile(at, bytes)`, `MovePages(set, to)`.
- **Anotasi:** `AddNote`, `AddMarkup(kind, quads)`, `AddInk(paths)`, `AddTextBox`, `AddStamp`, `EditAnnot`, `DeleteAnnot`, `ReplyTo(annot, text)`.
- **Form:** `SetField(name, value)`, `ClearForm`.

**Extract dan split** tidak mengubah dokumen. Keduanya membuat dokumen baru lewat `copy_pages_from_document` lalu menyimpannya ke file baru, jadi tidak masuk riwayat undo.

Untuk **membaca**, ditambah `annotations(page)`, `form_fields()`, `attachments()`, dan `layers()`. Data ini dipakai panel Comments, banner form, dan panel lain di spec layout.

### Hubungan dengan UI

- `commands.rs` memetakan id perintah ke `EditOp`. Perintah yang sekarang "Segera" diaktifkan satu per satu, mengikuti operasi yang sudah jadi.
- Undo dan redo masuk ke `commands.rs` dan `shortcuts.rs` (Ctrl/Cmd+Z, Ctrl/Cmd+Shift+Z).
- Judul tab diberi penanda • bila `is_dirty`. Menutup tab yang dirty menanyakan Simpan / Jangan simpan / Batal.
- Worker (`app/src/worker.rs`) menjalankan `edit`, `undo`, dan `save` di thread-nya, sama seperti render sekarang, supaya UI tidak macet.

## Risiko yang harus dibuktikan dulu (uji coba sebelum plan fase 2)

1. **Incremental save di PDFium:** apakah output `FPDF_INCREMENTAL` selalu diawali byte asli yang persis sama (syarat trik potong untuk undo)? Kalau tidak, ganti ke tumpukan salinan penuh dengan batas, misalnya 20 langkah.
2. **Biaya buka ulang:** berapa ms untuk file 100 halaman, desktop dan web. Kalau terlalu lambat, buka ulang hanya saat undo/redo dan pakai dokumen yang sudah diedit langsung untuk render.
3. **Appearance stream:** apakah anotasi buatan PDFium tampil benar di Acrobat dan browser. Kalau tidak, generate appearance sendiri untuk jenis yang bermasalah.
4. **Form:** apakah mengisi field lewat `pdfium-render` memperbarui tampilan field tanpa memanggil `FORM_*` handle.
5. **wasm32:** apakah fungsi save dan anotasi tersedia di build PDFium wasm yang kita pakai.

## Diserahkan ke builder

- Nama tipe dan bentuk API persis di `pdf-core`.
- Urutan fitur fase 2 (usul: halaman → anotasi → form → simpan/undo matang), ditentukan di plan fase 2.
- Batas memori atau ukuran file sebelum riwayat undo dipangkas.

## Temuan saat menyusun plan (2026-12-07)

- **Simpan incremental belum bisa dipakai.** `pdfium-render` 0.8.37 menyimpan dengan `flags = 0` (tulis penuh), dan handle `FPDF_DOCUMENT` hanya `pub(crate)`, jadi `FPDF_SaveAsCopy(..., FPDF_INCREMENTAL)` tidak bisa dipanggil tanpa mem-patch crate itu. Plan engine memakai **fallback dari risiko 1**: snapshot byte penuh (maks 20 langkah / 256 MiB). Perilaku 2 (byte asli tidak diubah sebelum Save, Save atomik) tetap berlaku. Yang hilang hanya sifat "menambah revisi", yang penting untuk menjaga tanda tangan digital. Ini dikerjakan ulang di plan tanda tangan (patch kecil `pdfium-render` atau kontribusi upstream).
- **Simpan di wasm gagal** (sudah terbukti di `blank_a4_pdf`). Semua edit di web tetap "Segera" sampai build PDFium wasm diganti.
- **Extract dan Split dari PDF berpassword menghasilkan file tanpa password.** App menampilkan toast untuk memberi tahu.
- **`MovePages` ditunda.** Grid Organize di spec layout belum punya drag untuk menyusun ulang halaman.
- Hasil uji coba Task 1 plan engine (`crates/pdf-core/tests/edit_spike.rs`, build release, desktop):
  - **Simpan penuh lalu buka ulang aman.** Rotasi halaman 0 (90°), jumlah halaman (3), dan teks halaman 2 tetap utuh.
  - **Biaya buka ulang (risiko 2) jauh di bawah batas.** Dokumen 102 halaman (34 salinan `hello-3p.pdf`, 34 KB): simpan + buka ulang di bawah 1 ms (batas 1500 ms). Fixture ini kecil dan hanya teks, jadi angka ini belum mewakili file besar berisi gambar. Task 2 tetap boleh membuka ulang setelah tiap edit; ukur lagi dengan file nyata. Web belum diukur (simpan wasm gagal).
  - **Enkripsi tetap terjaga.** `encrypted.pdf` disimpan penuh dengan password-nya, hasilnya tetap minta password (`PasswordError` tanpa password) dan terbuka dengan password yang sama. Jadi `CoreError::EncryptionLost` tidak dipakai di Task 2.
  - **Risiko 4 (form) ditunda ke plan form:** belum ada fixture form, jadi `checkbox_set_updates_value` tidak ditulis.
