mod common;
use common::{fixture, store};
use pdf_core::{CoreError, DocId, DocStore, EditOp};

fn text(s: &DocStore, id: DocId, page: u16) -> String {
    s.text_layer(id, page).unwrap().iter().map(|r| r.text.as_str()).collect()
}

/// Opens `bytes` in a fresh tab of `s`.
fn reopen(s: &mut DocStore, bytes: &[u8], password: Option<&str>) -> Result<pdf_core::DocInfo, CoreError> {
    s.open_bytes("out.pdf", bytes.to_vec(), password)
}

#[test]
fn protected_needs_the_password_and_keeps_pages() {
    let mut s = store();
    let src = s.open(&fixture("hello-3p.pdf"), None).unwrap();
    let out = s.protect(src.id, Some("kunci-123"), true, true).unwrap();
    assert!(matches!(reopen(&mut s, &out, None), Err(CoreError::PasswordRequired)));
    assert!(matches!(reopen(&mut s, &out, Some("salah")), Err(CoreError::WrongPassword)));
    let info = reopen(&mut s, &out, Some("kunci-123")).unwrap();
    assert_eq!(info.page_count, 3);
    for p in 0..3 {
        assert_eq!(text(&s, info.id, p), text(&s, src.id, p));
    }
    assert!(!s.is_dirty(src.id), "the open document is untouched");
}

#[test]
fn protect_keeps_unsaved_edits_and_unicode_passwords() {
    let mut s = store();
    let src = s.open(&fixture("hello-3p.pdf"), None).unwrap();
    s.edit(src.id, EditOp::DeletePages { pages: vec![0] }).unwrap(); // bytes now come from PDFium's save
    let out = s.protect(src.id, Some("rahasia-é"), true, true).unwrap();
    let info = reopen(&mut s, &out, Some("rahasia-é")).unwrap();
    assert_eq!(info.page_count, 2);
    assert_eq!(text(&s, info.id, 0), text(&s, src.id, 0));
}

#[test]
fn restricted_permissions_are_written() {
    let mut s = store();
    let src = s.open(&fixture("hello-3p.pdf"), None).unwrap();
    let out = s.protect(src.id, Some("x"), false, false).unwrap();
    let d = lopdf::Document::load_mem_with_options(&out, lopdf::LoadOptions::with_password("x")).unwrap();
    let p = d.encryption_state.as_ref().map(|st| st.permissions()).expect("encrypted");
    assert!(!p.contains(lopdf::Permissions::PRINTABLE));
    assert!(!p.contains(lopdf::Permissions::COPYABLE));
    assert!(p.contains(lopdf::Permissions::COPYABLE_FOR_ACCESSIBILITY));
}

#[test]
fn reprotect_and_remove_password_of_an_encrypted_file() {
    let mut s = store();
    let src = s.open(&fixture("encrypted.pdf"), Some("rahasia")).unwrap();
    let swapped = s.protect(src.id, Some("baru"), true, true).unwrap();
    assert!(matches!(reopen(&mut s, &swapped, Some("rahasia")), Err(CoreError::WrongPassword)));
    assert_eq!(reopen(&mut s, &swapped, Some("baru")).unwrap().page_count, 3);

    let open = s.protect(src.id, None, true, true).unwrap();
    assert!(!lopdf::Document::load_mem(&open).unwrap().is_encrypted());
    let info = reopen(&mut s, &open, None).unwrap();
    assert_eq!(text(&s, info.id, 1), text(&s, src.id, 1));
}

#[test]
fn owner_only_file_can_be_protected() {
    let mut s = store();
    let src = s.open(&fixture("owner-only.pdf"), None).unwrap();
    let out = s.protect(src.id, Some("u"), true, true).unwrap();
    assert!(matches!(reopen(&mut s, &out, None), Err(CoreError::PasswordRequired)));
    assert_eq!(reopen(&mut s, &out, Some("u")).unwrap().page_count, 3);
}

#[test]
fn empty_password_is_refused() {
    let mut s = store();
    let src = s.open(&fixture("hello-3p.pdf"), None).unwrap();
    assert!(matches!(s.protect(src.id, Some(""), true, true), Err(CoreError::InvalidEdit(_))));
}
