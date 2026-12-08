# Desain: Fill & Sign (fase 2, bagian 2)

Tanggal: 2026-12-08 · Status: user memilih "langsung jalan, fill & sign dulu"; keputusan di bawah adalah keputusan Claude kecuali ditandai lain.

## Maksud

Setelah anotasi (spec `2026-12-07-annotations-design.md`), fitur utama berikutnya sesuai urutan spec engine adalah **form**. User memilih **Fill & Sign**: mengisi formulir PDF yang sudah punya field dan menempelkan tanda tangan. Di layar sudah ada tempatnya: alat "Fill & Sign" di mode E-Sign, ikon **Form** di rail kanan, dan banner form ("Highlight fields") yang di spec layout ditunda sampai ada pendeteksian form. Semuanya masih "Segera".

Pengecekan manual tetap hanya di build web (keputusan user).

## Temuan

- `pdfium-render` 0.8.37 punya `PdfFormTextField::set_value`, `PdfFormCheckboxField::set_checked`, dan `PdfFormRadioButtonField::set_checked`. Combo box dan list box hanya punya pembaca (`value`, `options`); mengubah pilihannya butuh jalur lain (`FPDFAnnot_SetStringValue` untuk `/V` atau `FORM_SetIndexSelected` lewat binding mentah).
- Render kita sudah memakai `render_form_data(true)`, jadi nilai field tampil di app.
- Belum terbukti apakah PDFium menulis ulang appearance stream (`/AP`) field setelah nilainya diubah. Tanpa itu, Acrobat dan browser bisa menampilkan field kosong (risiko 4 di spec engine). Ini dibuktikan dulu di Task 1, seperti `ensure_ap` di plan anotasi.
- Belum ada fixture PDF berform di `crates/pdf-core/tests/fixtures/`.

## Tujuan

1. **Deteksi form**: saat dokumen dibuka, bila ada field AcroForm, tampilkan banner di atas halaman: "Dokumen ini punya field yang bisa diisi" + tombol **Highlight fields** (toggle sorotan warna pada semua field) + tombol tutup.
2. **Isi field langsung di halaman** (alat Select, Fill & Sign, atau mode Read):
   - Teks (satu baris dan multi-baris): klik → kotak isian di atas field, berukuran sama; Enter (satu baris) atau klik di luar = simpan; Esc = batal.
   - Checkbox: klik = centang/lepas.
   - Radio: klik = pilih tombol itu di grupnya.
   - Combo box dan list box: klik → daftar pilihan; pilih satu = simpan.
   - Field read-only tidak bisa diubah (klik → toast "Field ini hanya-baca").
3. **Panel Form** (ikon Form di rail kanan, tidak "Segera" lagi): daftar semua field per halaman: nama (atau nama alternatif/tooltip bila ada), jenis, nilai sekarang. Klik → lompat ke halaman dan buka isian field itu. Tombol **Kosongkan form** (dengan konfirmasi) mengosongkan semua field dalam satu langkah undo. Dokumen tanpa form: keadaan kosong "Dokumen ini tidak punya field form".
4. **Tanda tangan**:
   - Alat Fill & Sign memunculkan toolbar kecil: **Tanda tangan** (dan nantinya alat lain).
   - Belum punya tanda tangan → dialog **Buat tanda tangan** dengan dua tab: **Gambar** (coret dengan mouse/touch di kanvas) dan **Ketik** (ketik nama, tampil dengan huruf miring). Tombol Hapus dan Simpan.
   - Tanda tangan tersimpan di settings (satu tanda tangan; desktop di settings file, web di `localStorage`, sama seperti `author`) supaya bisa dipakai lagi. Di toolbar ada **Ganti tanda tangan**.
   - Sudah punya → klik di halaman menempel tanda tangan ukuran default (lebar 150 pt, rasio dijaga), atau drag membentuk kotak (rasio dijaga, muat di kotak).
   - Tanda tangan ditulis sebagai anotasi **Stamp** yang appearance-nya berisi path vektor (hasil gambar) atau teks (hasil ketik), warna tinta biru tua. Stamp dipilih karena di Task 1 plan anotasi Stamp terbukti mendapat `/AP` sendiri. Tanda tangan ikut muncul di panel Comments sebagai jenis "Tanda tangan" dan bisa dipilih/dihapus seperti anotasi lain.
5. Setiap pengisian field, kosongkan form, dan penempelan tanda tangan adalah satu `edit` → bisa undo/redo, dokumen jadi dirty, tersimpan lewat Save yang sudah ada (desktop dan web).
6. **Tampil di viewer lain**: nilai field dan tanda tangan harus punya appearance yang tertulis di file.

## Bukan tujuan (fase ini)

