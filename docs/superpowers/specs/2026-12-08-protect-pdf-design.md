# Protect a PDF — desain

Status: disetujui (keputusan Claude; user meminta "langsung jalan").

## Maksud

Alat **Protect a PDF** (`tool.protect`, mode E-Sign) masih "Segera". Pengguna ingin memasang password pada PDF yang
sedang dibuka, dan hasilnya disimpan sebagai file baru. Harus jalan di desktop dan web (wasm32).

## Tujuan

- Dari alat Protect a PDF (tab aktif): dialog berisi Password, Confirm password, centang "Allow printing" dan
  "Allow copying text" (keduanya tercentang secara default).
- **Protect** → salinan terenkripsi AES-256 dari isi tab saat ini (termasuk edit yang belum disimpan):
  - desktop: dialog Save As bawaan OS, nama awal `<nama> (protected).pdf` di folder dokumen;
  - web: diunduh sebagai `<nama> (protected).pdf`.
- Hasil: tanpa password tertolak, password salah tertolak, password benar membuka semua halaman dengan isi utuh.

## Bukan tujuan

- Tombol "Remove password" di UI. Aplikasi belum punya dialog password saat membuka file terenkripsi
  (`open_flow::next_step` belum dipakai), jadi dokumen yang dibuka dengan password belum bisa sampai ke tab. Dukungan
  intinya sudah ada di `pdf-core` (`protect(id, None, ..)` menulis salinan tanpa password, ada test-nya), tinggal
  diberi tombol setelah dialog password-saat-buka ada.
- Password owner terpisah yang diketik pengguna, pilihan algoritma (RC4/AES-128), izin lain (edit, anotasi, rakit).
- Mengenkripsi dokumen yang sedang dibuka "di tempat" (tab tetap memegang versi tanpa password).

## Anti-tujuan

- File asli tidak pernah ditimpa tanpa sengaja: hasil selalu file baru lewat Save As/unduhan; di desktop, memilih file
  yang sedang terbuka di tab ditolak ("That file is open in a tab — close it first"), sama seperti Extract.
- Password tidak pernah ditulis ke log, settings, atau Recent. Hasil Protect tidak masuk Recent.
- Tab asli tidak berubah (tidak jadi dirty, undo tidak bertambah).

## Batasan

- Clean-room (tidak membuka kode PdfCraft), tanpa dependensi AGPL.
- UI tidak memanggil PDFium/lopdf langsung: semua lewat `pdf-core` → worker.
- Sesi Fill & Sign mengubah `app/src/app.rs`, `app/ui/main.slint`, `app/src/commands.rs`, `crates/pdf-core/src/edit.rs`,
  `settings.rs`: perubahan di sana sekecil mungkin; logika baru di `crates/pdf-core/src/protect.rs`,
  `app/src/protect_tool.rs`, `app/ui/protect.slint`.
- Teks UI `@tr("...")` berbahasa Inggris.

## Risiko utama dan hasil uji coba (Task 1)

PDFium/pdfium-render tidak bisa mengenkripsi. Diuji `lopdf` 0.48 (MIT) — **layak**:

- `EncryptionVersion::V5` (AES-256, revisi 6) dan `V4` (AES-128) tersedia; izin lewat `Permissions` (bitflags).
- Hasil V5 terbuka di PDFium dengan password benar; tanpa password → `PasswordRequired`; salah → `WrongPassword`;
  teks tiap halaman sama dengan sumber (test `crates/pdf-core/tests/protect.rs`).
- Byte hasil simpan PDFium (setelah edit) dimuat dan dienkripsi lopdf tanpa masalah; password Unicode (`rahasia-é`) jalan.
- File terenkripsi yang dibuka dengan password: lopdf memuat dengan password itu (dekripsi + `/Encrypt` dibuang), lalu
  bisa dienkripsi ulang dengan password baru atau disimpan tanpa password.
- `cargo clippy -p pdf-core --target wasm32-unknown-unknown` bersih.

## Keputusan Claude

1. **lopdf menjadi dependensi biasa `pdf-core`**, baris persis sama dengan branch `fill-sign` (supaya merge mudah):
   `lopdf = { version = "0.48", default-features = false }` dan, untuk wasm32, fitur `wasm_js`. Tidak perlu fitur lopdf
   lain untuk enkripsi.
2. **`getrandom = "0.4"` ditambahkan langsung** (sudah ada di pohon dependensi lewat lopdf, MIT/Apache-2.0) untuk kunci
   file 32 byte, password owner, dan `/ID` bila tidak ada. Di wasm32 backend `wasm_js` aktif lewat fitur lopdf
   (penyatuan fitur Cargo).
