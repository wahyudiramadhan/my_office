# Desain: Anotasi (fase 2, bagian 1)

Tanggal: 2026-12-07 · Status: user memilih "langsung jalan, anotasi dulu"; keputusan di bawah adalah keputusan Claude kecuali ditandai lain.

## Maksud

Editor sudah punya layout lengkap (spec `2026-12-07-editor-layout-design.md`) dan engine edit (spec `2026-12-07-editor-engine-design.md`: `DocStore::edit/undo/redo`, simpan atomik, snapshot undo 20 langkah / 256 MiB). Fitur utama berikutnya, sesuai urutan di spec engine, adalah **anotasi**. Toolbar melayang (Comment, Highlight, Pen, Draw), alat "Add comments" dan "Add a stamp", serta panel kanan Comments sudah ada di layar sebagai "Segera"; fase ini menghidupkannya.

User hanya mengecek manual **di web**. Karena itu fase ini juga menghidupkan semua edit di web.

## Temuan yang mengubah rencana

- **Simpan di web sudah diperbaiki** (commit `2834d17`): `web/index.html` sekarang memberi `initialize_pdfium_render` ekspor wasm mentah (`ev.detail.wasm`), bukan pembungkus JS. Uji di browser: buka → putar → simpan menghasilkan `%PDF-1.7` dengan `/Rotate 90`, dan membuka file lain sesudahnya tetap jalan. Penghalang "edit di web = Segera" (komentar di `app/src/commands.rs` dan bagian Temuan di spec engine) sudah tidak berlaku.
- `pdfium-render` 0.8.37 bisa membuat anotasi: text (catatan), highlight, underline, strikeout, squiggly, ink, square, free text, stamp, popup.

## Tujuan

1. **Edit aktif di web**: semua perintah yang sekarang di-`cfg` hanya desktop (rotate, delete, insert, extract, split, save, save as, undo, redo) jalan juga di web. Di web, **Save = unduh file** (nama sama) **dan perbarui entri Recent di IndexedDB** dengan byte baru; Save As = unduh dengan nama yang diketik user; Extract/Split = unduh tiap file; Insert dari file = `<input type=file>`.
2. **Catatan (Comment)**: alat Comment → klik di halaman → ikon catatan + kotak isi teks; teks disimpan sebagai anotasi Text (dengan isi/`Contents`, penulis, tanggal).
3. **Markup teks (Highlight)**: alat Highlight → drag di atas teks → anotasi highlight mengikuti kotak karakter teks yang terkena (bukan kotak bebas). Popover kecil di alat ini memilih gaya: Highlight / Underline / Strikeout.
4. **Pen**: coretan tangan bebas → anotasi Ink (satu goresan = satu anotasi).
5. **Draw**: popover pilih bentuk: Persegi (Square) atau Kotak teks (FreeText). Persegi: drag membentuk kotak. Kotak teks: drag lalu ketik.
6. **Stempel** ("Add a stamp"): pilih dari daftar tetap (Approved, Draft, Confidential, Final, Not approved) lalu klik di halaman.
7. **Warna**: 5 pilihan tetap (kuning, hijau, biru, merah muda, merah), default kuning untuk markup dan merah untuk pen/draw. Dipilih dari popover alat.
8. **Panel Comments**: berisi semua anotasi di dokumen (yang sudah ada di file + yang baru), dikelompokkan per halaman: ikon jenis, isi/teks, penulis, waktu. Klik → lompat ke halaman dan pilih anotasi. Ada tombol hapus; isi catatan dan kotak teks bisa diubah di panel.
9. **Pilih & hapus di halaman**: dengan alat Select, klik anotasi → garis seleksi; Delete/Backspace menghapus.
10. Setiap pembuatan, perubahan isi, dan penghapusan adalah satu `edit` → bisa undo/redo, menandai dokumen dirty, tersimpan lewat Save yang sudah ada.
11. **Penulis**: nama penulis disimpan di settings (`author`), default nama user OS (desktop) atau "User" (web); bisa diubah di Menu.

## Bukan tujuan (fase ini)

Memindah atau mengubah ukuran anotasi, balasan/utas komentar, penghapus sebagian goresan, ellipse/garis/panah, stempel gambar kustom, impor/ekspor FDF, form (fase berikutnya), tanda tangan, redaksi.

## Anti-tujuan

- Anotasi yang tampil di app tetapi hilang atau tampil berbeda saat file dibuka di Acrobat / browser (Chrome, Safari). Setiap jenis harus punya appearance stream yang benar.
- Edit atau simpan di web yang diam-diam tidak tersimpan (unduhan kosong, Recent tidak terbarui).
- Perilaku viewer fase 1 dan alat layout yang sudah jalan menjadi rusak (seleksi teks, Hand, pencarian, shortcut, Organize).

## Kendala

- Stack tetap: Rust + Slint + PDFium lewat `pdfium-render` 0.8.37; UI tidak memanggil PDFium langsung (semua lewat `pdf-core` → worker).
- Clean-room PdfCraft tetap berlaku (spec engine): kode PdfCraft tidak dibaca.
- Satu kode untuk desktop dan wasm32.
- Pengecekan manual hanya di web (keputusan user).

## Pendekatan yang dipertimbangkan

