# Combine files — desain

Status: disetujui (keputusan Claude; user meminta "langsung jalan").

## Maksud

Alat **Combine files** (`tool.combine`, mode Convert) saat ini masih "Segera". Pengguna ingin menggabungkan beberapa PDF
menjadi satu dokumen baru, mengatur urutannya dulu, lalu menyimpannya seperti dokumen lain. Harus jalan di desktop dan
web (wasm32).

## Tujuan

- Dari alat Combine files: pilih beberapa PDF (desktop `rfd` multi-pilih, web `<input type=file multiple>`).
- Dialog daftar file: urutan bisa diubah (naik/turun), file bisa dihapus dari daftar, file bisa ditambah lagi.
- **Combine** → dokumen baru "Combined.pdf" terbuka di tab baru, belum tersimpan (dirty), lalu Save/Save As seperti biasa.
- File berpassword ditolak dengan pesan jelas yang menyebut nama filenya.

## Bukan tujuan

- Meminta password untuk file terenkripsi (lihat Keputusan 2).
- Pratinjau thumbnail per file, drag & drop di dalam daftar, memilih rentang halaman per file.
- Membawa bookmark/outline dan lampiran dari file sumber.
- Menggabungkan format selain PDF.

## Anti-tujuan

- File sumber di disk tidak pernah diubah atau ditimpa.
- Tidak ada data yang keluar dari browser di web.
- Dokumen gabungan tidak boleh tersimpan diam-diam: ia dirty sampai pengguna Save, dan tutup tab/keluar menanyakan
  "Save changes?" seperti dokumen lain.

## Batasan

- Clean-room (tidak membuka kode PdfCraft), tanpa dependensi AGPL, tanpa dependensi baru.
- UI tidak memanggil PDFium langsung: semua lewat `pdf-core` → worker, di bawah `store::lock()`.
- Sesi Fill & Sign sedang mengubah `app/src/app.rs`, `app/ui/main.slint`, `app/src/commands.rs`,
  `crates/pdf-core/src/edit.rs`: perubahan di file itu dibuat sekecil mungkin; dialog baru di file Slint sendiri.
- Teks UI `@tr("...")` berbahasa Inggris.

## Pendekatan

1. **Gabung di `pdf-core`, buka sebagai dokumen baru di store (dipilih).** `DocStore::combine(name, files)` membuat PDF
   baru, menyalin semua halaman tiap file berurutan, lalu memuatnya sebagai entri baru yang ditandai belum tersimpan.
   Satu permintaan worker, satu snapshot byte, pola sama dengan open/extract yang sudah ada.
2. Buka file pertama lalu `EditOp::InsertFromBytes` untuk sisanya. Menghasilkan N langkah undo yang membingungkan
   (undo bisa kembali ke "file pertama saja") dan dokumen itu memakai path file pertama — Save akan menimpa sumber.
   Ditolak.
3. Gabung di aplikasi dengan `lopdf`. Melanggar aturan "semua lewat pdf-core/PDFium", dan `lopdf` hanya dev-dependency.
   Ditolak.

## Desain

### pdf-core

```rust
/// Opens a new, unsaved document named `name` made of every page of `files` (name, bytes), in order.
pub fn combine(&mut self, name: &str, files: Vec<(String, Vec<u8>)>) -> Result<DocInfo, CoreError>
```

- Kurang dari 2 file → `InvalidEdit("pick at least two files")`.
- File berpassword → `InvalidEdit("\"<nama>\" is password-protected")`; file rusak → `InvalidEdit("\"<nama>\" can't be read")`;
  file tanpa halaman → `InvalidEdit("\"<nama>\" has no pages")`; total > `u16::MAX` halaman → `InvalidEdit("too many pages")`.
  Pesan memakai nama file supaya pengguna tahu mana yang harus dihapus dari daftar.
- Hasil: `create_new_pdf` + `copy_page_range_from_document` per file, `save_to_bytes`, lalu dimuat sebagai entri baru
  dengan kunci unik (dua kali Combine dengan nama sama = dua dokumen), `info.path = "Combined.pdf"` (relatif).
- Entri baru: `is_dirty` = true, `can_undo` = false (`History` mendapat penanda "belum tersimpan" tanpa snapshot).
- Setelah gagal, store tidak berubah.