Membuat atau mengubah field ("Prepare a form"), tanda tangan digital bersertifikat ("Use a certificate"), JavaScript form (hitung, validasi, format tanggal/angka), form XFA, field rich text, meratakan (flatten) form, unggah gambar tanda tangan, lebih dari satu tanda tangan tersimpan, inisial, alat tanda centang/silang/tanggal bebas di Fill & Sign, memindah/mengubah ukuran tanda tangan setelah ditempel, impor/ekspor data form (FDF/XFDF).

## Anti-tujuan

- Field yang terisi di app tetapi kosong saat file dibuka di Acrobat/Chrome/Safari.
- Nilai field yang tertimpa tanpa sengaja (klik untuk melihat ≠ mengubah; Esc dan klik batal tidak menulis apa pun).
- Tanda tangan yang tampil berbeda (bentuk, posisi) di viewer lain atau setelah Save + buka ulang.
- Anotasi, seleksi teks, Organize, pencarian, dan shortcut yang sudah jalan menjadi rusak.
- Tanda tangan tersimpan yang hilang diam-diam (gagal simpan settings harus muncul sebagai toast).

## Kendala

- Stack tetap: Rust + Slint + PDFium lewat `pdfium-render` 0.8.37. UI tidak memanggil PDFium langsung; semua lewat `pdf-core` → worker.
- Clean-room PdfCraft tetap berlaku: kode PdfCraft tidak dibaca.
- Satu kode untuk desktop dan wasm32. Pengecekan manual hanya di web.
- Tidak ada dependensi AGPL. Font: hanya font standar PDF (mis. Times-Italic untuk tanda tangan ketik), tanpa menyematkan font baru.

## Pendekatan yang dipertimbangkan

| | Pendekatan | Trade-off |
|---|---|---|
| **A (dipilih)** | Isian field digambar sendiri di Slint di atas kotak field; nilai ditulis lewat `EditOp::SetField` / `ClearForm` di `DocStore::edit` (pola rotate/anotasi). | Satu jalur edit, undo gratis, jalan sama di desktop dan web. Biaya: perilaku khusus field (format, JS, comb) tidak ikut; satu snapshot per isian. |
| B | Teruskan event mouse/keyboard ke form handler PDFium (`FORM_OnLButtonDown`, `FORM_OnChar`, ...) dan biarkan PDFium mengurus isian. | Perilaku field paling setia (termasuk JS). Tetapi dokumen dibuka ulang setelah setiap edit sehingga fokus/kursor PDFium hilang, undo PDFium terpisah dari undo kita, dan render isian harus diulang tiap ketikan. |

Tanda tangan: **Stamp dengan appearance vektor** (dipilih) vs Ink (Ink tidak mendukung teks untuk tanda tangan ketik, dan di plan anotasi Ink belum punya `/InkList`) vs gambar raster (butuh encoder gambar dan lebih besar).

## Diserahkan ke builder

- Bentuk persis `EditOp::SetField` / `ClearForm`, tipe ringkasan field (`FieldInfo`: halaman, kotak, nama, jenis, nilai, opsi, read-only), dan pesan worker.
- Cara mengubah pilihan combo/list dan cara memastikan `/AP` field (dibuktikan di Task 1; kalau PDFium tidak membuat AP, pilihan cadangan: render halaman dengan form data sebelum simpan seperti `ensure_ap`, atau menulis AP teks sederhana sendiri).
- Fixture form: PDF kecil berisi teks satu baris, teks multi-baris, checkbox, grup radio, combo, list, dan satu field read-only, dibuat oleh skrip/test yang ikut di-commit.
- Format penyimpanan tanda tangan di settings (mis. daftar goresan dalam koordinat ternormalisasi, atau teks), ketebalan tinta, ukuran kanvas dialog.
- Test: tiap jenis field diisi → simpan → buka ulang → nilai terbaca kembali dan field punya `/AP`; kosongkan form + undo; tanda tangan gambar dan ketik ditempel → buka ulang → Stamp ada, punya `/AP`, piksel di kotaknya tidak putih. UI dicek manual di web.

## Temuan uji coba (Task 1)

Diukur di `crates/pdf-core/tests/form_spike.rs` dengan fixture `crates/pdf-core/tests/fixtures/form.pdf` (dibuat oleh test `#[ignore] make_form_fixture`, lopdf; 2 halaman Letter, halaman 1 `/Rotate 90`). Field `name` sengaja punya AP kosong `/Tx BMC EMC` seperti buatan Acrobat; `address`, `note`, `country`, `lang` tanpa AP; `agree` dan anak radio `size` punya AP on/off sendiri. "AP" = `/AP /N` (untuk tombol: state sesuai `/AS`) di file hasil simpan memuat nilai baru (`(Budi) Tj`, dst.; list: baris terpilih bertulisan putih `1 g`; tombol: isi AP on milik file). "Terender" = piksel non-putih di kotak field saat file dibuka ulang dan dirender 200 dpi dengan `render_form_data(true)`.