| | Pendekatan | Trade-off |
|---|---|---|
| **A (dipilih)** | Anotasi dibuat lewat API `pdfium-render`, dijalankan sebagai `EditOp` baru di `DocStore::edit` (pola yang sama dengan rotate/delete). Appearance stream dibuat PDFium (`FPDFAnnot_SetAP` lewat `pdfium-render`) bila tersedia, kalau tidak dibuat sendiri sebagai content stream sederhana. | Satu jalur edit, undo gratis dari snapshot. Biaya: satu snapshot penuh per anotasi (sudah dibatasi 256 MiB). |
| B | Anotasi disimpan sebagai overlay di memori, ditulis ke PDF hanya saat Save. | Interaksi lebih cepat, tetapi melanggar "yang tampil = yang tersimpan" dari spec engine dan undo harus dibuat ulang. |

## Diserahkan ke builder

- Bentuk persis `EditOp` anotasi, tipe ringkasan anotasi untuk panel, dan pesan worker.
- Cara menghitung kotak highlight dari `TextRun`/karakter yang sudah ada (`crates/pdf-core/src/text.rs`).
- Cara memicu unduhan dan memperbarui IndexedDB dari Rust di web (pola `wasm_bindgen` extern seperti `myOfficeRecent`).
- Ukuran ikon catatan, ketebalan pen (default 2 pt), font kotak teks (Helvetica 12 pt).
- Test: tiap jenis anotasi dibuat → dibuka ulang → terbaca kembali (jenis, halaman, kotak, isi) dan **ter-render** (piksel di kotaknya tidak putih) di render PDFium; undo menghapusnya. UI dicek manual di web.

## Temuan uji coba (Task 1)

Diukur di `crates/pdf-core/tests/annot_spike.rs` (hello-3p.pdf halaman 0, pdfium-render 0.8.37). Jenis × AP `/N` setelah `save_to_bytes`:

| Jenis | AP tanpa render | AP dengan render | Terender saat dibuka ulang |
|---|---|---|---|
| Ink, Stamp | ada | ada | ya |
| Text, Highlight, Underline, StrikeOut, Square, FreeText | **tidak ada** | ada | ya |

- Strategi per jenis: Ink dan Stamp (AP dari objek) tidak perlu apa-apa; semua jenis lain cukup `ensure_ap` = render halaman scratch (`render_annotations(true)`, mis. 100×100) sekali sebelum `save_to_bytes`. PDFium lalu menulis `/AP` (bertanda `PDFIUM_HasGeneratedAP`).
- FreeText ikut tertangani oleh `ensure_ap` (AP berisi bingkai + teks Helvetica 12), jadi **fallback Stamp tidak diperlukan**; Task 2 memakai `create_free_text_annotation` langsung.
- Urutan titik attachment Highlight/Underline/StrikeOut harus zigzag (kiri-atas, kanan-atas, kiri-bawah, kanan-bawah) lewat `PdfQuadPoints::new`; `PdfQuadPoints::from_rect` (berlawanan arah jarum jam) menghasilkan AP yang degenerat (hampir tidak terlihat).
- Membuka ulang dan merender (FPDF_ANNOT) selalu menggambar anotasi, bahkan tanpa AP, karena PDFium membuatnya saat render; masalahnya hanya viewer lain (Acrobat, browser) yang butuh `/AP` tertulis di file.

## Hasil uji terima (Task 6)

Diuji di build web (`trunk serve --release`), tema gelap dan terang, dengan `hello-3p.pdf` dan `rotated-90.pdf`.

- Semua butir Review Focus lolos: dua kali Save → dua unduhan (8274 lalu 10028 byte), Recent tetap satu `hello-3p.pdf` berukuran 10028 dan membukanya menampilkan kesembilan anotasi; tutup tab dirty → dialog "Save changes?", `beforeunload` dicegah; Square, Highlight, dan catatan di halaman `/Rotate 90` muncul tepat di tempat drag/klik dan sama setelah Save + buka ulang; drag Highlight di area kosong → toast "No text there", tidak ada anotasi dan undo tidak berubah; hapus + undo memulihkan catatan (isi, penulis, waktu, warna) dan panel.
- File hasil Save: setiap anotasi (Text, Highlight, Underline, StrikeOut, Ink, Square, FreeText, Stamp) punya `/AP /N`. Membuka file itu di viewer PDF Chrome/Safari/Acrobat **belum diverifikasi** (panel browser tidak bisa memuat blob URL; Safari/Acrobat tidak tersedia).
- Diperbaiki: handler `changed palette-open` (tertunda) memanggil `refocus()` setelah perintah palette sudah memindahkan fokus, sehingga "Search text" kehilangan fokus; di web handler itu bisa berjalan bersarang di dalam input helper Slint (winit memproses blur canvas secara sinkron) dan memicu panic `RefCell already mutably borrowed`. Sekarang handler hanya me-refocus untuk tutup lewat klik di luar.
- Catatan untuk nanti: waktu di panel Comments tampil dalam UTC (tanggal disimpan `Z`), sedangkan Recent memakai waktu lokal; Highlight yang ujung drag-nya lebih dari 12 pt dari huruf terakhir ditolak ("No text there"); `ensure_ap` meninggalkan beberapa XObject AP yatim di file (tidak dirujuk, hanya menambah ukuran).