3. **AES-256 (V5)**, bukan AES-128/RC4: standar PDF 2.0, didukung PDFium dan pembaca modern.
4. **Password owner acak** (32 heksadesimal, tidak disimpan di mana pun). Pengguna hanya mengetik satu password
   (password buka). Kalau owner = user, izin cetak/salin bisa dibuka siapa saja yang tahu password; dengan owner acak,
   izin tetap berlaku di pembaca yang menghormatinya. Izin hanya bersifat anjuran bagi pembaca PDF (sifat format PDF).
5. Izin: mulai dari `Permissions::all()`; "Allow printing" mati → buang `PRINTABLE` + `PRINTABLE_IN_HIGH_QUALITY`;
   "Allow copying text" mati → buang `COPYABLE` (`COPYABLE_FOR_ACCESSIBILITY` tetap, wajib sejak PDF 2.0).
6. Sumber byte: `Entry.bytes` (yang ditulis Save), jadi edit yang belum disimpan ikut. Tidak perlu kunci PDFium karena
   tidak memanggil PDFium.
7. Nama awal hasil: `<stem> (protected).pdf` (pola sama dengan `(pages)` milik Extract).

## Desain

### pdf-core (`crates/pdf-core/src/protect.rs`)

```rust
/// The current document as a new PDF locked with `password` (AES-256), or with no password at all if `None`.
pub fn protect(&self, id: DocId, password: Option<&str>, allow_print: bool, allow_copy: bool) -> Result<Vec<u8>, CoreError>
```

- Password kosong → `InvalidEdit("the password is empty")`.
- Muat `Entry.bytes` dengan lopdf memakai password tab (atau "" untuk file owner-only).
- `None` → simpan apa adanya (tanpa enkripsi). `Some(pw)` → pastikan `/ID`, bangun `EncryptionState` V5, `encrypt`, simpan.

### Aplikasi

- `commands.rs`: `"tool.protect" => Protect`.
- `worker.rs`: `Request::Protect { id, password, allow_print, allow_copy, out: PathBuf }` →
  `Response::Protected(Result<String /* nama file */, String>)`. Desktop: tolak bila `out` terbuka di tab, lalu
  `atomic_write`. Web: `web::download(nama, bytes)`; `out` hanya membawa nama.
- `app/src/protect_tool.rs`: buka dialog (butuh tab aktif, bukan Home), terima hasil dialog → desktop `rfd` Save As →
  kirim `Request::Protect`; toast hasil: "Saved a password-protected copy: <nama>" atau "Couldn't protect: <galat>".
- `app/ui/protect.slint`: `ProtectBody` (kartu sama dengan Combine). Dua `LineEdit` `input-type: password`, dua
  `CheckBox`, teks galat "Passwords don't match", tombol Cancel / Protect (aktif hanya bila password tidak kosong dan
  sama dengan konfirmasi). Enter di konfirmasi = Protect, Escape = Cancel. Isi dialog dibuat ulang tiap dibuka, jadi
  password tidak tertinggal di properti UI.
- `main.slint`: impor + `PopupWindow` + properti/callback minimal (`open-protect()`, `protect-run(string, bool, bool)`).

## Pengujian

- `crates/pdf-core/tests/protect.rs`: terkunci + tertolak tanpa/salah password + teks utuh; edit belum tersimpan ikut +
  password Unicode; izin tertulis; enkripsi ulang dan hapus password file terenkripsi; file owner-only; password kosong.
- `cargo test --workspace`, clippy desktop + `wasm32-unknown-unknown`.
- Manual di build web (`trunk serve --release`): buka PDF → Protect a PDF → isi password → unduhan
  `<nama> (protected).pdf` → buka unduhan itu di aplikasi web: tanpa password gagal terbuka.

## Hasil penerimaan (2026-12-08, build web `trunk serve --release`, port 8091)

- Buka `hello-3p.pdf` → mode E-Sign → **Protect a PDF** aktif (bukan "Segera") → dialog muncul, fokus di Password.
- Password `abc`, konfirmasi `abx` → teks merah "Passwords don't match", tombol Protect mati, Enter di konfirmasi tidak
  mengunduh apa pun.
- Konfirmasi dibetulkan → Enter → unduhan `hello-3p (protected).pdf` (berisi `/Encrypt`, V5/R6), toast
  "Saved a password-protected copy: hello-3p (protected).pdf". Tab asli tidak dirty. `getrandom` jalan di wasm32.
- File unduhan dibuka lagi di aplikasi web tanpa password → tidak terbuka (tetap satu tab).
- Byte unduhan yang sama diuji dengan PDFium desktop: tanpa password `PasswordRequired`; dengan `abc` → 3 halaman,
  teks halaman 3 "Halo Dunia halaman 3".
- Dialog dibuka ulang → kedua field kosong, kedua centang aktif. Escape menutup.
- Belum dicek manual: dialog Save As desktop (aturan user: pengecekan manual hanya di web).
