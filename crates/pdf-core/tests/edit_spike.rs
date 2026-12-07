//! Task 1 spike: what PDFium (via pdfium-render 0.8.37) can do for the edit engine.
mod common;
use common::{fixture, lib_dir};
use pdfium_render::prelude::*;
use std::{sync::{Mutex, MutexGuard, OnceLock}, time::Instant};

// Tests bind PDFium themselves (engine::pdfium is crate-private); same one-call-at-a-time rule as store::lock().
static LOCK: Mutex<()> = Mutex::new(());
static PDFIUM: OnceLock<Pdfium> = OnceLock::new();

fn pdfium() -> (MutexGuard<'static, ()>, &'static Pdfium) {
    let g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let p = PDFIUM.get_or_init(|| {
        Pdfium::new(Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(&lib_dir())).unwrap())
    });
    (g, p)
}

#[test]
fn full_save_roundtrip_keeps_pages() {
    let (_g, p) = pdfium();
    let doc = p.load_pdf_from_file(&fixture("hello-3p.pdf"), None).unwrap();
    doc.pages().get(0).unwrap().set_rotation(PdfPageRenderRotation::Degrees90);
    let bytes = doc.save_to_bytes().unwrap();
    let doc2 = p.load_pdf_from_byte_vec(bytes, None).unwrap();
    assert_eq!(doc2.pages().len(), 3);
    assert_eq!(doc2.pages().get(0).unwrap().rotation().unwrap(), PdfPageRenderRotation::Degrees90);
    let text = doc2.pages().get(1).unwrap().text().unwrap().all();
    assert!(text.contains("halaman 2"), "{text}");
}

#[test]
fn reopen_cost_100_pages() {
    let (_g, p) = pdfium();
    let src = p.load_pdf_from_file(&fixture("hello-3p.pdf"), None).unwrap();
    let mut doc = p.create_new_pdf().unwrap();
    for _ in 0..34 {
        let at = doc.pages().len();
        doc.pages_mut().copy_page_range_from_document(&src, 0..=2, at).unwrap();
    }
    assert_eq!(doc.pages().len(), 102);
    let t = Instant::now();
    let bytes = doc.save_to_bytes().unwrap();
    let saved = t.elapsed().as_millis();
    let re = p.load_pdf_from_byte_vec(bytes.clone(), None).unwrap();
    let total = t.elapsed().as_millis();
    assert_eq!(re.pages().len(), 102);
    eprintln!("reopen_cost_100_pages: save={saved}ms save+reload={total}ms size={}B", bytes.len());
    assert!(total < 1500, "save+reload {total}ms");
}

#[test]
fn encrypted_roundtrip_keeps_password() {
    let (_g, p) = pdfium();
    let doc = p.load_pdf_from_file(&fixture("encrypted.pdf"), Some("rahasia")).unwrap();
    let bytes = doc.save_to_bytes().unwrap();
    // Observed: PDFium keeps the encryption (same user password) on a full save.
    let err = p.load_pdf_from_byte_vec(bytes.clone(), None).err().expect("password still required");
    assert!(matches!(err, PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError)));
    let re = p.load_pdf_from_byte_vec(bytes, Some("rahasia")).unwrap();
    assert_eq!(re.pages().len(), 3);
}