### Worker

`Request::Combine(Vec<(String, Vec<u8>)>)` → `Response::Combined(Result<DocInfo, CoreError>)`. Panik → `Combined(Err)`.

### Aplikasi

- `tool.combine` → `Action::Combine`: buka dialog Combine dan langsung buka pemilih file (multi). Bisa dari Home
  maupun saat ada dokumen; tidak butuh tab aktif.
- Daftar file (nama + byte) ada di `AppState`; Slint hanya menerima daftar nama.
- Dialog (`app/ui/combine.slint`): judul "Combine files", baris per file (nama, tombol naik/turun/hapus), tombol
  "Add files…", "Cancel", "Combine" (aktif bila ≥ 2 file dan tidak sedang memproses). Teks bantu bila < 2 file.
- Combine: tombol jadi "Combining…" (dialog tetap terbuka). Sukses → dialog tutup, daftar dikosongkan, tab baru dibuka
  seperti Open lalu ditandai dirty. Gagal → toast "Couldn't combine: <pesan>", daftar tetap supaya pengguna bisa
  menghapus file bermasalah.
- Cancel/Escape → dialog tutup, daftar dikosongkan.
- Desktop: dokumen gabungan tidak masuk Recent sampai disimpan (Save memasukkannya). Save pertama membuka dialog Save As
  (path relatif), perilaku `save_doc` yang sudah ada.
- Web: `<input type="file" id="combine" multiple>` di `web/index.html` memanggil `combine_add_pdf(name, bytes)` per
  file. Save = unduh + Recent seperti biasa.

## Keputusan Claude

1. Minimal 2 file untuk Combine; file yang sama boleh ditambah dua kali.
2. File berpassword ditolak (bukan diminta passwordnya): konsisten dengan Insert ("Encrypted files can't be inserted
   yet"), dan rantai dialog password per file di tengah daftar menambah banyak UI untuk kasus jarang.
3. Nama hasil selalu "Combined.pdf"; tidak dinomori seperti "Untitled 2.pdf". Di web, Save "Combined.pdf" kedua
   menggantikan entri Recent "Combined.pdf" sebelumnya (perilaku Save yang sudah ada).
4. Dokumen gabungan tidak punya langkah undo awal (Undo nonaktif); menutupnya tanpa simpan = membuang hasil gabungan.
5. Bookmark/outline sumber tidak dibawa (PDFium menyalin halaman saja); anotasi dan isi halaman ikut tersalin.
6. Urutan awal = urutan dari pemilih file; file tambahan ditambahkan di akhir daftar.
7. Pengecekan manual hanya di build web (aturan user); jalur desktop (`rfd::pick_files`, Save As) dicakup oleh
   build + clippy dan diserahkan ke user untuk dicoba.

## Untuk pembangun

Tata letak persis dialog, ikon tombol (ikon Lucide yang sudah ada: `chevron-up`, `chevron-down`, `x`, `plus`), dan
penanganan detail Slint diserahkan ke pembangun selama mengikuti gaya `DialogCard` di `main.slint`.

## Hasil penerimaan (2026-12-08)

- `cargo test --workspace` lolos (termasuk 6 test baru di `crates/pdf-core/tests/combine.rs`: urutan halaman, jumlah
  halaman, dirty tanpa undo, dua kali combine = dua dokumen, minimal dua file, file berpassword dan file rusak ditolak
  dengan nama file).
- `cargo clippy --workspace --all-targets -- -D warnings` dan clippy wasm32 bersih (dua lint lama di test pdf-core ikut
  dirapikan).
- Cek manual di build web: alat Combine files membuka dialog dan pemilih file; dua file masuk lewat
  `<input id="combine" multiple>`; urutan diubah (two-lines naik); Combine → tab "• Combined.pdf" 4 halaman dengan urutan
  benar dan peringatan keluar-halaman aktif; Save mengunduh "Combined.pdf" dan tanda dirty hilang; `encrypted.pdf` →
  toast `Couldn't combine: "encrypted.pdf" is password-protected`, daftar tetap; hapus baris dan Escape berfungsi.
- Belum dicek manual (aturan: cek manual hanya di web): jalur desktop `rfd` multi-pilih dan Save As pertama.