| Jenis | Jalur | AP berisi nilai baru | Terender |
|---|---|---|---|
| Teks dengan AP lama (`name`) | `set_value` + (a) simpan / (b) render lalu simpan / (c) simpan, buka, simpan | **tidak** (AP kosong lama tetap) | **tidak** (0 px, PDFium pun memakai AP lama) |
| Teks tanpa AP (`address`, `note`) | `set_value` (a) / (c) | tidak (tetap tanpa AP) | ya (PDFium membuat tampilan saat render) |
| Teks tanpa AP | `set_value` (b) | ya | ya |
| Checkbox | `set_checked(true)`, (a)–(c) | **tidak**: `/V` dan `/AS` ditulis sebagai *string* `(/Yes)`, bukan name, jadi state `/Yes` tidak terpilih | hampir tidak (75 px, bukan kotak AP) |
| Radio | `M.set_checked()`, (a)–(c) | **tidak**: menyalin `/AS` saat ini (`Off`) ke `/V` anak; induk tetap `/Off` (dan mencetak debug `println!` ke stdout) | tidak |
| Combo, list | API publik | tidak ada setter | — |
| Teks, combo, list | lopdf: set `/V`, hapus `/AP` → buka di PDFium → simpan tanpa render | tidak | ya |
| Teks, combo, list | lopdf: set `/V`, hapus `/AP` → buka → **render halaman** → simpan (dan tetap setelah buka + simpan lagi) | **ya** (Helvetica 10 sesuai `/DA`) | ya |
| Checkbox, radio | lopdf: `/V` dan `/AS` sebagai name (radio: `/V` di induk, `/AS` tiap anak) | ya (AP on/off milik file dipakai apa adanya) | ya (529 / 289 px) |
| Semua | lopdf + `/AcroForm /NeedAppearances true` + render | teks/combo/list ya; **checkbox/radio AP milik file diganti** tanda centang bawaan PDFium | ya |

Catatan pengukuran:
- PDFium hanya membuat AP saat render (`FPDF_FFLDraw`) untuk widget yang **belum punya** `/AP`; AP yang sudah ada (termasuk yang basi) tidak pernah ditulis ulang tanpa `/NeedAppearances`. Membuka ulang + menyimpan saja tidak membuat AP.
- `render_form_data(false)` tidak bisa dipakai sebagai pengganti "viewer tanpa form": `FPDF_RenderPageBitmap` tidak pernah menggambar widget selama form handle ada (selalu 0 px, juga di file yang AP-nya benar). Karena itu bukti untuk viewer lain adalah isi AP di file (diperiksa dengan lopdf), bukan piksel.
- Setelah jalur lopdf, getter pdfium-render membaca kembali semua nilai (`value()` teks/combo/list, `is_checked()` checkbox/radio).
- Field di halaman `/Rotate 90` (`note`) mendapat AP dan terender seperti field lain. Fixture tidak punya `/MK /R`, jadi orientasi teks di halaman berputar tidak diperiksa.

### Strategi per jenis untuk Task 2 (`form.rs`)

Jangan pakai setter pdfium-render (`set_value`, `set_checked`) untuk menulis: AP lama tetap basi, checkbox ditulis sebagai string, radio tidak berubah. Semua penulisan nilai lewat **lopdf pada byte dokumen**, lalu PDFium membuat AP:

1. **Teks (satu/multi-baris), combo, list**: di dict field (yang punya `/T`; untuk field dengan `/Kids` di induknya) set `/V` ke string, lalu hapus `/AP` dari setiap widget field itu. Multi-baris memakai `\n` di nilai. List: disarankan juga set `/I [indeks]` (belum diuji; PDFium sudah membaca `/V` tanpa `/I`).
2. **Checkbox**: set `/V` dan `/AS` (widget) ke **name** state on (kunci `/AP /N` selain `/Off`, jangan diasumsikan `Yes`) atau `/Off`. AP tidak disentuh.
3. **Radio**: set `/V` induk ke name state on anak terpilih; setiap anak `/AS` = state on-nya bila terpilih, selain itu `/Off`.
4. **Kosongkan form**: teks/choice = hapus `/V` dan `/AP`; tombol = `/V /Off`, `/AS /Off`.
5. Setelah lopdf: buka byte di PDFium, **render setiap halaman yang punya widget yang diubah** dengan `render_form_data(true)` (cukup 100×100, seperti `ensure_ap`), lalu `save_to_bytes`. Efek samping: widget lain di halaman itu yang belum punya AP ikut dibuatkan AP (tidak merugikan).
6. **Jangan set `/NeedAppearances`**: PDFium lalu menimpa AP checkbox/radio milik file.
7. Membaca nilai/opsi/jenis/read-only tetap lewat getter pdfium-render.

