mod common;
use common::{fixture, store};
use pdf_core::{CoreError, DocId};
use std::path::Path;

#[test]
#[ignore]
fn regenerate_fixtures() {
    let dir = fixture("");
    std::fs::create_dir_all(&dir).unwrap();
    common::regenerate_fixtures(&dir);
}

#[test]
fn open_reports_title_page_count_and_mixed_sizes() {
    let info = store().open(&fixture("hello-3p.pdf"), None).unwrap();
    assert_eq!(info.page_count, 3);
    assert_eq!(info.title.as_deref(), Some("Contoh Tiga Halaman"));
    assert!((info.pages[0].width_pt - 595.0).abs() < 1.0 && (info.pages[1].width_pt - 842.0).abs() < 1.0);
}

#[test]
fn blank_a4_pdf_opens_with_one_a4_page() {
    let mut s = store();
    let bytes = pdf_core::blank_a4_pdf().unwrap();
    let d = s.open_bytes("Untitled.pdf", bytes, None).unwrap();
    assert_eq!(d.page_count, 1);
    assert!((d.pages[0].width_pt - 595.0).abs() < 1.0 && (d.pages[0].height_pt - 842.0).abs() < 1.0);
}

#[test]
fn blank_a4_pdf_is_unique_per_call_and_has_a_valid_xref() {
    let (a, b) = (pdf_core::blank_a4_pdf().unwrap(), pdf_core::blank_a4_pdf().unwrap());
    assert_ne!(a, b);
    let text = String::from_utf8(a.clone()).unwrap();
    let xref = text.find("\nxref\n").unwrap() + 1;
    assert!(text.ends_with(&format!("startxref\n{xref}\n%%EOF\n")));
    for (n, line) in text[xref..].lines().skip(3).take(3).enumerate() {
        let off: usize = line[..10].parse().unwrap();
        assert!(text[off..].starts_with(&format!("{} 0 obj", n + 1)), "object {} offset", n + 1);
    }
    assert_eq!(lopdf::Document::load_mem(&a).unwrap().get_pages().len(), 1);
}

#[test]
fn open_missing_file_is_not_found() {
    let r = store().open(&fixture("tidak-ada.pdf"), None);
    assert!(matches!(r, Err(CoreError::NotFound(_))), "{r:?}");
}

#[test]
fn open_encrypted_without_password_requires_password() {
    let r = store().open(&fixture("encrypted.pdf"), None);
    assert!(matches!(r, Err(CoreError::PasswordRequired)), "{r:?}");
}

#[test]
fn open_encrypted_with_wrong_password() {
    let r = store().open(&fixture("encrypted.pdf"), Some("salah"));
    assert!(matches!(r, Err(CoreError::WrongPassword)), "{r:?}");
}

#[test]
fn open_encrypted_with_right_password() {
    let info = store().open(&fixture("encrypted.pdf"), Some("rahasia")).unwrap();
    assert_eq!(info.page_count, 3);
}

#[test]
fn open_owner_only_encrypted_needs_no_password() {
    let info = store().open(&fixture("owner-only.pdf"), None).unwrap();
    assert_eq!(info.page_count, 3);
}

#[test]
fn open_corrupt_and_non_pdf_are_corrupt() {
    for f in ["corrupt.pdf", "not-pdf.txt"] {
        let r = store().open(&fixture(f), None);
        assert!(matches!(r, Err(CoreError::Corrupt(_))), "{f}: {r:?}");
    }
}

fn copy_to(dir: &Path, name: &str) -> std::path::PathBuf {
    let p = dir.join(name);
    std::fs::copy(fixture("hello-3p.pdf"), &p).unwrap();
    p
}

#[test]
fn open_handles_unicode_and_spaces_in_path() {
    let dir = tempfile::tempdir().unwrap();
    let p = copy_to(dir.path(), "Laporan Keuangan 2026 — final é.pdf");
    assert_eq!(store().open(&p, None).unwrap().page_count, 3);
}

#[test]
fn opening_same_file_twice_returns_same_id() {
    let mut s = store();
    let abs = fixture("hello-3p.pdf");
    let a = s.open(&abs, None).unwrap().id;
    let rel = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/../tests/fixtures/./hello-3p.pdf");
    assert_eq!(s.open(&rel, None).unwrap().id, a);
}

#[test]
fn distinct_files_get_distinct_ids() {
    let mut s = store();
    let a = s.open(&fixture("hello-3p.pdf"), None).unwrap().id;
    let b = s.open(&fixture("outline.pdf"), None).unwrap().id;
    assert_ne!(a, b);
}

#[test]
fn close_then_info_is_unknown_doc() {
    let mut s = store();
    let id = s.open(&fixture("hello-3p.pdf"), None).unwrap().id;
    s.close(id).unwrap();
    assert!(matches!(s.info(id), Err(CoreError::UnknownDoc(n)) if n == id.0));
    assert!(matches!(s.close(DocId(999)), Err(CoreError::UnknownDoc(999))));
}

#[test]
fn document_survives_source_file_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let p = copy_to(dir.path(), "a.pdf");
    let mut s = store();
    let id = s.open(&p, None).unwrap().id;
    std::fs::remove_file(&p).unwrap();
    assert_eq!(s.info(id).unwrap().page_count, 3);
}

#[test]
fn open_bytes_matches_open_and_dedupes_same_content() {
    let mut s = store();
    let path = fixture("hello-3p.pdf");
    let a = s.open(&path, None).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let b = s.open_bytes("hello-3p.pdf", bytes.clone(), None).unwrap();
    assert_eq!((b.page_count, b.title.as_deref(), b.pages), (a.page_count, a.title.as_deref(), a.pages));
    assert_eq!(b.path, Path::new("hello-3p.pdf"));
    assert_eq!(s.open_bytes("hello-3p.pdf", bytes.clone(), None).unwrap().id, b.id);
    s.close(b.id).unwrap();
    assert_ne!(s.open_bytes("hello-3p.pdf", bytes, None).unwrap().id, b.id);
    let enc = std::fs::read(fixture("encrypted.pdf")).unwrap();
    assert!(matches!(s.open_bytes("e.pdf", enc, None), Err(CoreError::PasswordRequired)));
}