Tidak ada jenis yang butuh fallback "tulis AP sendiri": jalur di atas menghasilkan AP berisi nilai baru untuk semua jenis di fixture.

**lopdf sebagai dependency biasa** (dibuktikan sementara, Cargo.toml dikembalikan): `lopdf = { version = "0.48", default-features = false }` di `[dependencies]` gagal di wasm32 (`getrandom` 0.4 minta fitur `wasm_js`). Dengan tambahan

```toml
[target.'cfg(target_arch = "wasm32")'.dependencies]
lopdf = { version = "0.48", default-features = false, features = ["wasm_js"] }
```

`cargo build -p pdf-core --target wasm32-unknown-unknown` dan build native lolos (tanpa `RUSTFLAGS` tambahan).

Risiko terbuka untuk Task 2:
- **Dokumen terenkripsi**: PDFium menyimpan ulang tetap terenkripsi (spike edit), jadi lopdf harus `load_mem_with_password` lalu mengenkripsi lagi saat menulis; belum diuji. Pilihan aman: tolak isi form di dokumen terenkripsi dengan toast sampai dibuktikan.
- **Nilai non-ASCII**: `Object::string_literal` menulis byte apa adanya; nilai di luar PDFDocEncoding harus ditulis sebagai UTF-16BE dengan BOM. Belum diuji, termasuk apakah AP PDFium (Helvetica WinAnsi) bisa menampilkannya.
- Field dengan `/Kids` untuk teks/choice (satu nilai, beberapa widget) tidak ada di fixture.

## Hasil uji terima (Task 7)

Diuji di build web (`trunk serve --release`), tema terang dan gelap, dengan `form.pdf` (halaman 2 ber-`/Rotate 90`) dan `hello-3p.pdf`.

- Isi semua jenis field: teks (`name`), teks multibaris (`address`, dengan Enter), checkbox, radio (`M`), combo (`Malaysia`), list (`Indonesian`) dan `note` di halaman `/Rotate 90` (teks terputar ikut halaman, tepat di kotaknya). Mengetik di `name` lalu langsung klik checkbox tanpa Enter: kedua nilai masuk (antrean edit field). Save → unduhan 8739 byte → buka dari Recent: semua nilai ada, dan panel Form (tema gelap) menampilkan nilai yang sama. Clear form mengosongkan semua kecuali `id` (read-only); satu Undo mengembalikan semuanya dan dokumen tidak dirty.
- Tanda tangan: gambar (Draw) dan ketik (Type, Enter = Save) tersimpan di `localStorage["my-office.settings"]` (`Strokes` / `Typed`); setelah reload halaman tanda tangan ketik masih ada. Ditempel dengan drag (halaman 1) dan klik (halaman `/Rotate 90`, tegak seperti tampilannya). Save + buka ulang dari Recent: posisi dan bentuk sama. Panel Comments memuat dua entri "Signature"; hapus satu + Undo memulihkannya. Pada `hello-3p.pdf` (tanpa banner) tanda tangan + Ink + Organize pages tampil dan Save berhasil.
- Esc pada tab Draw dialog tanda tangan: sebelumnya **tidak menutup** dialog (fokus tidak berada di dalam `FocusScope` kartu). Diperbaiki dengan memberi fokus ke `FocusScope` kosong di kanvas saat dialog dibuka dan saat goresan dimulai; sekarang Esc menutup dialog, juga setelah menggambar.
- Regresi: seleksi teks, alat Ink, pencarian (palette "Search text"), Organize pages, Undo/Save lewat palette semua jalan.
- Byte hasil Save (diperiksa dengan `lopdf`): `form.pdf` — `name`, `address`, `agree` (`/V /Yes`, `/AS /Yes`), radio `/AS /M`, `country`, `lang`, `note` punya `/AP /N`, begitu juga kedua Stamp "Signature" (`/Contents (Signature)`); `hello-3p.pdf` — Ink dan Stamp punya `/AP /N`. Nilai: `Budi`, `Jl\nS`, `Malaysia`, `Indonesian`, `Rot`.
- Belum diverifikasi: membuka file hasil di viewer Chrome/Safari/Acrobat (panel browser tidak bisa memuat blob URL; viewer lain tidak tersedia); nilai non-ASCII dan `Settings.signature` rusak hanya diuji lewat unit test (aksi `key` tidak bisa mengetik "é"); render piksel setelah Save hanya lewat unit test.
- Catatan: mengklik ikon tema atau panel saat jendela sempit mengubah tata letak; tombol "Highlight fields" bisa mati sesudah dua kali klik (bukan cacat).
